//! A download's file read while it still comes (a player plays it): how far it can be read from a
//! place, which parts of it are there, and the place whose bytes are to come next
//! ([`Reading::play_from`], `planner/ordered.rs`).

use super::*;

/// A running download, for what reads its file meanwhile. It holds nothing of the download back:
/// kept after the download ended, it says what there was.
#[derive(Clone)]
pub struct Reading(Arc<Shared>);

impl Download {
    /// This download, for what reads its file meanwhile.
    pub fn reading(&self) -> Reading {
        Reading(self.shared.clone())
    }
}

impl Reading {
    /// Where the finished file goes; None before the server's first answer.
    pub fn file(&self) -> Option<PathBuf> {
        self.0.view.lock().unwrap().file.clone()
    }

    /// The file's size, once known.
    pub fn size(&self) -> Option<u64> {
        self.0.view.lock().unwrap().size
    }

    /// The server sends the file only from its start: a place further on comes when it comes.
    pub fn only_in_order(&self) -> bool {
        self.0.view.lock().unwrap().resumable == Some(false)
    }

    /// The part file can be read from `at` up to here; `at` itself when its byte isn't there yet.
    pub fn there_from(&self, at: u64) -> u64 {
        self.0
            .planner
            .lock()
            .unwrap()
            .as_ref()
            .map_or(at, |p| p.written_from(at))
    }

    /// The parts of the file that are there, in order, neighbours joined.
    pub fn parts(&self) -> Vec<(u64, u64)> {
        let mut out: Vec<(u64, u64)> = Vec::new();
        if let Some(p) = self.0.planner.lock().unwrap().as_ref() {
            for s in p.segments().iter().filter(|s| s.cursor > s.start) {
                match out.last_mut() {
                    Some(l) if l.1 == s.start => l.1 = s.cursor,
                    _ => out.push((s.start, s.cursor)),
                }
            }
        }
        out
    }

    /// Somebody reads the file at `at` and waits there: what follows comes first, in order. The
    /// connections go there at once when the server is known to answer ranges (one that isn't
    /// would end the only answer that brings the file). None: nobody reads it any more.
    pub fn play_from(&self, at: Option<u64>) {
        let ranges = self.0.partial_seen.load(Ordering::Relaxed)
            || self.0.view.lock().unwrap().resumable == Some(true);
        if let Some(p) = self.0.planner.lock().unwrap().as_mut() {
            p.play_from(at, ranges);
        }
    }
}
