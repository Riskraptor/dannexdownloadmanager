//! Torrents nobody sends anything for give their queue place to the next download: one that has
//! taken nothing for a while goes on looking for peers beside the queue, and takes a place again
//! as soon as bytes come.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Without a byte for this long, a running torrent rests.
pub const QUIET: Duration = Duration::from_secs(3 * 60);

/// Torrents resting at once, at the most, in all queues: each still asks its trackers, the DHT and
/// its peers, so a long queue of torrents nobody shares doesn't start them all.
pub const MOST: usize = 12;

/// When each running torrent last took a byte.
#[derive(Default)]
pub struct Rest {
    seen: HashMap<u64, Seen>,
}

struct Seen {
    done: u64,
    since: Instant,
    resting: bool,
}

/// What changed for a torrent at a look.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn {
    /// It rests from now on: the queue goes on without it.
    Rests,
    /// Bytes came: it has a place again.
    Wakes,
}

impl Rest {
    /// The running torrents now (id, the bytes they have, whether they are being checked or look
    /// something up, which is work too); the ones whose standing changed.
    pub fn look(
        &mut self,
        running: impl Iterator<Item = (u64, u64, bool)>,
        now: Instant,
    ) -> Vec<(u64, Turn)> {
        let mut turns = Vec::new();
        let mut had = std::mem::take(&mut self.seen);
        let mut resting = had.values().filter(|s| s.resting).count();
        for (id, done, busy) in running {
            let mut s = had.remove(&id).unwrap_or(Seen {
                done,
                since: now,
                resting: false,
            });
            if busy || done != s.done {
                (s.done, s.since) = (done, now);
                if std::mem::take(&mut s.resting) {
                    resting -= 1;
                    turns.push((id, Turn::Wakes));
                }
            } else if !s.resting && resting < MOST && now.duration_since(s.since) >= QUIET {
                s.resting = true;
                resting += 1;
                turns.push((id, Turn::Rests));
            }
            self.seen.insert(id, s);
        }
        turns
    }

    pub fn resting(&self, id: u64) -> bool {
        self.seen.get(&id).is_some_and(|s| s.resting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_without_a_byte_rests_until_one_comes() {
        let (mut r, t0) = (Rest::default(), Instant::now());
        let at = |s| t0 + Duration::from_secs(s);
        assert!(r.look([(1, 10, false)].into_iter(), t0).is_empty());
        assert!(r.look([(1, 10, false)].into_iter(), at(179)).is_empty());
        assert_eq!(
            r.look([(1, 10, false)].into_iter(), at(180)),
            [(1, Turn::Rests)]
        );
        assert!(r.resting(1));
        assert!(
            r.look([(1, 10, false)].into_iter(), at(400)).is_empty(),
            "said once"
        );
        assert_eq!(
            r.look([(1, 11, false)].into_iter(), at(401)),
            [(1, Turn::Wakes)]
        );
        assert!(!r.resting(1));
        assert!(r.look([(1, 11, false)].into_iter(), at(500)).is_empty());
    }

    #[test]
    fn checking_its_files_is_not_resting_and_a_stopped_one_is_forgotten() {
        let (mut r, t0) = (Rest::default(), Instant::now());
        let at = |s| t0 + Duration::from_secs(s);
        r.look([(1, 0, true)].into_iter(), t0);
        assert!(r.look([(1, 0, true)].into_iter(), at(900)).is_empty());
        assert!(r.look([(1, 0, false)].into_iter(), at(901)).is_empty());
        assert_eq!(r.look([(1, 0, false)].into_iter(), at(1081)).len(), 1);
        r.look(std::iter::empty(), at(1082));
        assert!(
            !r.resting(1),
            "stopped: started again, it has its time again"
        );
        assert!(r.look([(1, 0, false)].into_iter(), at(1083)).is_empty());
    }

    #[test]
    fn only_so_many_rest_at_once() {
        let (mut r, t0) = (Rest::default(), Instant::now());
        let all = || (0..MOST as u64 + 5).map(|id| (id, 0, false));
        r.look(all(), t0);
        let later = t0 + QUIET;
        assert_eq!(r.look(all(), later).len(), MOST);
        assert!(
            r.look(all(), later + QUIET).is_empty(),
            "the others keep their places"
        );
        // One of them wakes: another may rest.
        let turns = r.look(
            all().map(|(id, _, b)| (id, u64::from(id == 0), b)),
            later + QUIET,
        );
        assert!(turns.contains(&(0, Turn::Wakes)));
        assert_eq!(turns.len(), 2);
    }
}
