//! A download's sources: the clients known to have its file, when each is tried next, what it
//! has, and where DDM waits in its queue.

use std::collections::HashMap;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use crate::Md4Hash;

/// A source: a client's address, or its low ID at DDM's server (reached by a callback).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Addr(SocketAddrV4),
    Low(u32),
}

#[derive(Clone, Debug)]
pub(crate) struct Source {
    /// When it may be tried next.
    pub next_try: Instant,
    /// A connection to it is open or being opened.
    pub busy: bool,
    /// Its user hash, once it said hello (an uploader calling back is known by it).
    pub user_hash: Option<Md4Hash>,
    /// The parts it has, as it last said (one flag per part); None before it said.
    pub has: Option<Vec<bool>>,
    /// Tries in a row that failed (no answer, refused).
    pub fails: u32,
    /// DDM's place in its upload queue, while it waits there.
    pub rank: Option<u32>,
    /// It doesn't have the file, or sent wrong data: never asked again.
    pub bad: bool,
}

impl Source {
    pub fn new() -> Source {
        Source {
            next_try: Instant::now(),
            busy: false,
            user_hash: None,
            has: None,
            fails: 0,
            rank: None,
            bad: false,
        }
    }

    /// Tried and failed: later each time (up to four waits), given up after six.
    pub fn failed(&mut self, wait: Duration) {
        self.busy = false;
        self.fails += 1;
        if self.fails >= 6 {
            self.bad = true;
        }
        self.next_try = Instant::now() + wait * self.fails.min(4);
    }

    /// Done with for now: tried again after `wait`.
    pub fn later(&mut self, wait: Duration) {
        self.busy = false;
        self.next_try = Instant::now() + wait;
    }
}

/// How many sources have each of `count` parts (one whose parts are unknown counts as having
/// none).
pub(crate) fn availability(sources: &HashMap<Key, Source>, count: usize) -> Vec<u32> {
    let mut avail = vec![0u32; count];
    for s in sources.values().filter(|s| !s.bad) {
        if let Some(has) = &s.has {
            for (a, h) in avail.iter_mut().zip(has) {
                *a += u32::from(*h);
            }
        }
    }
    avail
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rarity_counts_complete_and_partial_sources() {
        let mut m = HashMap::new();
        let mut complete = Source::new();
        complete.has = Some(vec![true; 3]);
        let mut partial = Source::new();
        partial.has = Some(vec![false, true, true]);
        let mut gone = Source::new();
        gone.has = Some(vec![true, true, true]);
        gone.bad = true;
        m.insert(Key::Low(1), complete);
        m.insert(Key::Low(2), partial);
        m.insert(Key::Low(3), gone);
        m.insert(Key::Low(4), Source::new());
        assert_eq!(availability(&m, 3), vec![1, 2, 2]);
    }

    #[test]
    fn failures_wait_longer_then_give_up() {
        let mut s = Source::new();
        s.busy = true;
        s.failed(Duration::from_secs(10));
        assert!(!s.busy && !s.bad && s.next_try > Instant::now());
        for _ in 0..5 {
            s.failed(Duration::from_secs(10));
        }
        assert!(s.bad);
    }
}
