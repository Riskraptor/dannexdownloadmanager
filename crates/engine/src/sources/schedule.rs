//! Which server a free connection asks next, and when a server is too slow to keep (pure rules).
//!
//! The planner already moves work to whoever is free (a free connection takes from the segment
//! that would finish last, `Planner::assign_paced`); this decides where the connections go:
//! each server in use is tried once on a real transfer, then a free connection goes to the
//! server whose connections receive the most each, as long as that server has room for another
//! (its cap: what it is known to allow, at most `MIRROR_CONNECTIONS` for another server).

/// The most connections one other server gets: mirrors are mostly volunteers' servers, and a
/// few connections each to several of them beat many to one.
pub(crate) const MIRROR_CONNECTIONS: u32 = 4;

/// The most other servers in use at once (more proven ones wait as spares).
pub(crate) const IN_USE: usize = 4;

/// A server is left out when its connections receive less than this fraction of the best
/// other server's (each), once measured: it would only hold parts the others bring sooner.
pub(crate) const SLOW_RATIO: u64 = 8;

/// A source as the choice sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Slot {
    /// Its connections now, and how many it may have.
    pub(crate) active: u32,
    pub(crate) cap: u32,
    /// What one of its connections receives, bytes/s (0: not known).
    pub(crate) speed: u64,
    /// `speed` comes from a real transfer of this download, not only a probe.
    pub(crate) measured: bool,
    /// Left out.
    pub(crate) out: bool,
}

/// Whether a server not tried yet is worth a connection's try beside connections receiving
/// `than` (bytes/s): unless its probe already says it brings less than 1/`SLOW_RATIO` of that.
fn promising(s: &Slot, than: u64) -> bool {
    s.speed == 0 || s.speed.saturating_mul(SLOW_RATIO) >= than
}

/// The source a free connection asks next, None when every one is full or out. A source not yet
/// measured on a real transfer and without a connection goes first (in order: the main address
/// first), so each one is tried, unless its probe says it is far slower than the best measured;
/// then the fastest per connection, the one with fewer connections when equal.
pub(crate) fn choose(sources: &[Slot]) -> Option<usize> {
    let open = |s: &Slot| !s.out && s.active < s.cap;
    let best = sources
        .iter()
        .filter(|s| s.measured && !s.out)
        .map(|s| s.speed)
        .max()
        .unwrap_or(0);
    if let Some(i) = sources
        .iter()
        .position(|s| open(s) && !s.measured && s.active == 0 && promising(s, best))
    {
        return Some(i);
    }
    sources
        .iter()
        .enumerate()
        .filter(|(_, s)| open(s))
        .max_by(|(i, a), (j, b)| {
            a.speed
                .cmp(&b.speed)
                .then(b.active.cmp(&a.active))
                .then(j.cmp(i))
        })
        .map(|(i, _)| i)
}

/// Whether source `i` is too slow to keep: measured, and its connections receive less than
/// 1/`SLOW_RATIO` of the best other source's. Never the main address (`i` 0).
pub(crate) fn too_slow(sources: &[Slot], i: usize) -> bool {
    let Some(me) = sources.get(i).filter(|s| s.measured && i > 0) else {
        return false;
    };
    let best = sources
        .iter()
        .enumerate()
        .filter(|(j, s)| *j != i && !s.out && s.measured)
        .map(|(_, s)| s.speed)
        .max()
        .unwrap_or(0);
    me.speed.saturating_mul(SLOW_RATIO) < best
}

/// Where a connection now on source `i` receiving `speed` (bytes/s; `measured` once it has
/// for long enough) should go instead, if anywhere: the source a free connection would take
/// (`choose`, this one's place counted free) when it is another, and either not tried yet by
/// any connection (and not far slower by its probe) or, measured, half as fast again per
/// connection. Its part goes on from where it is, on the other server.
pub(crate) fn move_to(sources: &[Slot], i: usize, speed: u64, measured: bool) -> Option<usize> {
    let mut slots = sources.to_vec();
    let me = slots.get_mut(i)?;
    me.active = me.active.saturating_sub(1);
    let j = choose(&slots).filter(|j| *j != i)?;
    let to = &slots[j];
    let worth = if !to.measured && to.active == 0 {
        promising(to, speed)
    } else {
        measured && to.speed.saturating_mul(2) >= speed.saturating_mul(3)
    };
    worth.then_some(j)
}

/// How many connections a download runs: what it may open (`wanted`), at most what its
/// sources in use allow together.
pub(crate) fn workers(wanted: u32, sources: &[Slot]) -> u32 {
    let room: u32 = sources
        .iter()
        .filter(|s| !s.out)
        .map(|s| s.cap)
        .fold(0u32, u32::saturating_add);
    wanted.min(room).max(1)
}

/// A running average of one connection's speed: the new measure weighs 30 %.
pub(crate) fn blend(old: u64, new: u64) -> u64 {
    if old == 0 {
        new
    } else {
        (old * 7 + new * 3) / 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(active: u32, cap: u32, speed: u64, measured: bool) -> Slot {
        Slot {
            active,
            cap,
            speed,
            measured,
            out: false,
        }
    }

    #[test]
    fn each_source_is_tried_then_the_fastest_gets_the_next_connection() {
        // The main address measured, a mirror not yet: the mirror is tried.
        let v = [s(3, 8, 1_000_000, true), s(0, 4, 200_000, false)];
        assert_eq!(choose(&v), Some(1));
        // Both measured: the faster one, while it has room.
        let v = [s(3, 8, 1_000_000, true), s(1, 4, 4_000_000, true)];
        assert_eq!(choose(&v), Some(1));
        let full = [s(3, 8, 1_000_000, true), s(4, 4, 4_000_000, true)];
        assert_eq!(choose(&full), Some(0));
        // Equal speeds: fewer connections.
        let v = [s(3, 8, 1_000, true), s(1, 4, 1_000, true)];
        assert_eq!(choose(&v), Some(1));
        // Everything full or out.
        let mut out = s(0, 4, 9, true);
        out.out = true;
        assert_eq!(choose(&[s(8, 8, 1, true), out]), None);
        // A mirror being tried (one connection, not measured yet) isn't given a second before
        // it says what it does, while others have room.
        let v = [s(2, 8, 1_000, true), s(1, 4, 0, false)];
        assert_eq!(choose(&v), Some(0));
    }

    #[test]
    fn a_slow_mirror_is_left_out_never_the_main_address() {
        let v = [
            s(2, 8, 100_000, true),
            s(1, 4, 4_000_000, true),
            s(1, 4, 600_000, true),
        ];
        assert!(!too_slow(&v, 0), "the main address stays");
        assert!(!too_slow(&v, 1));
        assert!(!too_slow(&v, 2), "above 1/8 of the best: kept");
        let v = [
            s(2, 8, 100_000, true),
            s(1, 4, 4_000_000, true),
            s(1, 4, 400_000, true),
        ];
        assert!(too_slow(&v, 2), "a tenth of the best");
        assert!(!too_slow(&v, 0), "the main address, however slow");
        // Not measured yet: kept.
        let v = [
            s(2, 8, 100_000, true),
            s(1, 4, 8_000_000, true),
            s(1, 4, 1, false),
        ];
        assert!(!too_slow(&v, 2));
    }

    #[test]
    fn a_connection_moves_to_an_untried_or_much_faster_server() {
        // Eight on a slow main server, a mirror not tried yet: one goes to try it, even before
        // its own pace is measured.
        let v = [s(8, u32::MAX, 250_000, true), s(0, 4, 50_000, false)];
        assert_eq!(move_to(&v, 0, 250_000, true), Some(1));
        assert_eq!(move_to(&v, 0, 250_000, false), Some(1));
        // Unless its probe says it is far slower (an eighth).
        let v = [s(8, u32::MAX, 4_000_000, true), s(0, 4, 256_000, false)];
        assert_eq!(move_to(&v, 0, 4_000_000, false), None);
        assert_eq!(choose(&v), Some(0), "not tried while the main one has room");
        let v = [s(8, 8, 4_000_000, true), s(0, 4, 256_000, false)];
        assert_eq!(choose(&v), Some(1), "the main one full: still taken");
        // Tried: half as fast again per connection draws more, while it has room.
        let v = [s(7, u32::MAX, 250_000, true), s(1, 4, 400_000, true)];
        assert_eq!(move_to(&v, 0, 250_000, true), Some(1));
        assert_eq!(
            move_to(&v, 0, 250_000, false),
            None,
            "not before its pace is known"
        );
        let full = [s(4, u32::MAX, 250_000, true), s(4, 4, 600_000, true)];
        assert_eq!(move_to(&full, 0, 250_000, true), None);
        // Only a little faster: it stays (a move costs a new request).
        let v = [s(7, u32::MAX, 250_000, true), s(1, 4, 350_000, true)];
        assert_eq!(move_to(&v, 0, 250_000, true), None);
        // The best place is where it is.
        let v = [s(3, u32::MAX, 2_000_000, true), s(1, 4, 400_000, true)];
        assert_eq!(move_to(&v, 0, 2_000_000, true), None);
        assert_eq!(
            move_to(&v, 1, 400_000, true),
            Some(0),
            "and back, when the main one is faster"
        );
    }

    #[test]
    fn connections_follow_what_the_sources_allow() {
        assert_eq!(
            workers(8, &[s(0, 2, 0, false)]),
            2,
            "a server that allows 2"
        );
        assert_eq!(workers(8, &[s(0, 2, 0, false), s(0, 4, 0, false)]), 6);
        assert_eq!(
            workers(
                8,
                &[s(0, 8, 0, false), s(0, 4, 0, false), s(0, 4, 0, false)]
            ),
            8,
            "never more than the download's own number"
        );
        assert_eq!(blend(0, 10), 10);
        assert_eq!(blend(10, 20), 13);
    }
}
