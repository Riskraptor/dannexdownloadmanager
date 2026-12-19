//! Dynamic segmentation planner — pure logic, no I/O.
//!
//! Implements IDM's documented rule (notes/ENGINE.md §1). When a connection is free it:
//! 1. takes an unassigned, unfinished segment (e.g. after a resume or a failed worker);
//! 2. else takes over the segment right after the one it just finished, if that segment's
//!    connection has not started receiving yet and has waited at least `preempt_after` (ours:
//!    a request still on its way would be sent twice) — that connection is preempted;
//! 3. else splits the largest remaining segment in half and takes the upper half,
//!    unless each half would be smaller than `min_split`, or than the split's floor (ours: the
//!    bytes a connection gets while a new request waits for its answer; a smaller half would
//!    arrive sooner on the connection that has it, [`Planner::set_split_floor`]).
//!
//! Connections that start together don't go through 3. one after the other: what is left is cut
//! into as many equal parts first ([`Planner::share`]).
//!
//! Workers must [`claim`](Planner::claim) bytes before writing them and
//! [`commit`](Planner::commit) after. Splits are measured from the claimed position, so a
//! split can never cut into bytes that are being written.
//!
//! Once its connections' speeds are known (ours: several servers or networks, or one server whose
//! connections go at different speeds), a free connection that says what it expects of its next
//! request ([`Planner::assign_paced`]) splits by time instead of size: it takes from the segment that
//! would finish last at its connection's pace (`set_speed`), only if a new request would bring
//! its bytes sooner (more is left than that connection receives while the new request waits for
//! its first byte), and as much of it as makes both end together. With one server a split must
//! also win enough to be worth a request to it ([`Planner::set_least_gain`]).
//!
//! A connection to a server that holds only parts of the file (another DDM still downloading
//! it) takes work only inside them ([`Planner::assign_within`], `within.rs`). While somebody
//! plays the file, its parts come in the player's order ([`Planner::play_from`], `ordered.rs`).

use serde::{Deserialize, Serialize};

mod ordered;
mod race;
mod within;

pub use race::Race;

pub type WorkerId = u32;

/// One part of what is left, to be cut into shares (`Planner::share`).
struct Part {
    /// Its place among the segments.
    at: usize,
    /// What its connection has a start of.
    head: u64,
    /// The rest, and how many shares it makes.
    rest: u64,
    shares: u64,
}

impl Part {
    fn share(&self) -> u64 {
        self.rest / self.shares
    }
}

/// Split points are rounded down to this boundary when possible.
const ALIGN: u64 = 4096;

/// One contiguous part of the file. Positions are byte offsets; ranges are half-open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Where the segment began (a start marker on the progress bar).
    pub start: u64,
    /// `[start, cursor)` is written to disk.
    pub cursor: u64,
    /// `[cursor, reserved)` is claimed by the worker and being written.
    pub reserved: u64,
    /// Exclusive end; moves down when the segment is split.
    pub end: u64,
    pub worker: Option<WorkerId>,
    /// The worker has received data for this assignment (it can no longer be preempted).
    pub receiving: bool,
    /// When the current worker got it.
    pub given_at: Option<std::time::Instant>,
    /// When that worker last claimed bytes of it: how long it has been silent (`race`).
    pub heard_at: Option<std::time::Instant>,
}

impl Segment {
    fn unclaimed(&self) -> u64 {
        self.end - self.reserved
    }
}

/// The persisted form of a segment (resume state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSegment {
    pub start: u64,
    pub cursor: u64,
    pub end: u64,
}

/// Bytes `[from, to)` for a worker to fetch. `to` may later shrink (see [`Planner::claim`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub from: u64,
    pub to: u64,
    /// Bytes of this segment directly before `from` that are already on disk (resumed or
    /// taken-over segments; 0 for a fresh split). The worker re-fetches a few of them to check
    /// the file did not change (IDM's resume overlap check).
    pub written: u64,
    /// A worker whose not-yet-receiving segment was taken over; its next claim is `Lost`.
    pub preempted: Option<WorkerId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    /// Write this many bytes (possibly fewer than asked: the segment was split).
    Granted(u64),
    /// The worker no longer owns a segment at that position; it should ask for a new one.
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidState;

/// What a free connection expects of its next request ([`Planner::assign_paced`]): the bytes
/// per second it receives, and how long its answer takes to bring the first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub speed: u64,
    pub setup: std::time::Duration,
}

#[derive(Clone, Debug)]
pub struct Planner {
    size: u64,
    min_split: u64,
    /// How long a connection may wait for its first byte before a free one takes its segment.
    preempt_after: std::time::Duration,
    /// No split leaves a half smaller than this either (`set_split_floor`); 0 until known.
    floor: u64,
    /// A split by time ends its segment at least this much sooner (`set_least_gain`).
    least_gain: std::time::Duration,
    /// Sorted by `start`, contiguous, covering `[0, size)`.
    segs: Vec<Segment>,
    /// Each connection's pace on its segment, bytes/s (`set_speed`, `assign_paced`).
    speeds: std::collections::HashMap<WorkerId, u64>,
    /// What is played of it (`ordered`).
    play: ordered::Play,
    /// Connections racing another for its part, and that part's start (`race`).
    racing: std::collections::HashMap<WorkerId, u64>,
}

impl Planner {
    /// A fresh download of `size` bytes. `min_split` (≥ 1) is the smallest half a split may leave.
    pub fn new(size: u64, min_split: u64) -> Self {
        let segs = if size == 0 {
            Vec::new()
        } else {
            vec![fresh(0, size, None)]
        };
        Planner {
            size,
            min_split: min_split.max(1),
            preempt_after: std::time::Duration::ZERO,
            floor: 0,
            least_gain: std::time::Duration::ZERO,
            segs,
            speeds: Default::default(),
            play: Default::default(),
            racing: Default::default(),
        }
    }

    /// Worker `w` receives `bytes_per_sec` on its segment now (0: unknown).
    pub fn set_speed(&mut self, w: WorkerId, bytes_per_sec: u64) {
        if bytes_per_sec == 0 {
            self.speeds.remove(&w);
        } else {
            self.speeds.insert(w, bytes_per_sec);
        }
    }

    /// No split may leave a half smaller than `bytes` from now on (besides `min_split`): what a
    /// connection receives while a new request waits for its first byte. A smaller half reaches
    /// the disk sooner on the connection already receiving it than on a new request, which
    /// would only cost the server a request (and, over HTTP/1.1, the shortened connection,
    /// whose answer can't stop early). A free connection then has nothing worth taking.
    pub fn set_split_floor(&mut self, bytes: u64) {
        self.floor = bytes;
    }

    /// A split by time (`assign_paced`) that would end its segment less than `d` sooner isn't
    /// made. With one server: half the time a request waits for its first byte, which asks for
    /// connections of equal speed what `set_split_floor` asks of halves.
    pub fn set_least_gain(&mut self, d: std::time::Duration) {
        self.least_gain = d;
    }

    /// A pending connection is only taken over after waiting this long (about two of the
    /// server's first-byte times): sooner, its request is usually already on its way.
    pub fn set_preempt_after(&mut self, d: std::time::Duration) {
        self.preempt_after = d;
    }

    /// Restore saved progress. Fails if the saved segments don't tile `[0, size)` exactly.
    pub fn resume(size: u64, min_split: u64, saved: &[SavedSegment]) -> Result<Self, InvalidState> {
        let mut expect = 0;
        for s in saved {
            if s.start != expect || s.cursor < s.start || s.cursor > s.end || s.end <= s.start {
                return Err(InvalidState);
            }
            expect = s.end;
        }
        if expect != size {
            return Err(InvalidState);
        }
        let segs = saved
            .iter()
            .map(|s| Segment {
                start: s.start,
                cursor: s.cursor,
                reserved: s.cursor,
                end: s.end,
                worker: None,
                receiving: false,
                given_at: None,
                heard_at: None,
            })
            .collect();
        Ok(Planner {
            size,
            min_split: min_split.max(1),
            preempt_after: std::time::Duration::ZERO,
            floor: 0,
            least_gain: std::time::Duration::ZERO,
            segs,
            speeds: Default::default(),
            play: Default::default(),
            racing: Default::default(),
        })
    }

    pub fn save(&self) -> Vec<SavedSegment> {
        self.segs
            .iter()
            .map(|s| SavedSegment {
                start: s.start,
                cursor: s.cursor,
                end: s.end,
            })
            .collect()
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segs
    }

    /// Bytes written to disk.
    pub fn downloaded(&self) -> u64 {
        self.segs.iter().map(|s| s.cursor - s.start).sum()
    }

    pub fn is_complete(&self) -> bool {
        self.segs.iter().all(|s| s.cursor == s.end)
    }

    pub fn active_workers(&self) -> usize {
        self.segs.iter().filter(|s| s.worker.is_some()).count()
    }

    /// Workers that have received data for their current segment (not just connecting).
    pub fn receiving_workers(&self) -> usize {
        self.segs
            .iter()
            .filter(|s| s.worker.is_some() && s.receiving)
            .count()
    }

    /// The parts with bytes still to fetch.
    pub fn parts_left(&self) -> usize {
        self.segs.iter().filter(|s| s.unclaimed() > 0).count()
    }

    /// Cuts what is left into `n` parts about as large as each other, none smaller than `least`,
    /// for `n` connections that start together (a download's start, a resume): free ones are
    /// given them one by one (`assign`). Cut in halves as each connection came, every one but
    /// the last asked the server for up to half the file, only to be cut short and its
    /// connection thrown away, and six connections got parts twice as large as each other.
    /// `head`: what a connection already receiving gets while the others' requests wait, its
    /// own besides.
    pub fn share(&mut self, n: usize, head: u64, least: u64) {
        let least = least.max(self.min_split);
        let mut parts: Vec<Part> = self
            .segs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.unclaimed() > 0)
            .map(|(at, s)| {
                let head = if s.receiving {
                    head.min(s.unclaimed())
                } else {
                    0
                };
                Part {
                    at,
                    head,
                    rest: s.unclaimed() - head,
                    shares: 1,
                }
            })
            .collect();
        for _ in parts.len()..n {
            let Some(largest) = parts.iter_mut().max_by_key(|p| p.share()) else {
                return;
            };
            if largest.rest / (largest.shares + 1) < least {
                break;
            }
            largest.shares += 1;
        }
        // From the last one on: the places before it stay as they are.
        for p in parts.iter().rev().filter(|p| p.shares > 1) {
            let s = &mut self.segs[p.at];
            let (from, end) = (s.reserved + p.head, s.end);
            let mut cuts = (1..p.shares).map(|i| {
                let cut = from + (p.rest as u128 * i as u128 / p.shares as u128) as u64;
                if least >= ALIGN {
                    cut - cut % ALIGN
                } else {
                    cut
                }
            });
            let first = cuts.next().expect("two shares or more");
            s.end = first;
            let starts: Vec<u64> = std::iter::once(first).chain(cuts).collect();
            let ends = starts[1..].iter().copied().chain([end]);
            let new: Vec<Segment> = starts
                .iter()
                .zip(ends)
                .map(|(start, end)| fresh(*start, end, None))
                .collect();
            self.segs.splice(p.at + 1..p.at + 1, new);
        }
    }

    /// Next work for free worker `w`. `after` is the end of the segment it just finished, if any.
    /// `None` means there is nothing worth splitting: the worker should stop.
    pub fn assign(&mut self, w: WorkerId, after: Option<u64>) -> Option<Assignment> {
        self.assign_paced(w, after, None)
    }

    /// [`assign`](Self::assign) for a worker whose next request is expected to go at `pace`
    /// (its server's): a split then takes from the segment that would finish last at its
    /// holder's pace, only when more is left of it than the holder receives while the new
    /// request waits for its first byte, and as much of it as makes the two end together. The
    /// pace stands for `w`'s own until `set_speed` measures it. Without a pace, `assign`'s
    /// halves of the largest.
    pub fn assign_paced(
        &mut self,
        w: WorkerId,
        after: Option<u64>,
        pace: Option<Pace>,
    ) -> Option<Assignment> {
        self.release(w);
        if let Some(p) = pace {
            self.set_speed(w, p.speed);
        }

        // Played meanwhile: the player's next part.
        if let Some(a) = self.assign_in_order(w) {
            return Some(a);
        }

        // 1. An unassigned, unfinished segment — prefer the one continuing where `w` stopped.
        if let Some(i) = self.next_open(after) {
            return Some(self.give(i, w, None));
        }

        // 2. IDM's reassign rule: the next segment's connection hasn't started receiving.
        if let Some(a) = after
            && let Some(i) = self.segs.iter().position(|s| {
                s.start == a
                    && s.worker.is_some()
                    && !s.receiving
                    && s.unclaimed() > 0
                    && s.given_at.is_none_or(|t| t.elapsed() >= self.preempt_after)
            })
        {
            let pre = self.segs[i].worker;
            return Some(self.give(i, w, pre));
        }

        // 3. Split the largest remaining segment in half (paced: by time, `split_paced`).
        if let Some(p) = pace.filter(|p| p.speed > 0) {
            return self.split_paced(w, p);
        }
        let (i, seg) = self
            .segs
            .iter()
            .enumerate()
            .max_by_key(|(i, s)| (s.unclaimed(), std::cmp::Reverse(*i)))?;
        let half = seg.unclaimed() / 2;
        if half < self.min_split.max(self.floor) {
            return None;
        }
        let mut mid = seg.reserved + half;
        let aligned = mid - mid % ALIGN;
        if aligned >= seg.reserved + self.min_split {
            mid = aligned;
        }
        let end = seg.end;
        self.segs[i].end = mid;
        self.segs.insert(i + 1, fresh(mid, end, Some(w)));
        Some(Assignment {
            from: mid,
            to: end,
            written: 0,
            preempted: None,
        })
    }

    /// The unassigned segment a free connection takes: the one that starts where it stopped
    /// (`after`), else from the longest row of them. Its first, or the middle one when another
    /// connection is on its way to the first: that one's answer may run on into it
    /// (`absorb_next`), and a server that takes only a few connections then loses none of them.
    fn next_open(&self, after: Option<u64>) -> Option<usize> {
        let open = |s: &Segment| s.worker.is_none() && s.unclaimed() > 0;
        if let Some(i) = self
            .segs
            .iter()
            .position(|s| open(s) && Some(s.start) == after)
        {
            return Some(i);
        }
        let mut longest: Option<(usize, usize)> = None;
        let mut i = 0;
        while i < self.segs.len() {
            let row = self.segs[i..].iter().take_while(|s| open(s)).count();
            if row > longest.map_or(0, |(_, n)| n) {
                longest = Some((i, row));
            }
            i += row + 1;
        }
        let (first, row) = longest?;
        let reached = first > 0 && self.segs[first - 1].worker.is_some();
        Some(first + if reached { row / 2 } else { 0 })
    }

    /// Step 3 of `assign_paced`: the segment that would finish last (its unclaimed bytes at its
    /// holder's pace, an unmeasured holder taken as fast as `w`) is split if more is left than
    /// the holder receives while `w`'s request waits (`pace.setup`); `w` takes the end part that
    /// it would bring in the time the holder brings the rest. With holder speed h, `w`'s speed
    /// n, setup t and r left: the holder keeps x where x/h = t + (r - x)/n, and `w` takes
    /// r - x = n(r - th)/(h + n).
    fn split_paced(&mut self, w: WorkerId, pace: Pace) -> Option<Assignment> {
        let n = pace.speed as f64;
        let t = pace.setup.as_secs_f64();
        let held = |s: &Segment| {
            s.worker
                .and_then(|h| self.speeds.get(&h).copied())
                .filter(|v| *v > 0)
                .map_or(n, |v| v as f64)
        };
        let (i, seg) = self
            .segs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.unclaimed() > 0)
            .max_by(|(i, a), (j, b)| {
                let fa = a.unclaimed() as f64 / held(a);
                let fb = b.unclaimed() as f64 / held(b);
                fa.total_cmp(&fb)
                    .then(a.unclaimed().cmp(&b.unclaimed()))
                    .then(j.cmp(i))
            })?;
        let r = seg.unclaimed() as f64;
        let h = held(seg);
        let during_setup = t * h;
        if r <= during_setup {
            return None;
        }
        let left = seg.unclaimed();
        // The holder keeps `min_split` at least: a very slow one's share would be less, and the
        // newcomer brings all the rest.
        let most = left.saturating_sub(self.min_split);
        let take = ((n * (r - during_setup) / (h + n)).floor() as u64).min(most);
        let keep = left - take;
        if take < self.min_split || (take as f64 / h) < self.least_gain.as_secs_f64() {
            return None;
        }
        let mut mid = seg.reserved + keep;
        let aligned = mid - mid % ALIGN;
        if aligned >= seg.reserved + self.min_split && seg.end - aligned >= self.min_split {
            mid = aligned;
        }
        let end = seg.end;
        self.segs[i].end = mid;
        self.segs.insert(i + 1, fresh(mid, end, Some(w)));
        Some(Assignment {
            from: mid,
            to: end,
            written: 0,
            preempted: None,
        })
    }

    /// How many bytes worker `w` may still fetch from `at` before its segment ends (the end
    /// moves down when the segment is split). `None`: `w` no longer owns a segment.
    pub fn room(&self, w: WorkerId, at: u64) -> Option<u64> {
        let s = self.segs.iter().find(|s| s.worker == Some(w))?;
        Some(s.end.saturating_sub(at))
    }

    /// Worker `w` wants to write `len` bytes at `pos` (its next unwritten position).
    pub fn claim(&mut self, w: WorkerId, pos: u64, len: u64) -> Claim {
        if self.leaves(w) {
            self.release(w);
            return Claim::Lost;
        }
        let Some(s) = self.segs.iter_mut().find(|s| s.worker == Some(w)) else {
            return Claim::Lost;
        };
        if pos != s.reserved {
            return Claim::Lost;
        }
        let n = len.min(s.unclaimed());
        s.reserved += n;
        s.heard_at = Some(std::time::Instant::now());
        if n > 0 {
            s.receiving = true;
        }
        Claim::Granted(n)
    }

    /// Worker `w` has written everything up to `upto`. Returns `Some(end)` when its segment is
    /// now complete (the worker is released and should call [`assign`](Self::assign) with
    /// `after = Some(end)`).
    pub fn commit(&mut self, w: WorkerId, upto: u64) -> Option<u64> {
        let s = self.segs.iter_mut().find(|s| s.worker == Some(w))?;
        s.cursor = upto.clamp(s.cursor, s.reserved);
        if s.cursor == s.end {
            s.worker = None;
            s.receiving = false;
            return Some(s.end);
        }
        None
    }

    /// Worker `w` failed or stopped: its segment becomes unassigned and uncommitted claims are
    /// dropped (those bytes will be fetched again).
    pub fn release(&mut self, w: WorkerId) {
        self.speeds.remove(&w);
        if let Some(s) = self.segs.iter_mut().find(|s| s.worker == Some(w)) {
            s.worker = None;
            s.reserved = s.cursor;
            s.receiving = false;
        }
    }

    /// Whether worker `w` holds a segment (it is fetching one).
    pub fn holds(&self, w: WorkerId) -> bool {
        self.segs.iter().any(|s| s.worker == Some(w))
    }

    /// Worker `w`, at the end of its segment, takes over the next one if nothing of it has
    /// arrived yet and its answer still runs to that segment's end (`upto`, exclusive): a
    /// connection already receiving those bytes keeps reading instead of leaving them to a
    /// request not yet answered, which the server may ignore (ranges) or refuse (a link that
    /// stops taking requests, #13). The next segment's worker, if any, loses it (its claims come
    /// back `Lost`).
    pub fn absorb_next(&mut self, w: WorkerId, upto: u64) -> bool {
        let Some(i) = self.segs.iter().position(|s| s.worker == Some(w)) else {
            return false;
        };
        let Some(next) = self.segs.get(i + 1).copied() else {
            return false;
        };
        if next.start != self.segs[i].end || next.reserved > next.start || next.end > upto {
            return false;
        }
        self.segs[i].end = next.end;
        self.segs.remove(i + 1);
        true
    }

    /// The server turned out not to support ranges: give the whole file back to `w` (the
    /// connection streaming from byte 0) and never split again. Fails if `w` doesn't own the
    /// segment at 0 or another segment already has data — then the download must restart.
    pub fn make_single(&mut self, w: WorkerId) -> bool {
        let Some(first) = self.segs.first().copied() else {
            return false;
        };
        if first.worker != Some(w) || self.segs[1..].iter().any(|s| s.cursor > s.start) {
            return false;
        }
        self.segs = vec![Segment {
            end: self.size,
            ..first
        }];
        self.min_split = u64::MAX;
        true
    }

    fn give(&mut self, i: usize, w: WorkerId, preempted: Option<WorkerId>) -> Assignment {
        let s = &mut self.segs[i];
        s.worker = Some(w);
        s.receiving = false;
        s.given_at = Some(std::time::Instant::now());
        s.heard_at = None;
        s.reserved = s.cursor;
        Assignment {
            from: s.cursor,
            to: s.end,
            written: s.cursor - s.start,
            preempted,
        }
    }
}

fn fresh(start: u64, end: u64, worker: Option<WorkerId>) -> Segment {
    Segment {
        start,
        cursor: start,
        reserved: start,
        end,
        worker,
        receiving: false,
        given_at: worker.map(|_| std::time::Instant::now()),
        heard_at: None,
    }
}

#[cfg(test)]
mod tests;
