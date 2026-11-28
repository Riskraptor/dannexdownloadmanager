//! Work for a connection whose server holds only parts of the file (another DDM still
//! downloading it): [`Planner::assign_within`]. Its assignment lies inside what the server holds,
//! so it never asks for a byte the server hasn't got; the segments stay contiguous. And for the
//! other connections while such a server is used ([`Planner::assign_avoiding`]): they leave it
//! what it has and what it is fetching, and take the far half of what is left.

use super::*;

impl Planner {
    /// [`assign_paced`](Self::assign_paced) for worker `w` whose server holds only `have`
    /// (`[from, to)` ranges, in order, merged): an unassigned part inside them first (the one
    /// going on from `after` before the others), cut to what the server holds; else the part
    /// of another connection's segment that the server holds, as much of it as possible (the
    /// holder keeps what it receives while `w`'s request waits for its first byte, `pace`). What
    /// is left of a segment past the server's range becomes a part of its own, unassigned.
    /// None: the server holds nothing that is still to fetch.
    pub fn assign_within(
        &mut self,
        w: WorkerId,
        after: Option<u64>,
        pace: Option<Pace>,
        have: &[(u64, u64)],
    ) -> Option<Assignment> {
        self.release(w);
        if let Some(p) = pace {
            self.set_speed(w, p.speed);
        }
        if let Some(a) = self.open_within(w, after, have) {
            return Some(a);
        }
        self.split_within(w, pace, have)
    }

    /// [`assign_paced`](Self::assign_paced) for worker `w` on a server that holds the whole
    /// file, while servers that hold only parts of it (other DDMs downloading it) have `theirs`
    /// and are fetching `coming`: work outside both first (an unassigned part, else another
    /// connection's); else the far half of the largest part still to fetch that they don't
    /// have: their connections bring the near half, from where they are, and two computers on
    /// the same file share the work. Never a part they have (their bytes come over the local
    /// network). None: nothing worth a connection now.
    pub fn assign_avoiding(
        &mut self,
        w: WorkerId,
        after: Option<u64>,
        pace: Option<Pace>,
        theirs: &[(u64, u64)],
        coming: &[(u64, u64)],
    ) -> Option<Assignment> {
        if theirs.is_empty() && coming.is_empty() {
            return self.assign_paced(w, after, pace);
        }
        self.release(w);
        if let Some(p) = pace {
            self.set_speed(w, p.speed);
        }
        let mut taken: Vec<(u64, u64)> = theirs.iter().chain(coming).copied().collect();
        taken.sort_unstable();
        let free = outside(&taken, self.size);
        if let Some(a) = self.open_within(w, after, &free) {
            return Some(a);
        }
        if let Some(a) = self.split_within(w, pace, &free) {
            return Some(a);
        }
        self.far_half(w, theirs)
    }

    /// The far half of the largest part left that `theirs` doesn't cover (unassigned, or
    /// another connection's from where it is); a part too small to halve, unassigned, whole.
    fn far_half(&mut self, w: WorkerId, theirs: &[(u64, u64)]) -> Option<Assignment> {
        // Where a segment's bytes they don't have begin.
        let from = |s: &Segment| {
            let mut u = s.reserved;
            for &(a, b) in theirs {
                if a <= u && u < b {
                    u = b;
                }
            }
            u.min(s.end)
        };
        let (i, seg, u) = self
            .segs
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s, from(s)))
            .filter(|(_, s, u)| *u < s.end)
            .max_by_key(|(i, s, u)| (s.end - u, std::cmp::Reverse(*i)))
            .map(|(i, s, u)| (i, *s, u))?;
        let half = (seg.end - u) / 2;
        if half < self.min_split.max(self.floor) {
            // Too small to halve: an unassigned one whole, from where their bytes end.
            if seg.worker.is_some() {
                return None;
            }
            let mut i = i;
            if u > seg.cursor {
                self.segs[i].end = u;
                self.segs.insert(i + 1, fresh(u, seg.end, None));
                i += 1;
            }
            return Some(self.give(i, w, None));
        }
        let mut mid = u + half;
        let aligned = mid - mid % ALIGN;
        if aligned >= u.max(seg.reserved + self.min_split) {
            mid = aligned;
        }
        // Not inside a part of theirs further on.
        for &(a, b) in theirs {
            if a <= mid && mid < b {
                mid = b;
            }
        }
        if mid + self.min_split > seg.end {
            return None;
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

    /// The first part of `have` inside `[from, to)` worth a request: at least `min_split`, or
    /// all of `[from, to)` (a short tail).
    fn inside(&self, from: u64, to: u64, have: &[(u64, u64)]) -> Option<(u64, u64)> {
        have.iter()
            .map(|&(a, b)| (a.max(from), b.min(to)))
            .find(|&(a, b)| b > a && (b - a >= self.min_split || (a == from && b == to)))
    }

    /// Step 1: an unassigned segment's open part inside `have`, cut out of it.
    fn open_within(
        &mut self,
        w: WorkerId,
        after: Option<u64>,
        have: &[(u64, u64)],
    ) -> Option<Assignment> {
        let fits = |p: &Self, s: &Segment| {
            (s.worker.is_none() && s.unclaimed() > 0)
                .then(|| p.inside(s.reserved, s.end, have))
                .flatten()
        };
        let i = self
            .segs
            .iter()
            .position(|s| Some(s.start) == after && fits(self, s).is_some())
            .or_else(|| self.segs.iter().position(|s| fits(self, s).is_some()))?;
        let (from, to) = fits(self, &self.segs[i])?;
        let mut i = i;
        // The bytes before the server's range stay a part of their own.
        if from > self.segs[i].cursor {
            let end = self.segs[i].end;
            self.segs[i].end = from;
            self.segs.insert(i + 1, fresh(from, end, None));
            i += 1;
        }
        // And those after it.
        if to < self.segs[i].end {
            let end = self.segs[i].end;
            self.segs[i].end = to;
            self.segs.insert(i + 1, fresh(to, end, None));
        }
        Some(self.give(i, w, None))
    }

    /// Step 3: the largest part of another connection's segment inside `have`, taken from where
    /// the holder would get after `pace.setup` at its pace (or where the server's range begins,
    /// when later).
    fn split_within(
        &mut self,
        w: WorkerId,
        pace: Option<Pace>,
        have: &[(u64, u64)],
    ) -> Option<Assignment> {
        let n = pace.map_or(0.0, |p| p.speed as f64);
        let t = pace.map_or(0.0, |p| p.setup.as_secs_f64());
        let mut best: Option<(usize, u64, u64)> = None;
        for (i, s) in self.segs.iter().enumerate() {
            if s.unclaimed() == 0 {
                continue;
            }
            let h = s
                .worker
                .and_then(|h| self.speeds.get(&h).copied())
                .filter(|v| *v > 0)
                .map_or(n, |v| v as f64);
            // The holder keeps what it receives while the new request waits, at least min_split.
            let keep = ((t * h) as u64).max(self.min_split).max(self.floor);
            let earliest = s.reserved.saturating_add(keep);
            for &(a, b) in have {
                let (x, y) = (a.max(earliest), b.min(s.end));
                if y <= x || y - x < self.min_split {
                    continue;
                }
                // A cut at a page boundary when it was the holder's pace that placed it.
                let mut mid = x;
                if x == earliest {
                    let up = x.div_ceil(ALIGN) * ALIGN;
                    if up < y && y - up >= self.min_split {
                        mid = up;
                    }
                }
                if best.is_none_or(|(_, m, e)| y - mid > e - m) {
                    best = Some((i, mid, y));
                }
            }
        }
        let (i, mid, to) = best?;
        let end = self.segs[i].end;
        self.segs[i].end = mid;
        self.segs.insert(i + 1, fresh(mid, to, Some(w)));
        if to < end {
            self.segs.insert(i + 2, fresh(to, end, None));
        }
        Some(Assignment {
            from: mid,
            to,
            written: 0,
            preempted: None,
        })
    }
}

/// What of `[0, size)` the ranges (in order, possibly overlapping) leave.
fn outside(ranges: &[(u64, u64)], size: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut at = 0;
    for &(a, b) in ranges {
        if a > at {
            out.push((at, a.min(size)));
        }
        at = at.max(b);
    }
    if at < size {
        out.push((at, size));
    }
    out.retain(|(a, b)| b > a);
    out
}
