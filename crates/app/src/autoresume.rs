//! Downloads that failed because the network did (no connection, one gone quiet or broken off)
//! start again by themselves: soon at first, then every half minute, and after an hour of
//! failures every few minutes, for as long as the network stays away (a night, a trip): nobody
//! has to come back and press Resume. The moment the network is back (`App::route_changed`: an
//! adapter has an address again) every waiting download goes on at once. A download that got
//! bytes since its last failure starts counting again. Stopped by hand, finished or removed:
//! forgotten. Downloads in a running queue are the queue's to retry.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The first wait; doubled after each failure up to [`MOST`].
const FIRST: Duration = Duration::from_secs(5);
const MOST: Duration = Duration::from_secs(30);
/// Failures in a row (with no bytes between them) for about an hour; after them the waits are
/// [`LATER`].
pub const TRIES: u32 = 120;
const LATER: Duration = Duration::from_secs(120);

/// When a download that failed on the network starts again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub wait: Duration,
    /// This failure is the one after which the waits grow long ([`LATER`]): said once.
    pub slowing: bool,
}

#[derive(Default)]
pub struct AutoResume {
    /// id → (when to start it again, failures in a row, bytes it had at the last one).
    waiting: HashMap<u64, (Instant, u32, u64)>,
    /// Those started again: their count, kept for their next failure.
    running: HashMap<u64, (u32, u64)>,
}

impl AutoResume {
    /// Download `id` failed on the network with `downloaded` bytes: when it starts again.
    pub fn failed(&mut self, id: u64, downloaded: u64, now: Instant) -> Retry {
        let (tries, before) = self
            .running
            .remove(&id)
            .or_else(|| self.waiting.remove(&id).map(|(_, t, b)| (t, b)))
            .unwrap_or((0, downloaded));
        let tries = if downloaded > before {
            1
        } else {
            tries.saturating_add(1)
        };
        let wait = if tries > TRIES {
            LATER
        } else {
            (FIRST * 2u32.pow((tries - 1).min(8))).min(MOST)
        };
        self.waiting.insert(id, (now + wait, tries, downloaded));
        Retry {
            wait,
            slowing: tries == TRIES + 1,
        }
    }

    /// The downloads waiting for their next try, while the network is expected back: not those
    /// that only look for it now and then (its hour is over).
    pub fn soon(&self) -> impl Iterator<Item = u64> + '_ {
        self.waiting
            .iter()
            .filter(|(_, (_, tries, _))| *tries <= TRIES)
            .map(|(id, _)| *id)
    }

    /// The downloads whose wait is over, now counted as started again.
    pub fn due(&mut self, now: Instant) -> Vec<u64> {
        let due: Vec<u64> = self
            .waiting
            .iter()
            .filter(|(_, (at, ..))| *at <= now)
            .map(|(id, _)| *id)
            .collect();
        for id in &due {
            if let Some((_, tries, bytes)) = self.waiting.remove(id) {
                self.running.insert(*id, (tries, bytes));
            }
        }
        due
    }

    /// The network is back: every waiting download's wait is over now (its count of failures
    /// kept: one that fails again waits as it would have).
    pub fn network_back(&mut self, now: Instant) {
        for (at, ..) in self.waiting.values_mut() {
            *at = (*at).min(now);
        }
    }

    /// Finished, stopped by hand, removed, or failed some other way: not started again.
    pub fn forget(&mut self, id: u64) {
        self.waiting.remove(&id);
        self.running.remove(&id);
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Soon at first, every half minute, then every two minutes after about an hour: never
    /// given up (a night without the network needs nobody at the computer in the morning).
    #[test]
    fn waits_grow_then_hold_and_never_give_up() {
        let mut a = AutoResume::default();
        let t = Instant::now();
        let mut waits = Vec::new();
        for _ in 0..6 {
            let r = a.failed(1, 100, t);
            assert!(!r.slowing);
            waits.push(r.wait.as_secs());
            assert!(a.due(t).is_empty(), "not before its wait");
            assert_eq!(a.due(t + MOST), vec![1]);
        }
        assert_eq!(waits, [5, 10, 20, 30, 30, 30]);
        let mut total = waits.iter().sum::<u64>();
        for _ in 6..TRIES {
            total += a.failed(1, 100, t).wait.as_secs();
            a.due(t + LATER);
        }
        assert!(
            (3000..=4000).contains(&total),
            "about an hour of tries: {total} s"
        );
        let r = a.failed(1, 100, t);
        assert_eq!(
            r,
            Retry {
                wait: LATER,
                slowing: true
            },
            "said once"
        );
        a.due(t + LATER);
        for _ in 0..1000 {
            let r = a.failed(1, 100, t);
            assert_eq!(
                r,
                Retry {
                    wait: LATER,
                    slowing: false
                }
            );
            assert_eq!(a.due(t + LATER), vec![1]);
        }
    }

    #[test]
    fn bytes_since_the_last_failure_start_the_count_again() {
        let mut a = AutoResume::default();
        let t = Instant::now();
        for _ in 0..4 {
            a.failed(7, 10, t);
            a.due(t + MOST);
        }
        assert_eq!(a.failed(7, 500, t).wait, FIRST);
    }

    #[test]
    fn forgotten_ones_are_not_started() {
        let mut a = AutoResume::default();
        let t = Instant::now();
        a.failed(3, 0, t);
        a.forget(3);
        assert!(a.due(t + MOST).is_empty());
        assert_eq!(a.failed(3, 0, t).wait, FIRST, "counted from the start");
    }

    /// The network back: every waiting download goes on now, its count kept.
    #[test]
    fn the_network_back_starts_every_waiting_download_at_once() {
        let mut a = AutoResume::default();
        let t = Instant::now();
        for _ in 0..5 {
            a.failed(1, 0, t);
            a.due(t + MOST);
        }
        a.failed(1, 0, t);
        a.failed(2, 0, t);
        assert!(a.due(t + Duration::from_secs(1)).is_empty());
        a.network_back(t + Duration::from_secs(1));
        let mut due = a.due(t + Duration::from_secs(1));
        due.sort();
        assert_eq!(due, [1, 2]);
        assert_eq!(a.failed(1, 0, t).wait, MOST, "its count kept");
    }
}
