//! What a torrent's trackers say of its swarm (`mdm_torrent::scrape`: seeds, peers, finished
//! downloads), for its Trackers tab: asked when the tab shows the torrent, again at most every
//! [`SCRAPE_EVERY`] (trackers ask clients not to scrape them often), off the window's thread.

use super::*;

/// How long a torrent's scrapes are shown before its trackers are asked again.
pub const SCRAPE_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// How long a finished torrent's count of the others sharing it is believed (`Host::others`):
/// about as often as trackers want to be asked.
const OTHERS_EVERY: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// The most torrents whose scrapes are kept (the progress windows open at once, at most).
const KEPT: usize = 32;

/// A torrent's trackers as last asked.
#[derive(Clone, Debug, Default)]
pub struct Scraped {
    /// When they were last asked (None: never answered yet).
    pub at: Option<std::time::Instant>,
    /// Asking now.
    pub busy: bool,
    /// Each tracker and what it said.
    pub trackers: Vec<(String, mdm_torrent::Scrape)>,
}

impl Host {
    /// What `hash`'s trackers said when last asked; they are asked again in the background when
    /// that is older than [`SCRAPE_EVERY`] (or never was), the session running. Never waits:
    /// the window's thread asks this; `ctx` is drawn again when the answers come.
    pub fn scrapes(&self, rt: &tokio::runtime::Handle, hash: &str, ctx: &egui::Context) -> Scraped {
        let mut all = self.scrapes.lock().unwrap();
        let now = all.get(hash).cloned().unwrap_or_default();
        let stale = now.at.is_none_or(|t| t.elapsed() >= SCRAPE_EVERY);
        if !stale || now.busy {
            return now;
        }
        let Some(t) = self.get() else {
            return now;
        };
        if all.len() >= KEPT && !all.contains_key(hash) {
            all.clear();
        }
        all.entry(hash.to_owned()).or_default().busy = true;
        let (cache, key, ctx) = (self.scrapes.clone(), hash.to_owned(), ctx.clone());
        rt.spawn(async move {
            let trackers = t.scrape(&key).await;
            cache.lock().unwrap().insert(
                key,
                Scraped {
                    at: Some(std::time::Instant::now()),
                    busy: false,
                    trackers,
                },
            );
            ctx.request_repaint();
        });
        all.get(hash).cloned().unwrap_or_default()
    }
}

/// How many others share a torrent, as its trackers last said.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Others {
    at: Option<std::time::Instant>,
    busy: bool,
    seeds: Option<u32>,
}

impl Host {
    /// How many others have the whole of finished `hash`, which this session shares: what its
    /// trackers said at most [`OTHERS_EVERY`] ago (the one that knows most of them, less this
    /// computer). None until one answered. Asked in the background, one torrent at a time;
    /// never waits.
    pub fn others(&self, rt: &tokio::runtime::Handle, hash: &str) -> Option<u32> {
        let mut all = self.others.lock().unwrap();
        let now = all.get(hash).copied().unwrap_or_default();
        let stale = now.at.is_none_or(|t| t.elapsed() >= OTHERS_EVERY);
        if !stale || all.values().any(|o| o.busy) {
            return now.seeds;
        }
        let Some(t) = self.get() else {
            return now.seeds;
        };
        all.entry(hash.to_owned()).or_default().busy = true;
        let (cache, key) = (self.others.clone(), hash.to_owned());
        rt.spawn(async move {
            let said = t.scrape(&key).await;
            let others = Others {
                at: Some(std::time::Instant::now()),
                busy: false,
                // No answer this time: what was known stays.
                seeds: others_of(&said).or(now.seeds),
            };
            cache.lock().unwrap().insert(key, others);
        });
        now.seeds
    }

    /// `hash`'s count is asked for again (it was started by hand).
    pub fn forget_others(&self, hash: &str) {
        self.others.lock().unwrap().remove(hash);
    }
}

/// The seeds of the tracker that knows most, without this computer (it tells them it has it all).
fn others_of(said: &[(String, mdm_torrent::Scrape)]) -> Option<u32> {
    let seeds = said.iter().filter_map(|(_, s)| match s {
        mdm_torrent::Scrape::Counts(c) => Some(c.seeds),
        _ => None,
    });
    seeds.max().map(|n| n.saturating_sub(1))
}

/// What a tracker said, in a few words for its row: its numbers, or why there are none.
pub fn scrape_status(s: &mdm_torrent::Scrape) -> String {
    use mdm_torrent::Scrape as S;
    match s {
        // i18n: a tracker's status in a torrent's Trackers tab: it answered with the swarm's numbers
        S::Counts(_) => crate::i18n::t("Working").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: it answered, without numbers for this torrent
        S::NotListed => crate::i18n::t("Doesn't list it").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: its address doesn't allow asking it for numbers
        S::Unsupported => crate::i18n::t("Can't be asked").to_owned(),
        // i18n: a tracker's status in a torrent's Trackers tab: DDM doesn't contact it (on this computer or the local network, or UDP behind a proxy)
        S::Skipped => crate::i18n::t("Not contacted").to_owned(),
        S::Failed(why) if why.is_empty() => crate::i18n::t("Not working").to_owned(),
        S::Failed(why) => crate::i18n::fmt(
            // i18n: a tracker's status in a torrent's Trackers tab: it failed; {reason} why (the tracker's own words or the error)
            crate::i18n::t("Not working: {reason}"),
            &[("reason", &crate::i18n::ltr(why))],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_others_sharing_are_the_most_a_tracker_knows_less_this_computer() {
        let counts = |seeds| {
            mdm_torrent::Scrape::Counts(mdm_torrent::Counts {
                seeds,
                peers: 40,
                downloaded: 9,
            })
        };
        let said = |all: Vec<mdm_torrent::Scrape>| {
            let all: Vec<_> = all.into_iter().map(|s| ("t".to_owned(), s)).collect();
            others_of(&all)
        };
        assert_eq!(said(vec![counts(3), counts(12), counts(7)]), Some(11));
        assert_eq!(said(vec![counts(0)]), Some(0));
        // None that answers says nothing: it goes on being shared.
        let silent = mdm_torrent::Scrape::Failed(String::new());
        assert_eq!(said(vec![silent, mdm_torrent::Scrape::NotListed]), None);
        assert_eq!(said(Vec::new()), None);
    }
}
