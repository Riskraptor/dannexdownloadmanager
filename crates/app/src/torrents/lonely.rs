//! Trackers for the torrents nobody shares (Torrent settings → More): which torrents have been
//! without a peer for a minute, and the published list of trackers, fetched again each day.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::state_dir;

/// Without a peer for this long, a torrent is given more trackers to ask.
pub const ALONE: Duration = Duration::from_secs(60);
/// The list published on the web (ngosang/trackerslist, its best ones).
const LIST: &str =
    "https://raw.githubusercontent.com/ngosang/trackerslist/master/trackers_best.txt";
/// It is kept here, in the torrents' folder, for a day; after a failure, asked again in an hour.
const FILE: &str = "public-trackers.txt";
const EVERY: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(3600);
/// Trackers given to a torrent at most: each is asked again and again while it downloads.
const MOST: usize = 40;
/// A list of trackers is a few kilobytes; more isn't one.
const MOST_BYTES: u64 = 256 * 1024;

/// The running torrents without a peer, since when, and those helped already (in this run of
/// DDM: the trackers stay with the torrent).
#[derive(Default)]
pub struct Lonely {
    since: HashMap<String, Instant>,
    helped: HashSet<String>,
}

impl Lonely {
    /// The downloading torrents now (hash, peers connected); those to give more trackers, each
    /// once.
    pub fn look<'a>(
        &mut self,
        running: impl Iterator<Item = (&'a str, usize)>,
        now: Instant,
    ) -> Vec<String> {
        let mut had = std::mem::take(&mut self.since);
        let mut alone = Vec::new();
        for (hash, peers) in running {
            if peers > 0 || self.helped.contains(hash) {
                continue;
            }
            let since = had.remove(hash).unwrap_or(now);
            if now.duration_since(since) >= ALONE {
                alone.push(hash.to_owned());
            }
            self.since.insert(hash.to_owned(), since);
        }
        alone
    }

    /// `hash` was given them.
    pub fn helped(&mut self, hash: &str) {
        self.since.remove(hash);
        self.helped.insert(hash.to_owned());
    }
}

/// The published list's trackers, as last fetched.
pub fn published() -> Vec<String> {
    state_dir()
        .and_then(|d| std::fs::read_to_string(d.join(FILE)).ok())
        .map(|t| mdm_torrent::trackers::from_list(&t, MOST))
        .unwrap_or_default()
}

/// Fetching the published list, one at a time.
#[derive(Default)]
pub struct List {
    busy: Arc<AtomicBool>,
    tried: Option<Instant>,
}

impl List {
    /// Fetches it when there is none or it is a day old, in the background, as DDM's own
    /// downloads go (Proxy / Socks applies). What isn't a list keeps the last good one.
    pub fn refresh(&mut self, rt: &tokio::runtime::Handle) {
        let Some(dir) = state_dir() else { return };
        if self.tried.is_some_and(|t| t.elapsed() < RETRY)
            || fresh(&dir.join(FILE))
            || self.busy.swap(true, Ordering::SeqCst)
        {
            return;
        }
        self.tried = Some(Instant::now());
        let busy = self.busy.clone();
        rt.spawn(async move {
            if let Err(e) = fetch(&dir).await {
                tracing::warn!("public trackers: {e}");
            }
            busy.store(false, Ordering::SeqCst);
        });
    }
}

fn fresh(file: &Path) -> bool {
    std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < EVERY)
}

async fn fetch(dir: &Path) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let got = dir.join("public-trackers.download");
    let address = url::Url::parse(LIST).expect("the list's address");
    let res = mdm_engine::fetch(address, &got, crate::settings::own_net(), |_, _| {}).await;
    let read = match res {
        Ok(_) if std::fs::metadata(&got).is_ok_and(|m| m.len() <= MOST_BYTES) => {
            std::fs::read_to_string(&got).map_err(|e| e.to_string())
        }
        Ok(_) => Err("too long for a list".to_owned()),
        Err(e) => Err(e.to_string()),
    };
    let _ = std::fs::remove_file(&got);
    mdm_engine::naming::remove_files_of(&got);
    let list = mdm_torrent::trackers::from_list(&read?, MOST);
    if list.is_empty() {
        return Err("no tracker in it".to_owned());
    }
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, list.join("\n"))
        .and_then(|()| std::fs::rename(&tmp, dir.join(FILE)))
        .map_err(|e| e.to_string())?;
    tracing::info!("public trackers: {} of them", list.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_alone_for_a_minute_is_helped_once() {
        let (mut l, t0) = (Lonely::default(), Instant::now());
        let at = |s| t0 + Duration::from_secs(s);
        assert!(l.look([("a", 0), ("b", 0)].into_iter(), t0).is_empty());
        // Someone came for b: its time starts again.
        assert!(l.look([("a", 0), ("b", 3)].into_iter(), at(30)).is_empty());
        assert_eq!(l.look([("a", 0), ("b", 0)].into_iter(), at(60)), ["a"]);
        // Not helped yet (no list there): said again until it is.
        assert_eq!(l.look([("a", 0), ("b", 0)].into_iter(), at(62)), ["a"]);
        l.helped("a");
        assert!(l.look([("a", 0)].into_iter(), at(300)).is_empty());
        // Stopped and started again: its minute starts again.
        assert!(l.look([("b", 0)].into_iter(), at(400)).is_empty());
        assert_eq!(l.look([("b", 0)].into_iter(), at(460)), ["b"]);
    }
}
