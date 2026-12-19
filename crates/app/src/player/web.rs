//! An ordinary download (a video or a song from the web) played while it downloads: DDM's
//! loopback server reads its part file as it fills, and what the player waits for comes next
//! (`mdm_engine::download::Reading::play_from`). The app says how the download goes
//! ([`WebFile::set`]): it may be stopped and started again, and once it is done the finished file
//! is read instead, without the player noticing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_debrid::stream::{Growing, OnDisk};
use mdm_engine::download::Reading;

use super::server::{Coming, Files, Stream, futures_like::BoxFuture};

/// A reader that still waits asks for its place again this often: the download may have begun
/// anew, or another reader's place may have come first meanwhile.
const ASK_AGAIN: Duration = Duration::from_secs(3);

/// How the download goes now, as the app sees it.
#[derive(Clone, Default)]
pub struct Now {
    /// It runs, or ran last (what it brought is still in its part file).
    pub reading: Option<Reading>,
    /// Done: the finished file.
    pub done: Option<PathBuf>,
    /// It is in the list no more.
    pub gone: bool,
    /// Bytes a second.
    pub rate: f64,
    /// Why nothing comes, in words, when the download knows.
    pub why: Option<String>,
}

/// The file of one download, as the player reads it.
pub struct WebFile {
    size: u64,
    now: Mutex<Now>,
}

impl WebFile {
    pub fn new(size: u64, now: Now) -> Arc<WebFile> {
        Arc::new(WebFile {
            size,
            now: Mutex::new(now),
        })
    }

    /// How its download goes now.
    pub fn set(&self, now: Now) {
        *self.lock() = now;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What can be read from `at` on, for the reader `r`; a place that isn't there is asked for.
    fn from(&self, at: u64, r: &mut Reader) -> OnDisk {
        let now = self.lock().clone();
        if let Some(path) = now.done {
            return OnDisk::Whole(path);
        }
        if now.gone {
            return OnDisk::Gone;
        }
        let Some(reading) = now.reading else {
            return OnDisk::Nothing;
        };
        let to = reading.there_from(at);
        if to <= at {
            if r.asked
                .is_none_or(|(p, when)| p != at || when.elapsed() >= ASK_AGAIN)
            {
                reading.play_from(Some(at));
                r.asked = Some((at, Instant::now()));
            }
            return OnDisk::Nothing;
        }
        r.asked = None;
        if r.part.is_none() {
            r.part = reading.file().and_then(|dest| part_of(&dest));
        }
        match &r.part {
            Some(part) => OnDisk::Coming(part.clone(), to),
            None => OnDisk::Nothing,
        }
    }
}

impl Drop for WebFile {
    /// The player is gone: the download goes on as usual.
    fn drop(&mut self) {
        if let Some(r) = &self.lock().reading {
            r.play_from(None);
        }
    }
}

/// Where the bytes of the download going to `dest` are: its part file, or the finished file in
/// the moment before the app hears that it is done.
fn part_of(dest: &Path) -> Option<PathBuf> {
    mdm_engine::naming::part_paths(dest)
        .into_iter()
        .chain([dest.to_owned()])
        .find(|p| p.is_file())
}

/// One reader's own: the place it asked for last, and the file it reads.
#[derive(Default)]
struct Reader {
    asked: Option<(u64, Instant)>,
    part: Option<PathBuf>,
}

/// A [`WebFile`] as DDM's server has it: one file, index 0.
pub struct Served(pub Arc<WebFile>);

impl Files for Served {
    fn open(&self, _: usize) -> BoxFuture<std::io::Result<Box<dyn Stream>>> {
        let (file, mut reader) = (self.0.clone(), Reader::default());
        Box::pin(async move {
            let size = file.size;
            let stream = Growing::new(size, Box::new(move |at| file.from(at, &mut reader)));
            Ok(Box::new(stream) as Box<dyn Stream>)
        })
    }

    fn coming(&self, _: usize) -> Option<Coming> {
        let now = self.0.lock().clone();
        let size = self.0.size;
        Some(Coming {
            size,
            parts: match (&now.done, &now.reading) {
                (Some(_), _) => vec![(0, size)],
                (None, Some(r)) => r.parts(),
                (None, None) => Vec::new(),
            },
            rate: now.rate,
            in_order: now
                .reading
                .as_ref()
                .is_some_and(mdm_engine::download::Reading::only_in_order),
            why: now.why,
        })
    }

    fn whole(&self, _: usize) -> Option<PathBuf> {
        self.0.lock().done.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_engine::{Destination, Download, Options, Request};
    use mdm_labserver::{Config, Faults, LabServer, content};

    const SIZE: usize = 24 << 20;

    async fn download(faults: &str, dir: &Path) -> (LabServer, Download) {
        let s = LabServer::start(Config {
            faults: Faults::parse(faults).unwrap(),
            ..Config::default()
        })
        .await
        .unwrap();
        let dl = Download::start(
            Request {
                url: s.url("/gen/24M/film.mp4?seed=7").parse().unwrap(),
                headers: Default::default(),
                dest: Destination::Dir(dir.to_owned()),
            },
            Options {
                max_connections: 4,
                parts_beside: true,
                ..Options::default()
            },
        );
        while dl.snapshot().downloaded == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        (s, dl)
    }

    fn want(from: usize, len: usize) -> Vec<u8> {
        let mut v = vec![0; len];
        content::fill(7, from as u64, &mut v);
        v
    }

    async fn get(url: &str, from: usize, len: usize) -> Vec<u8> {
        let r = reqwest::Client::new()
            .get(url)
            .header("Range", format!("bytes={from}-{}", from + len - 1))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 206);
        r.bytes().await.unwrap().to_vec()
    }

    /// What a player reads of a film from the web: its end first, its start, then further on.
    /// Each comes long before the download gets there by itself; the last read goes on over the
    /// download's end, into the finished file.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_player_reads_a_download_as_it_comes() {
        let dir = tempfile::tempdir().unwrap();
        let (_s, dl) = download("rate=1M", dir.path()).await;
        let file = WebFile::new(
            SIZE as u64,
            Now {
                reading: Some(dl.reading()),
                ..Now::default()
            },
        );
        let server = super::super::server::start(
            &tokio::runtime::Handle::current(),
            Arc::new(Served(file.clone())),
            vec![("film.mp4".into(), false)],
            None,
            Default::default(),
        )
        .unwrap();
        let url = server.url(0, "film.mp4");
        let began = Instant::now();
        for from in [SIZE - (64 << 10), 0, 13 << 20] {
            assert!(get(&url, from, 64 << 10).await == want(from, 64 << 10));
        }
        assert!(
            began.elapsed() < Duration::from_secs(4),
            "{:?} of a 6 s download",
            began.elapsed()
        );
        let shown = Served(file.clone()).coming(0).unwrap();
        assert!(shown.parts.len() >= 2 && !shown.in_order, "{shown:?}");
        assert!(Served(file.clone()).whole(0).is_none());
        // Read to the end while it ends.
        let (tail, done) = tokio::join!(get(&url, 13 << 20, SIZE - (13 << 20)), dl.wait());
        assert!(tail == want(13 << 20, SIZE - (13 << 20)));
        // And again, from the finished file.
        let path = done.unwrap().path;
        file.set(Now {
            done: Some(path.clone()),
            ..Now::default()
        });
        assert!(get(&url, 5 << 20, 1 << 20).await == want(5 << 20, 1 << 20));
        assert_eq!(Served(file.clone()).whole(0), Some(path));
        assert_eq!(Served(file).coming(0).unwrap().parts, [(0, SIZE as u64)]);
    }

    /// A download taken out of the list ends what reads it, instead of leaving it waiting.
    #[tokio::test]
    async fn a_download_gone_ends_its_readers() {
        use tokio::io::AsyncReadExt;
        let file = WebFile::new(1000, Now::default());
        let mut r = Served(file.clone()).open(0).await.unwrap();
        let read = tokio::spawn(async move { r.read_u8().await });
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(!read.is_finished());
        file.set(Now {
            gone: true,
            ..Now::default()
        });
        assert!(read.await.unwrap().is_err());
    }
}
