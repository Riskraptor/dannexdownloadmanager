//! Finished downloads waiting to be told. One alone shows IDM's Download complete box; when more
//! than one waits (they finished while windows waited, hold.rs, or behind the box being read),
//! one window lists them all (`dialogs::CompleteMany`). "Later" puts them off for a while, or to
//! DDM's next start, and what finishes meanwhile joins them without a window of its own.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::hold::Busy;

/// A download that ended, as its window tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub id: u64,
    /// Where its file came from (`Item::file_address`).
    pub url: String,
    /// A video's web page, when `url` is its stream's.
    pub page: Option<String>,
    pub path: PathBuf,
    pub size: u64,
    /// What went wrong besides, in the interface language (a video's subtitles): shown with it.
    pub notices: Vec<String>,
    /// How long it took and how much came, for its time and average speed.
    pub spent: Spent,
    /// It failed while windows waited, and why: it is listed with the others, with Try again.
    pub failed: Option<String>,
}

/// A download's time at work and what came over the network in it (the runs added up, the pauses
/// between them left out), for "how long it took" and its average speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spent {
    pub ms: u64,
    pub bytes: u64,
}

impl Spent {
    pub fn is_empty(&self) -> bool {
        self.ms == 0
    }

    /// `ms` more at work, `bytes` come in it.
    pub fn add(&mut self, ms: u64, bytes: u64) {
        self.ms = self.ms.saturating_add(ms);
        self.bytes = self.bytes.saturating_add(bytes);
    }

    /// The average speed in bytes a second, once there is enough to tell one by: a file copied
    /// in a blink has no speed worth a number.
    pub fn average(&self) -> Option<f64> {
        (self.ms >= 500 && self.bytes > 0).then(|| self.bytes as f64 * 1000.0 / self.ms as f64)
    }
}

/// The finished downloads put off with "Later" (saved: DDM may be closed and started meanwhile).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Later {
    /// When they are told again, in seconds since the epoch; 0: when DDM starts again.
    pub at: i64,
    pub ids: Vec<u64>,
}

/// More than these are never kept: the oldest go (they are in the list all the same).
const KEPT: usize = 500;

impl Later {
    /// Whether the time has come at `now`; `started`: this DDM started after they were put off.
    pub fn due(&self, now: i64, started: bool) -> bool {
        if self.at == 0 {
            started
        } else {
            now >= self.at
        }
    }

    fn join(&mut self, id: u64) {
        self.ids.retain(|x| *x != id);
        self.ids.push(id);
        let over = self.ids.len().saturating_sub(KEPT);
        self.ids.drain(..over);
    }
}

/// What to open now for the downloads waiting ([`Finished::next`]).
#[derive(Debug, PartialEq, Eq)]
pub enum Open {
    Nothing,
    /// IDM's box, for this one.
    One(Told),
    /// The list, for these.
    Many(Vec<Told>),
}

/// The finished downloads no window has told yet.
#[derive(Debug, Default)]
pub struct Finished {
    waiting: Vec<Told>,
    /// What the windows waited for while one of these came (the list says so).
    during: Option<Busy>,
    /// "Later" was chosen in an earlier run of DDM: those kept for the next start are due.
    started: bool,
}

impl Finished {
    /// The start of a run: what was put off to it is due.
    pub fn at_start() -> Self {
        Finished {
            started: true,
            ..Default::default()
        }
    }

    /// `told` ended; `busy`: what windows wait for now, if they do.
    pub fn push(&mut self, told: Told, busy: Option<Busy>) {
        self.forget(told.id);
        self.waiting.push(told);
        let over = self.waiting.len().saturating_sub(KEPT);
        self.waiting.drain(..over);
        self.during = busy.or(self.during);
    }

    /// Download `id` is gone, or runs again: nothing left to tell of it.
    pub fn forget(&mut self, id: u64) {
        self.waiting.retain(|t| t.id != id);
    }

    /// Only those `wanted` says are still to be told.
    pub fn keep(&mut self, wanted: impl Fn(&Told) -> bool) {
        self.waiting.retain(wanted);
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
        self.during = None;
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Each one waiting, to follow a move or a rename.
    pub fn each(&mut self) -> impl Iterator<Item = &mut Told> {
        self.waiting.iter_mut()
    }

    /// Everything waiting and what it waited for, for the list window.
    pub fn take(&mut self) -> (Vec<Told>, Option<Busy>) {
        (std::mem::take(&mut self.waiting), self.during.take())
    }

    /// What was put off and is due now, taken from `later` as ids (the list knows the rest).
    pub fn due(&mut self, later: &mut Option<Later>, now: i64) -> Vec<u64> {
        // "When DDM starts again" is said once, as the run begins: put off so in this run, it
        // waits for the next.
        let started = std::mem::take(&mut self.started);
        if !later.as_ref().is_some_and(|l| l.due(now, started)) {
            return Vec::new();
        }
        later.take().map(|l| l.ids).unwrap_or_default()
    }

    /// Those waiting join the ones put off; true when any did.
    pub fn put_off(&mut self, later: &mut Later) -> bool {
        let any = !self.waiting.is_empty();
        for t in self.waiting.drain(..) {
            later.join(t.id);
        }
        self.during = None;
        any
    }

    /// What opens now, when nothing holds it: nothing while the one box is open (its "Show all"
    /// opens the list), the box for one alone, the list for more.
    pub fn next(&mut self, box_open: bool) -> Open {
        if box_open {
            return Open::Nothing;
        }
        match self.waiting.len() {
            0 => Open::Nothing,
            1 if self.waiting[0].failed.is_none() => {
                self.during = None;
                Open::One(self.waiting.remove(0))
            }
            // A failure alone is in the list already, red: no window for it.
            1 => {
                self.clear();
                Open::Nothing
            }
            _ => Open::Many(std::mem::take(&mut self.waiting)),
        }
    }

    /// What the windows waited for (once, for the list that opens).
    pub fn during(&mut self) -> Option<Busy> {
        self.during.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(id: u64) -> Told {
        Told {
            id,
            url: format!("https://example.com/{id}"),
            page: None,
            path: PathBuf::from(format!("{id}.zip")),
            size: 10,
            notices: Vec::new(),
            spent: Spent::default(),
            failed: None,
        }
    }

    #[test]
    fn one_is_a_box_and_more_are_a_list() {
        let mut f = Finished::default();
        assert_eq!(f.next(false), Open::Nothing);
        f.push(told(1), None);
        assert_eq!(f.next(false), Open::One(told(1)));
        // Behind the box being read they wait, whatever their number.
        f.push(told(2), None);
        f.push(told(3), None);
        assert_eq!(f.next(true), Open::Nothing);
        assert_eq!(f.len(), 2);
        assert_eq!(f.next(false), Open::Many(vec![told(2), told(3)]));
        assert_eq!(f.len(), 0);
    }

    #[test]
    fn a_download_is_told_once_as_it_is_last() {
        let mut f = Finished::default();
        let mut bad = told(1);
        bad.failed = Some("No connection".into());
        f.push(bad.clone(), Some(Busy::FullScreen));
        f.push(told(2), Some(Busy::FullScreen));
        // Tried again by itself, it came through: told as finished, once.
        f.push(told(1), None);
        assert_eq!(f.next(false), Open::Many(vec![told(2), told(1)]));
        assert_eq!(f.during(), Some(Busy::FullScreen));
        assert_eq!(f.during(), None);
        // A failure alone opens nothing.
        f.push(bad, Some(Busy::Away));
        assert_eq!(f.next(false), Open::Nothing);
        assert_eq!(f.len(), 0);
    }

    #[test]
    fn later_is_due_at_its_time_or_at_the_next_start() {
        let mut f = Finished::default();
        f.push(told(1), None);
        let mut later = Later {
            at: 1000,
            ids: vec![7],
        };
        assert!(f.put_off(&mut later));
        assert_eq!(later.ids, [7, 1]);
        let mut kept = Some(later);
        assert!(f.due(&mut kept, 999).is_empty());
        assert_eq!(f.due(&mut kept, 1000), [7, 1]);
        assert_eq!(kept, None);
        // Kept for the next start: not in this run, at once in the next.
        let mut kept = Some(Later {
            at: 0,
            ids: vec![3],
        });
        assert!(f.due(&mut kept, i64::MAX).is_empty());
        assert_eq!(Finished::at_start().due(&mut kept, 5), [3]);
    }

    #[test]
    fn the_average_speed_needs_something_to_tell_it_by() {
        let mut s = Spent::default();
        assert_eq!(s.average(), None);
        s.add(200, 5_000_000);
        assert_eq!(s.average(), None);
        s.add(1800, 5_000_000);
        assert_eq!(s.average(), Some(5_000_000.0));
    }
}
