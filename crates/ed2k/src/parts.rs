//! A download's bookkeeping, without a network or a disk: the bytes there (`Ranges`), each part
//! checked or not, and the blocks asked of each peer. A peer is given the next block of a part it
//! has: a part already begun first (it is checked sooner), else the rarest among the peers known,
//! the file's start breaking ties; when every block left is asked of someone, a peer may ask for
//! one of another's too (the end of the download), and the first copy to come is kept.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hash::{part_count, part_range};
use crate::{BLOCK_SIZE, PART_SIZE};

/// Byte ranges `[start, end)`, sorted and merged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ranges(Vec<(u64, u64)>);

impl Ranges {
    pub fn from_vec(mut v: Vec<(u64, u64)>) -> Ranges {
        v.retain(|(s, e)| s < e);
        v.sort_unstable();
        let mut r = Ranges::default();
        for (s, e) in v {
            r.add(s, e);
        }
        r
    }

    pub fn as_slice(&self) -> &[(u64, u64)] {
        &self.0
    }

    pub fn add(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        let (mut s, mut e) = (start, end);
        // Every range touching [s, e) joins it.
        let first = self.0.partition_point(|&(_, re)| re < s);
        let mut last = first;
        while last < self.0.len() && self.0[last].0 <= e {
            s = s.min(self.0[last].0);
            e = e.max(self.0[last].1);
            last += 1;
        }
        self.0.splice(first..last, [(s, e)]);
    }

    pub fn remove(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        let mut out = Vec::with_capacity(self.0.len() + 1);
        for &(s, e) in &self.0 {
            if e <= start || s >= end {
                out.push((s, e));
                continue;
            }
            if s < start {
                out.push((s, start));
            }
            if e > end {
                out.push((end, e));
            }
        }
        self.0 = out;
    }

    /// Whether all of `[start, end)` is there.
    pub fn covers(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return true;
        }
        let i = self.0.partition_point(|&(_, e)| e <= start);
        self.0.get(i).is_some_and(|&(s, e)| s <= start && e >= end)
    }

    pub fn total(&self) -> u64 {
        self.0.iter().map(|(s, e)| e - s).sum()
    }

    /// The first stretch of `[start, end)` that isn't there.
    pub fn first_gap(&self, start: u64, end: u64) -> Option<(u64, u64)> {
        let mut at = start;
        let i = self.0.partition_point(|&(_, e)| e <= start);
        for &(s, e) in &self.0[i..] {
            if s >= end {
                break;
            }
            if s > at {
                return Some((at, s.min(end)));
            }
            at = at.max(e);
            if at >= end {
                return None;
            }
        }
        (at < end).then_some((at, end))
    }
}

/// A block asked of a peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    end: u64,
    peer: u64,
}

pub(crate) struct Parts {
    size: u64,
    pub done: Ranges,
    verified: Vec<bool>,
    /// Being checked now: not given out, not checked twice.
    checking: Vec<bool>,
    /// Blocks asked, by their start.
    asked: BTreeMap<u64, Asked>,
}

impl Parts {
    pub fn new(size: u64) -> Parts {
        let n = part_count(size);
        Parts {
            size,
            done: Ranges::default(),
            verified: vec![false; n],
            checking: vec![false; n],
            asked: BTreeMap::new(),
        }
    }

    pub fn count(&self) -> usize {
        self.verified.len()
    }

    pub fn part_of(&self, offset: u64) -> usize {
        ((offset / PART_SIZE) as usize).min(self.count() - 1)
    }

    pub fn range(&self, part: usize) -> (u64, u64) {
        part_range(self.size, part)
    }

    pub fn complete(&self, part: usize) -> bool {
        let (s, e) = self.range(part);
        self.done.covers(s, e)
    }

    pub fn is_verified(&self, part: usize) -> bool {
        self.verified.get(part).copied().unwrap_or(false)
    }

    /// Each part checked or not (what a peer is told DDM has).
    pub fn verified(&self) -> &[bool] {
        &self.verified
    }

    pub fn verified_bytes(&self) -> u64 {
        (0..self.count())
            .filter(|p| self.verified[*p])
            .map(|p| {
                let (s, e) = self.range(p);
                e - s
            })
            .sum()
    }

    pub fn all_verified(&self) -> bool {
        self.verified.iter().all(|v| *v)
    }

    pub fn all_complete(&self) -> bool {
        self.done.covers(0, self.size)
    }

    /// Whether a part is still wanted: neither there nor being checked.
    fn wanted(&self, part: usize) -> bool {
        !self.verified[part] && !self.checking[part] && !self.complete(part)
    }

    /// Whether any part `has` names is wanted.
    pub fn wants_any(&self, has: &dyn Fn(usize) -> bool) -> bool {
        (0..self.count()).any(|p| has(p) && self.wanted(p))
    }

    /// The next block to ask `peer` for, among the parts `has` names (`avail`: how many peers
    /// have each part, for the rarest first); None when it has nothing wanted that isn't asked.
    pub fn pick(
        &mut self,
        peer: u64,
        has: &dyn Fn(usize) -> bool,
        avail: &[u32],
    ) -> Option<(u64, u64)> {
        let mut order: Vec<usize> = (0..self.count())
            .filter(|p| has(*p) && self.wanted(*p))
            .collect();
        let begun = |p: usize| {
            let (s, e) = self.range(p);
            self.done.first_gap(s, e) != Some((s, e)) || self.asked.range(s..e).next().is_some()
        };
        order.sort_by_key(|p| (!begun(*p), avail.get(*p).copied().unwrap_or(0), *p));
        for endgame in [false, true] {
            for &p in &order {
                if let Some(block) = self.block_in(p, peer, endgame) {
                    if !endgame {
                        self.asked.insert(block.0, Asked { end: block.1, peer });
                    }
                    return Some(block);
                }
            }
        }
        None
    }

    /// The first stretch of part `p` neither there nor asked (with `endgame`, asked of another
    /// peer is allowed), within one block.
    fn block_in(&self, p: usize, peer: u64, endgame: bool) -> Option<(u64, u64)> {
        let (ps, pe) = self.range(p);
        let mut bs = ps;
        while bs < pe {
            let be = (bs + BLOCK_SIZE).min(pe);
            let mut at = bs;
            while let Some((gs, ge)) = self.done.first_gap(at, be) {
                if let Some(free) = self.unasked(gs, ge, peer, endgame) {
                    return Some(free);
                }
                at = ge;
            }
            bs = be;
        }
        None
    }

    /// The first stretch of `[gs, ge)` no block asked covers; with `endgame`, else a stretch asked
    /// of a peer other than `peer`.
    fn unasked(&self, gs: u64, ge: u64, peer: u64, endgame: bool) -> Option<(u64, u64)> {
        // Asked blocks don't overlap: only the last one starting before `gs` can reach into it.
        let before = self.asked.range(..gs).next_back();
        let overlapping = before
            .into_iter()
            .chain(self.asked.range(gs..ge))
            .filter(|(_, a)| a.end > gs);
        let mut at = gs;
        let mut other = None;
        for (s, a) in overlapping {
            if *s > at {
                return Some((at, *s));
            }
            if other.is_none() && a.peer != peer {
                other = Some(((*s).max(gs), a.end.min(ge)));
            }
            at = at.max(a.end);
            if at >= ge {
                break;
            }
        }
        if at < ge {
            return Some((at, ge));
        }
        other.filter(|_| endgame)
    }

    /// Bytes `[start, end)` are written: the parts this completes (to check now).
    pub fn received(&mut self, start: u64, end: u64) -> Vec<usize> {
        let end = end.min(self.size);
        if start >= end {
            return Vec::new();
        }
        self.done.add(start, end);
        // Asked blocks now there are no longer asked.
        let done = &self.done;
        self.asked.retain(|s, a| !done.covers(*s, a.end));
        (self.part_of(start)..=self.part_of(end - 1))
            .filter(|p| !self.verified[*p] && !self.checking[*p] && self.complete(*p))
            .collect()
    }

    /// The blocks `peer` asked for are free again (it went away).
    pub fn release(&mut self, peer: u64) {
        self.asked.retain(|_, a| a.peer != peer);
    }

    pub fn checking(&mut self, part: usize, on: bool) {
        if let Some(c) = self.checking.get_mut(part) {
            *c = on;
        }
    }

    pub fn is_checking(&self, part: usize) -> bool {
        self.checking.get(part).copied().unwrap_or(false)
    }

    pub fn set_verified(&mut self, part: usize) {
        if part < self.count() {
            self.verified[part] = true;
            self.checking[part] = false;
        }
    }

    /// A part's hash was wrong: all of it downloads again.
    pub fn failed(&mut self, part: usize) {
        if part < self.count() {
            let (s, e) = self.range(part);
            self.done.remove(s, e);
            self.verified[part] = false;
            self.checking[part] = false;
            self.asked.retain(|bs, _| *bs < s || *bs >= e);
        }
    }

    /// Complete parts not yet checked nor being checked (a hash set came after them).
    pub fn unchecked(&self) -> Vec<usize> {
        (0..self.count())
            .filter(|p| !self.verified[*p] && !self.checking[*p] && self.complete(*p))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_merge_split_and_find_gaps() {
        let mut r = Ranges::default();
        r.add(10, 20);
        r.add(30, 40);
        r.add(20, 25);
        assert_eq!(r.as_slice(), &[(10, 25), (30, 40)]);
        r.add(5, 35);
        assert_eq!(r.as_slice(), &[(5, 40)]);
        r.remove(10, 12);
        assert_eq!(r.as_slice(), &[(5, 10), (12, 40)]);
        assert!(r.covers(12, 40) && !r.covers(9, 13));
        assert_eq!(r.total(), 33);
        assert_eq!(r.first_gap(0, 50), Some((0, 5)));
        assert_eq!(r.first_gap(6, 50), Some((10, 12)));
        assert_eq!(r.first_gap(12, 50), Some((40, 50)));
        assert_eq!(r.first_gap(12, 40), None);
        assert_eq!(
            Ranges::from_vec(vec![(3, 4), (1, 2), (2, 3), (9, 9)]).as_slice(),
            &[(1, 4)]
        );
    }

    fn all(_: usize) -> bool {
        true
    }

    #[test]
    fn blocks_go_out_once_and_finish_parts_first() {
        let size = PART_SIZE * 2 + 1000;
        let mut p = Parts::new(size);
        assert_eq!(p.count(), 3);
        let a = p.pick(1, &all, &[]).unwrap();
        assert_eq!(a, (0, BLOCK_SIZE));
        let b = p.pick(2, &all, &[]).unwrap();
        assert_eq!(
            b,
            (BLOCK_SIZE, 2 * BLOCK_SIZE),
            "the begun part, its next block"
        );
        // The rarest part first when none is begun: peer 3 only has parts 1 and 2, part 2 rarer.
        let mut q = Parts::new(size);
        let only_1_2 = |i: usize| i > 0;
        assert_eq!(q.pick(3, &only_1_2, &[5, 5, 1]).unwrap().0, 2 * PART_SIZE);
        // Received: no longer asked; the part completes when all its blocks are there.
        assert!(p.received(a.0, a.1).is_empty());
        p.release(2);
        assert_eq!(p.pick(4, &all, &[]).unwrap(), b, "released, given again");
    }

    #[test]
    fn a_part_completes_and_checks() {
        let size = PART_SIZE + 10;
        let mut p = Parts::new(size);
        assert_eq!(p.received(0, PART_SIZE - 1), Vec::<usize>::new());
        assert_eq!(p.received(PART_SIZE - 1, PART_SIZE), vec![0]);
        p.checking(0, true);
        assert!(p.received(0, 10).is_empty(), "not again while checking");
        p.set_verified(0);
        assert!(p.is_verified(0) && !p.all_verified());
        assert_eq!(p.received(PART_SIZE, size), vec![1]);
        p.failed(1);
        assert!(!p.complete(1));
        assert_eq!(p.pick(1, &all, &[]).unwrap(), (PART_SIZE, size));
        p.received(PART_SIZE, size);
        p.set_verified(1);
        assert!(p.all_verified());
        assert_eq!(p.verified_bytes(), size);
        assert!(p.pick(1, &all, &[]).is_none());
    }

    #[test]
    fn a_partly_there_block_asks_only_its_gap() {
        let mut p = Parts::new(PART_SIZE);
        p.received(0, 1000);
        p.received(2000, BLOCK_SIZE);
        assert_eq!(p.pick(1, &all, &[]).unwrap(), (1000, 2000));
    }

    #[test]
    fn the_end_shares_the_last_blocks() {
        let mut p = Parts::new(BLOCK_SIZE * 2);
        let a = p.pick(1, &all, &[]).unwrap();
        let b = p.pick(1, &all, &[]).unwrap();
        assert_ne!(a, b);
        // Peer 2 gets a copy of one asked of peer 1; peer 1 nothing more.
        assert!(p.pick(2, &all, &[]).is_some());
        assert!(p.pick(1, &all, &[]).is_none());
    }

    #[test]
    fn only_parts_the_peer_has() {
        let mut p = Parts::new(PART_SIZE * 3);
        let second = |i: usize| i == 1;
        assert_eq!(p.pick(1, &second, &[]).unwrap().0, PART_SIZE);
        assert!(p.wants_any(&second));
        let none = |_: usize| false;
        assert!(p.pick(1, &none, &[]).is_none() && !p.wants_any(&none));
    }
}
