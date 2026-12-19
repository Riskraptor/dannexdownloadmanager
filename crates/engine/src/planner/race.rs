//! The end of a download over several networks: nothing is left to share out, and the last part
//! sits on a slow one. A free connection of another network fetches that part too, into memory,
//! and whoever has it whole first keeps it ([`Planner::race`]). Only where the newcomer should
//! be done in less than half the holder's time, so that a race is rarely run for nothing, and
//! never more than two on one part.

use std::time::Duration;

use super::*;

/// A part is raced for once its connection has had it this long.
const HELD: Duration = Duration::from_secs(2);
/// A holder silent this long counts as bringing nothing, whatever its pace was.
const QUIET: Duration = Duration::from_millis(1500);
/// The most left of a part that is fetched twice (it waits in memory).
pub const MOST: u64 = 4 << 20;
/// Races at once: what they hold in memory stays under this many [`MOST`].
const AT_ONCE: usize = 8;
/// On top of the newcomer's own estimate, before the two are compared.
const SLACK: Duration = Duration::from_secs(1);

/// A part being fetched by a second connection: `[from, to)` of the segment that starts at
/// `start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Race {
    pub start: u64,
    pub from: u64,
    pub to: u64,
}

impl Planner {
    /// A part worth fetching a second time on free worker `w`, whose next request should go at
    /// `pace`: the one that would take its holder the longest, among the holders `may` allows.
    /// The race ends with [`race_over`](Self::race_over).
    pub fn race(
        &mut self,
        w: WorkerId,
        pace: Pace,
        may: impl Fn(WorkerId) -> bool,
    ) -> Option<Race> {
        if pace.speed == 0 || self.racing.len() >= AT_ONCE {
            return None;
        }
        let (seg, _) = self
            .segs
            .iter()
            .filter(|s| {
                (1..=MOST).contains(&s.unclaimed())
                    && s.worker.is_some_and(|h| h != w && may(h))
                    && s.given_at.is_none_or(|t| t.elapsed() >= HELD)
                    && !self.racing.values().any(|start| *start == s.start)
            })
            .map(|s| {
                let quiet = s
                    .heard_at
                    .or(s.given_at)
                    .is_some_and(|t| t.elapsed() >= QUIET);
                let speed = s
                    .worker
                    .filter(|_| s.receiving && !quiet)
                    .and_then(|h| self.speeds.get(&h).copied())
                    .unwrap_or(0);
                // Nothing coming, or no pace known after two seconds: the longest there is.
                let left = if speed == 0 {
                    f64::INFINITY
                } else {
                    s.unclaimed() as f64 / speed as f64
                };
                (s, left)
            })
            .filter(|(s, left)| {
                let mine = pace.setup.as_secs_f64() + s.unclaimed() as f64 / pace.speed as f64;
                *left >= 2.0 * (SLACK.as_secs_f64() + mine)
            })
            .max_by(|(a, x), (b, y)| {
                // The one a player waits for before any other.
                self.after_play(b.reserved)
                    .cmp(&self.after_play(a.reserved))
                    .then(x.total_cmp(y))
                    .then(a.unclaimed().cmp(&b.unclaimed()))
            })?;
        let race = Race {
            start: seg.start,
            from: seg.reserved,
            to: seg.end,
        };
        self.racing.insert(w, race.start);
        Some(race)
    }

    /// Whether worker `w` should go on with `race`: its part still has bytes its holder hasn't
    /// received, and no player waits for something else (`play_from`).
    pub fn race_on(&self, w: WorkerId, race: &Race) -> bool {
        self.raced(w, race).is_some()
    }

    /// The segment `race`'s part is in now. It may have been cut since (a player's order), or
    /// given back and taken by another connection.
    fn raced(&self, w: WorkerId, race: &Race) -> Option<usize> {
        if self.racing.get(&w) != Some(&race.start) {
            return None;
        }
        self.segs.iter().position(|s| {
            s.start == race.start && s.unclaimed() > 0 && s.reserved < race.to && race.from < s.end
        })
    }

    /// Worker `w` has all of `race`'s part: what its holder hasn't received yet is `w`'s now,
    /// from the returned position on; to be claimed at once, under the same lock (a part nothing
    /// was claimed of can be taken over). None: the holder was first.
    pub fn race_won(&mut self, w: WorkerId, race: &Race) -> Option<u64> {
        let i = self.raced(w, race)?;
        self.release(w);
        // Releasing `w` never moves the others' segments. Bytes a holder that failed had only
        // claimed are before what was fetched: they stay with the segment.
        let end = self.segs[i].end;
        let at = self.segs[i].reserved.max(race.from);
        let to = end.min(race.to);
        let mut mine = fresh(at, to, Some(w));
        // It has its bytes: no free connection may take it over.
        mine.receiving = true;
        if at == self.segs[i].start {
            self.segs[i] = mine;
        } else {
            // The holder writes what it claimed; that completes its shortened segment.
            self.segs[i].end = at;
            self.segs.insert(i + 1, mine);
        }
        if to < end {
            let i = self.segs.iter().position(|s| s.start == at)?;
            self.segs.insert(i + 1, fresh(to, end, None));
        }
        Some(at)
    }

    /// Worker `w` no longer races.
    pub fn race_over(&mut self, w: WorkerId) {
        self.racing.remove(&w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ago(secs: u64) -> Option<std::time::Instant> {
        std::time::Instant::now().checked_sub(Duration::from_secs(secs))
    }

    fn pace(speed: u64) -> Pace {
        Pace {
            speed,
            setup: Duration::from_millis(100),
        }
    }

    /// One segment of 1 MiB held by worker 0 for five seconds, 256 KiB of it received at
    /// `speed`.
    fn held(speed: u64) -> Planner {
        let mut p = Planner::new(1 << 20, 4096);
        p.assign(0, None);
        assert_eq!(p.claim(0, 0, 256 << 10), Claim::Granted(256 << 10));
        p.set_speed(0, speed);
        p.segs[0].given_at = ago(5);
        p
    }

    #[test]
    fn a_race_is_run_only_where_it_should_pay() {
        // 768 KiB left at 100 KB/s is 7.9 s; a newcomer at 5 MB/s needs 0.25 s.
        assert!(held(100_000).race(1, pace(5_000_000), |_| true).is_some());
        // At 1 MB/s it is done in 0.8 s: not worth a second request.
        assert!(held(1_000_000).race(1, pace(5_000_000), |_| true).is_none());
        // Nor with a newcomer no faster, nor for a connection of the same network.
        assert!(held(100_000).race(1, pace(150_000), |_| true).is_none());
        assert!(held(100_000).race(1, pace(5_000_000), |_| false).is_none());
        // Nor before the holder had its two seconds.
        let mut p = held(100_000);
        p.segs[0].given_at = ago(1);
        assert!(p.race(1, pace(5_000_000), |_| true).is_none());
        // One newcomer a part.
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        assert!(p.race(2, pace(5_000_000), |_| true).is_none());
        p.race_over(1);
        assert_eq!(p.race(2, pace(5_000_000), |_| true), Some(r));
    }

    /// The newcomer wins: it gets what the holder hasn't received, the holder writes what it
    /// has and is done. The whole file is covered once.
    #[test]
    fn the_winner_takes_what_is_left() {
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        assert_eq!((r.from, r.to), (256 << 10, 1 << 20));
        // Meanwhile the holder received 64 KiB more.
        p.claim(0, 256 << 10, 64 << 10);
        let at = p.race_won(1, &r).unwrap();
        assert_eq!(at, 320 << 10);
        let n = (1 << 20) - at;
        assert_eq!(p.claim(1, at, n), Claim::Granted(n));
        assert_eq!(p.claim(0, at, 4096), Claim::Granted(0));
        assert!(!p.absorb_next(0, 1 << 20), "never the winner's part");
        assert_eq!(p.commit(0, at), Some(at), "the holder is done");
        assert_eq!(p.commit(1, 1 << 20), Some(1 << 20));
        assert!(p.is_complete());
        assert_eq!(p.downloaded(), 1 << 20);
        assert!(Planner::resume(1 << 20, 4096, &p.save()).is_ok());
    }

    /// The holder fails with bytes it had claimed and never wrote, from before what is fetched:
    /// the winner takes what it has, those stay open.
    #[test]
    fn what_a_failed_holder_never_wrote_is_not_the_winners() {
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        p.release(0);
        assert!(p.race_on(1, &r));
        assert_eq!(p.race_won(1, &r), Some(256 << 10));
        assert_eq!(p.claim(1, 256 << 10, 768 << 10), Claim::Granted(768 << 10));
        p.commit(1, 1 << 20);
        let a = p.assign(2, None).unwrap();
        assert_eq!((a.from, a.to), (0, 256 << 10));
        assert!(Planner::resume(1 << 20, 4096, &p.save()).is_ok());
    }

    /// The file is played meanwhile, and the player's order cuts the raced part: the winner takes
    /// what is left of it, and the cut off part stays with the connection that has it.
    #[test]
    fn a_player_can_cut_a_raced_part() {
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        // The player waits at 600 KiB: another connection goes there.
        p.set_play_part(512 << 10);
        p.play_from(Some(600 << 10), false);
        let a = p.assign(2, None).unwrap();
        assert_eq!((a.from, a.to), (600 << 10, 1 << 20));
        assert!(p.race_on(1, &r));
        assert_eq!(p.race_won(1, &r), Some(256 << 10));
        let n = 344 << 10;
        assert_eq!(p.claim(1, 256 << 10, 768 << 10), Claim::Granted(n));
        p.commit(0, 256 << 10);
        p.commit(1, 600 << 10);
        assert_eq!(p.claim(2, a.from, 424 << 10), Claim::Granted(424 << 10));
        p.commit(2, 1 << 20);
        assert!(p.is_complete());
        assert_eq!(p.downloaded(), 1 << 20);
    }

    /// The player jumps: a connection that fetches a part a second time goes there at once, before
    /// any that holds a part of its own.
    #[test]
    fn a_racing_connection_leaves_for_the_player_first() {
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        p.play_from(Some(800 << 10), true);
        assert!(!p.race_on(1, &r));
        assert_eq!(p.race_won(1, &r), None, "nor does it take anything");
        assert!(!p.leaves(0), "its holder goes on");
        assert_eq!(p.assign(1, None).unwrap().from, 800 << 10);
    }

    /// Two slow parts, and a player waits for the one that would be done sooner.
    #[test]
    fn the_part_a_player_waits_for_is_raced_first() {
        let mut p = Planner::new(4 << 20, 4096);
        p.assign(0, None);
        p.assign(2, None);
        for s in &mut p.segs {
            s.given_at = ago(5);
        }
        assert_eq!(p.claim(0, 0, 1 << 20), Claim::Granted(1 << 20));
        assert_eq!(p.claim(2, 2 << 20, 4096), Claim::Granted(4096));
        p.set_speed(0, 100_000);
        p.set_speed(2, 100_000);
        let mut idle = p.clone();
        let first = idle.race(1, pace(5_000_000), |_| true).unwrap();
        assert_eq!(first.start, 2 << 20);
        p.play_from(Some(1 << 20), false);
        let first = p.race(1, pace(5_000_000), |_| true).unwrap();
        assert_eq!(first.start, 0);
    }

    /// The holder wins, or never received a byte: nothing is left to take, or all of it is.
    #[test]
    fn the_holder_can_win_and_a_silent_one_loses_it_all() {
        let mut p = held(100_000);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        p.claim(0, 256 << 10, 768 << 10);
        p.commit(0, 1 << 20);
        assert!(!p.race_on(1, &r));
        assert_eq!(p.race_won(1, &r), None);

        let mut p = Planner::new(1 << 20, 4096);
        p.assign(0, None);
        p.segs[0].given_at = ago(5);
        let r = p.race(1, pace(5_000_000), |_| true).unwrap();
        assert_eq!(p.race_won(1, &r), Some(0));
        assert_eq!(p.claim(0, 0, 10), Claim::Lost);
        assert_eq!(p.segments().len(), 1);
        assert!(Planner::resume(1 << 20, 4096, &p.save()).is_ok());
    }
}
