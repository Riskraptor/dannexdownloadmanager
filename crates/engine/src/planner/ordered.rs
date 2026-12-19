//! A file played while it downloads ([`Planner::play_from`]): its connections bring it in order
//! from the place being played, each a short part, instead of one far part each. The line's whole
//! speed then goes to what the player reads next, whatever one connection alone would bring. What
//! lies before that place comes last. The segments stay contiguous, as everywhere here.

use super::*;
use std::collections::HashSet;

/// The shortest part a connection is given: its first bytes must not wait long for the rest
/// of it (a player that starts reads the first one or two).
const LEAST: u64 = 256 << 10;
/// The longest.
const MOST: u64 = 32 << 20;
/// The shortest beside connections much quicker than its own (another network's, another
/// server's): [`LEAST`] would keep the player waiting for this one.
const LEAST_SLOW: u64 = 64 << 10;
/// A place this little ahead of what a connection receives now is left to that connection.
const SOON: u64 = 256 << 10;
/// With more segments than this, finished neighbours are joined (a film is thousands of parts).
const MANY: usize = 64;

/// What [`Planner`] knows of the player.
#[derive(Clone, Debug, Default)]
pub(super) struct Play {
    /// The place it reads from; None: nobody plays the file.
    at: Option<u64>,
    /// How long a part is for a connection whose own pace isn't known (`set_play_part`); 0 until
    /// known.
    part: u64,
    /// No part is longer, whatever its connection's pace (`set_play_most`); 0: [`MOST`] alone.
    most: u64,
    /// Connections that leave their segment at their next claim, for one nearer the place.
    leaving: HashSet<WorkerId>,
}

/// A part nobody brings: inside segment `seg`, `[from, to)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Open {
    seg: usize,
    from: u64,
    to: u64,
}

impl Planner {
    /// The file is played from byte `at` on: what follows it comes first, in order. With `move_now`
    /// (the server is known to answer ranges) those fetching a part a second time (`race`), then the
    /// connections farthest from it, leave what they receive for it; else only what they ask for
    /// next follows it. None: no longer played, the download goes on as usual.
    pub fn play_from(&mut self, at: Option<u64>, move_now: bool) {
        self.play.leaving.clear();
        let Some(at) = at.filter(|_| self.size > 0) else {
            self.play.at = None;
            return;
        };
        let at = at.min(self.size - 1);
        let at = at - at % ALIGN;
        self.play.at = Some(at);
        if !move_now || self.single() {
            return;
        }
        // The farthest connections first, one for each open part that is nearer than it.
        let mut held: Vec<(u64, WorkerId)> = self
            .segs
            .iter()
            .filter_map(|s| s.worker.map(|w| (s, w)))
            .map(|(s, w)| {
                let there = s.start <= at && at < s.end && !self.late(s, at);
                (if there { 0 } else { self.order(at, s.reserved) }, w)
            })
            .collect();
        held.sort_unstable_by(|a, b| b.cmp(a));
        let part = self.part_of(self.play.part, LEAST);
        let open = self.open_parts(at, self.racing.len() + held.len(), part);
        let mut open = open.iter();
        let mut racing: Vec<WorkerId> = self.racing.keys().copied().collect();
        racing.sort_unstable();
        for (w, _) in racing.iter().zip(open.by_ref()) {
            self.racing.remove(w);
        }
        for (o, (far, w)) in open.zip(held) {
            if self.order(at, o.from) >= far {
                break;
            }
            self.play.leaving.insert(w);
        }
    }

    /// Whether somebody plays the file.
    pub fn playing(&self) -> bool {
        self.play.at.is_some()
    }

    /// How long a part is while the file plays: what one connection receives in about two
    /// seconds (0: not known yet), so a request costs little beside it. A connection whose own
    /// pace is known (`set_speed`) gets two seconds of that.
    pub fn set_play_part(&mut self, bytes: u64) {
        self.play.part = bytes;
    }

    /// No part is longer than this while the file plays (0: no bound): under a speed limit a
    /// connection brings its share of the limit, however fast it was without one.
    pub fn set_play_most(&mut self, bytes: u64) {
        self.play.most = bytes;
    }

    fn part_of(&self, bytes: u64, least: u64) -> u64 {
        let most = match self.play.most {
            0 => MOST,
            most => most.min(MOST),
        };
        bytes.clamp(least, most.max(least))
    }

    /// The file can be read from `at` up to here: `at` itself when its byte isn't written yet.
    pub fn written_from(&self, at: u64) -> u64 {
        let mut to = at;
        let first = self.segs.partition_point(|s| s.end <= at);
        for s in &self.segs[first..] {
            if s.cursor <= to {
                break;
            }
            to = s.cursor;
            if s.cursor < s.end {
                break;
            }
        }
        to
    }

    /// The next part in the player's order for free worker `w`; None: nobody plays the file, or
    /// every part left is on its way.
    pub(super) fn assign_in_order(&mut self, w: WorkerId) -> Option<Assignment> {
        self.play.leaving.remove(&w);
        let at = self.play.at.filter(|_| !self.single())?;
        if self.segs.len() > MANY {
            self.join_finished();
        }
        let o = self.open_parts(at, 1, self.part_for(w)).pop()?;
        let mut i = o.seg;
        if self.segs[i].worker.is_some() || o.from > self.segs[i].cursor {
            self.cut(i, o.from);
            i += 1;
        }
        if o.to < self.segs[i].end {
            self.cut(i, o.to);
        }
        Some(self.give(i, w, None))
    }

    /// Whether worker `w` leaves its segment now for a part nearer the player (`play_from`): once
    /// everything it claimed is written.
    pub(super) fn leaves(&mut self, w: WorkerId) -> bool {
        self.play.leaving.contains(&w)
            && self
                .segs
                .iter()
                .any(|s| s.worker == Some(w) && s.reserved == s.cursor)
            && self.play.leaving.remove(&w)
    }

    /// The server ignores ranges: one connection brings the whole file (`make_single`).
    fn single(&self) -> bool {
        self.min_split == u64::MAX
    }

    /// What worker `w` brings in about two seconds: the part it is given. Over several networks
    /// one connection may be a hundred times as fast as another, and the player waits for each
    /// part in turn.
    fn part_for(&self, w: WorkerId) -> u64 {
        let Some(v) = self.speeds.get(&w).copied() else {
            return self.part_of(self.play.part, LEAST);
        };
        let slow = self.speeds.values().any(|o| *o / 4 >= v);
        let least = if slow { LEAST_SLOW } else { LEAST };
        self.part_of(v.saturating_mul(2), least)
    }

    /// How far `pos` is from what a player reads next, in its order; 0 when nobody plays the file.
    pub(super) fn after_play(&self, pos: u64) -> u64 {
        self.play.at.map_or(0, |at| self.order(at, pos))
    }

    /// How far after the player's place `pos` is, the part before that place coming last.
    fn order(&self, at: u64, pos: u64) -> u64 {
        if pos >= at {
            pos - at
        } else {
            self.size - at + pos
        }
    }

    /// Whether `at`, in segment `s`, is so far ahead of what its connection receives that a new
    /// request brings it sooner: more than that connection brings in a second, when its pace is
    /// known.
    fn late(&self, s: &Segment, at: u64) -> bool {
        let soon = self.floor.max(SOON);
        let pace = s.worker.and_then(|h| self.speeds.get(&h).copied());
        at > s.reserved + pace.map_or(soon, |v| soon.min(v.max(LEAST_SLOW)))
    }

    /// The first `most` parts nobody brings, each about `part` long, in order from `at`, then from
    /// the file's start.
    fn open_parts(&self, at: u64, most: usize, part: u64) -> Vec<Open> {
        let count = self.segs.len();
        let here = self.segs.partition_point(|s| s.end <= at);
        let mut out = Vec::new();
        if here >= count {
            return out;
        }
        // The segment `at` is in comes first, from `at`, and last, for what it has before it.
        for k in 0..=count {
            let seg = (here + k) % count;
            let s = &self.segs[seg];
            let (lo, hi) = match k {
                0 => (at, s.end),
                k if k == count => (s.start, at),
                _ => (s.start, s.end),
            };
            let mut from = match s.worker {
                None => s.cursor.max(lo),
                Some(_) if k == 0 && self.late(s, at) => at,
                // Its connection brings what it is at, as much as it has in two seconds at its own
                // pace; the rest of it is anyone's, if it is worth a request.
                Some(h) => {
                    let own = self
                        .speeds
                        .get(&h)
                        .map_or(part, |v| v.saturating_mul(2).clamp(LEAST_SLOW, MOST));
                    let after = s.reserved.saturating_add(own);
                    let after = (after - after % ALIGN).max(lo);
                    if hi.saturating_sub(after) < own / 2 {
                        continue;
                    }
                    after
                }
            };
            while from < hi {
                if out.len() >= most {
                    return out;
                }
                let to = if hi - from <= part + part / 2 {
                    hi
                } else {
                    (from + part) - (from + part) % ALIGN
                };
                out.push(Open { seg, from, to });
                from = to;
            }
        }
        out
    }

    /// Segment `i` ends at `at`; a new one, nobody's, begins there.
    fn cut(&mut self, i: usize, at: u64) {
        let end = std::mem::replace(&mut self.segs[i].end, at);
        self.segs.insert(i + 1, fresh(at, end, None));
    }

    /// Finished neighbours become one segment.
    fn join_finished(&mut self) {
        let done = |s: &Segment| s.worker.is_none() && s.cursor == s.end;
        self.segs.dedup_by(|next, s| {
            let join = done(next) && done(s);
            if join {
                s.end = next.end;
                s.cursor = next.end;
                s.reserved = next.end;
            }
            join
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn tiled(p: &Planner) {
        let mut at = 0;
        for s in p.segments() {
            assert_eq!(s.start, at, "{:?}", p.segments());
            assert!(s.start < s.end && s.cursor >= s.start && s.cursor <= s.reserved);
            assert!(s.reserved <= s.end);
            at = s.end;
        }
        assert_eq!(at, p.size());
    }

    /// Worker `w` receives and writes `n` bytes of its segment.
    fn bring(p: &mut Planner, w: WorkerId, n: u64) {
        let at = p
            .segments()
            .iter()
            .find(|s| s.worker == Some(w))
            .unwrap()
            .reserved;
        let Claim::Granted(n) = p.claim(w, at, n) else {
            panic!("{w} lost its segment");
        };
        p.commit(w, at + n);
    }

    #[test]
    fn connections_bring_the_next_parts_in_order() {
        let mut p = Planner::new(100 * MIB, MIB);
        p.set_play_part(2 * MIB);
        p.play_from(Some(0), false);
        let got: Vec<_> = (0..4).map(|w| p.assign(w, None).unwrap()).collect();
        assert_eq!(
            got.iter().map(|a| (a.from, a.to)).collect::<Vec<_>>(),
            [
                (0, 2 * MIB),
                (2 * MIB, 4 * MIB),
                (4 * MIB, 6 * MIB),
                (6 * MIB, 8 * MIB)
            ]
        );
        tiled(&p);
        // One that is done takes the next one, not half of the largest.
        bring(&mut p, 1, 2 * MIB);
        assert_eq!(p.assign(1, Some(4 * MIB)).unwrap().from, 8 * MIB);
        tiled(&p);
    }

    #[test]
    fn a_seek_moves_the_farthest_connections_first() {
        // Four connections, each in its quarter of 400 MiB, as a download without a player.
        let mut p = Planner::new(400 * MIB, MIB);
        for w in 0..4 {
            p.assign(w, None).unwrap();
        }
        for w in 0..4 {
            bring(&mut p, w, MIB);
        }
        p.set_play_part(2 * MIB);
        // The player reads the file's end (an index there): the farthest connection goes there.
        p.play_from(Some(399 * MIB), true);
        // The first one is at the start, which comes right after the end in that order: it stays.
        assert!(!p.leaves(0));
        for (w, from) in [(3, 399), (1, 3), (2, 5)] {
            assert!(p.leaves(w), "{w}");
            p.release(w);
            assert_eq!(p.assign(w, None).unwrap().from, from * MIB, "{w}");
            assert!(!p.leaves(w));
            tiled(&p);
        }
    }

    #[test]
    fn a_place_nobody_brings_is_given_at_once_and_everything_comes_in_the_end() {
        let mut p = Planner::new(64 * MIB, MIB);
        p.assign(0, None).unwrap();
        bring(&mut p, 0, 3 * MIB);
        p.set_play_part(MIB);
        assert_eq!(p.claim(0, 3 * MIB, 100), Claim::Granted(100));
        p.play_from(Some(40 * MIB + 5), true);
        // What it received is written first.
        assert_eq!(p.claim(0, 3 * MIB + 100, 100), Claim::Granted(100));
        p.commit(0, 3 * MIB + 200);
        assert_eq!(p.claim(0, 3 * MIB + 200, 100), Claim::Lost);
        let a = p.assign(0, None).unwrap();
        assert_eq!((a.from, a.to), (40 * MIB, 41 * MIB));
        tiled(&p);
        let mut order = vec![a.from];
        let mut a = a;
        loop {
            bring(&mut p, 0, a.to - a.from);
            let Some(next) = p.assign(0, Some(a.to)) else {
                break;
            };
            a = next;
            order.push(a.from);
            tiled(&p);
        }
        assert!(p.is_complete(), "{:?}", p.segments());
        // To the end first, then what was before the place, from where it had come to.
        let turn = order.iter().position(|f| *f < 40 * MIB).unwrap();
        assert_eq!(order[turn], 3 * MIB + 200);
        assert!(order[..turn].windows(2).all(|w| w[0] < w[1]));
        assert!(order[turn..].windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_place_a_connection_is_about_to_reach_is_left_to_it() {
        let mut p = Planner::new(64 * MIB, MIB);
        p.assign(0, None).unwrap();
        bring(&mut p, 0, MIB);
        p.set_play_part(MIB);
        p.play_from(Some(MIB + 4096), true);
        assert!(!p.leaves(0));
        assert!(matches!(p.claim(0, MIB, 4096), Claim::Granted(4096)));
        // Another connection helps from a part after what it is at now.
        assert_eq!(p.assign(1, None).unwrap().from, 2 * MIB + 4096);
        tiled(&p);
    }

    /// A film played over a quick and a slow network: the slow one's connection gets parts it
    /// brings in a moment, never one the player would wait minutes for.
    #[test]
    fn a_slow_network_never_keeps_the_player_waiting() {
        let pace = |speed| {
            Some(Pace {
                speed,
                setup: std::time::Duration::from_millis(100),
            })
        };
        // Bytes a tenth of a second: two connections at 8 MB/s, one at 80 KB/s.
        let tenth = [800_000u64, 800_000, 8_000];
        let mut p = Planner::new(400 * MIB, MIB);
        p.set_play_part(16 * MIB);
        p.play_from(Some(0), false);
        let mut to = [0; 3];
        for w in [2, 0, 1] {
            let a = p.assign_paced(w as WorkerId, None, pace(tenth[w] * 10));
            to[w] = a.unwrap().to;
        }
        // The player reads 2 MB/s from the second second on.
        for tick in 1..=200u64 {
            for w in 0..3 {
                let mut left = tenth[w];
                while left > 0 {
                    let id = w as WorkerId;
                    let Some(s) = p.segments().iter().find(|s| s.worker == Some(id)).copied()
                    else {
                        let a = p.assign_paced(id, Some(to[w]), pace(tenth[w] * 10));
                        to[w] = a.unwrap().to;
                        continue;
                    };
                    let n = left.min(s.end - s.reserved);
                    bring(&mut p, id, n);
                    left -= n;
                }
            }
            tiled(&p);
            let reads = tick.saturating_sub(20) * 200_000;
            assert!(
                p.written_from(0) >= reads,
                "after {tick} tenths of a second the player has {} of {reads}",
                p.written_from(0)
            );
        }
    }

    /// A speed limit set while it plays: the paces measured without it no longer say how long a
    /// part may be, and no connection is left with the whole rest of the file.
    #[test]
    fn under_a_speed_limit_parts_are_short() {
        let mut p = Planner::new(200 * MIB, MIB);
        for w in 0..4 {
            p.assign(w, None).unwrap();
            bring(&mut p, w, MIB);
            p.set_speed(w, 20 * MIB);
        }
        p.set_play_part(40 * MIB);
        p.set_play_most(512 << 10);
        p.play_from(Some(105 * MIB), true);
        let mut at = 105 * MIB;
        for w in [4, 0, 1, 2] {
            p.leaves(w);
            let a = p.assign(w, None).unwrap();
            assert_eq!((a.from, a.to), (at, at + (512 << 10)), "connection {w}");
            at = a.to;
        }
        tiled(&p);
        // Without the limit, two seconds of each one's pace again.
        p.set_play_most(0);
        let a = p.assign(3, None).unwrap();
        assert_eq!(a.from, at);
        // (A rest too short for a part of its own goes with it.)
        assert!((MOST..=MOST + MOST / 2).contains(&(a.to - at)), "{a:?}");
    }

    /// The place played is in a slow connection's part: others bring what it won't have in a
    /// moment.
    #[test]
    fn the_rest_of_a_slow_connections_part_is_anyones() {
        let mut p = Planner::new(20 * MIB, MIB);
        p.assign(0, None).unwrap();
        bring(&mut p, 0, MIB);
        p.set_speed(0, 100_000);
        p.set_play_part(16 * MIB);
        p.play_from(Some(MIB), true);
        assert!(!p.leaves(0), "it brings the next bytes");
        let a = p.assign(1, None).unwrap();
        assert!(a.from > MIB && a.from <= MIB + 200_000, "{a:?}");
        tiled(&p);
        // A place it would reach in two seconds is another connection's at once.
        let mut p = Planner::new(20 * MIB, MIB);
        p.assign(0, None).unwrap();
        bring(&mut p, 0, MIB);
        p.set_speed(0, 100_000);
        p.play_from(Some(MIB + (200 << 10)), false);
        assert_eq!(p.assign(1, None).unwrap().from, MIB + (200 << 10));
        tiled(&p);
    }

    #[test]
    fn without_ranges_nothing_changes() {
        let mut p = Planner::new(64 * MIB, MIB);
        p.assign(0, None).unwrap();
        bring(&mut p, 0, MIB);
        assert!(p.make_single(0));
        p.play_from(Some(60 * MIB), true);
        assert!(!p.leaves(0));
        assert!(p.assign(1, None).is_none());
        // And a server not known to answer them yet keeps its connection.
        let mut p = Planner::new(64 * MIB, MIB);
        p.assign(0, None).unwrap();
        p.play_from(Some(60 * MIB), false);
        assert!(!p.leaves(0));
    }

    #[test]
    fn what_can_be_read_from_a_place() {
        let mut p = Planner::new(10 * MIB, MIB);
        p.assign(0, None).unwrap();
        p.assign(1, None).unwrap();
        assert_eq!(p.written_from(0), 0);
        bring(&mut p, 0, 2 * MIB);
        assert_eq!(p.written_from(0), 2 * MIB);
        assert_eq!(p.written_from(MIB), 2 * MIB);
        assert_eq!(p.written_from(2 * MIB), 2 * MIB);
        bring(&mut p, 1, MIB);
        bring(&mut p, 0, 3 * MIB);
        assert_eq!(p.written_from(0), 6 * MIB);
        assert_eq!(p.written_from(9 * MIB), 9 * MIB);
    }

    #[test]
    fn finished_parts_are_joined() {
        let mut p = Planner::new(200 * MIB, 4096);
        p.play_from(Some(0), false);
        let mut after = None;
        for _ in 0..400 {
            let a = p.assign(0, after).unwrap();
            bring(&mut p, 0, a.to - a.from);
            after = Some(a.to);
        }
        assert!(p.segments().len() < MANY + 8, "{}", p.segments().len());
        tiled(&p);
        assert_eq!(p.downloaded(), 400 * LEAST);
    }

    #[test]
    fn once_the_player_goes_the_download_goes_on_as_usual() {
        let mut p = Planner::new(100 * MIB, MIB);
        p.play_from(Some(0), false);
        p.assign(0, None).unwrap();
        p.play_from(None, true);
        assert!(!p.playing());
        // The rest of the file is one open part: all of it.
        let a = p.assign(1, None).unwrap();
        assert_eq!((a.from, a.to), (LEAST, 100 * MIB));
        tiled(&p);
    }
}
