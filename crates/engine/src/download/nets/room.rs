//! A disk the networks together outrun (`Room`): half the connections while it can't keep up,
//! twice as many again each time it went without trouble for a while. Writes that wait would
//! otherwise pile up in memory and stall every connection at once.

use super::{Clock, Duration};

/// After a write kept a connection waiting (`Ctx::disk_took`), how long until the next change:
/// what the last one did shows first.
const REST: Duration = Duration::from_secs(10);

/// The connections the disk leaves room for.
#[derive(Debug, Default)]
pub(super) struct Room(Option<(u32, Clock)>);

impl Room {
    /// The most connections now; None: the disk isn't the limit.
    pub(super) fn most(&self) -> Option<u32> {
        self.0.map(|(most, _)| most)
    }

    /// At `now`, with `on` connections of the `all` there could be; `slow`: a write waited since
    /// the last look. The new limit, when connections have to stop for it.
    pub(super) fn look(&mut self, slow: bool, on: u32, all: u32, now: Clock) -> Option<u32> {
        match self.0 {
            Some((_, until)) if now < until => None,
            _ if slow && on > 1 => {
                self.0 = Some((on / 2, now + REST));
                Some(on / 2)
            }
            Some((most, _)) => {
                let more = most.saturating_mul(2);
                self.0 = (more < all).then_some((more, now + REST));
                None
            }
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_disk_halves_the_connections_until_it_keeps_up() {
        let t = Clock::now();
        let secs = |s| t + Duration::from_secs(s);
        let mut r = Room::default();
        assert_eq!(r.look(false, 16, 16, t), None);
        assert_eq!(r.most(), None);
        assert_eq!(r.look(true, 16, 16, t), Some(8));
        // Writes still waiting from before: one cut at a time.
        assert_eq!(r.look(true, 8, 16, secs(1)), None);
        assert_eq!(r.look(true, 8, 16, secs(11)), Some(4));
        // It keeps up: back in steps, then no limit.
        assert_eq!(r.look(false, 4, 16, secs(22)), None);
        assert_eq!(r.most(), Some(8));
        assert_eq!(r.look(false, 8, 16, secs(33)), None);
        assert_eq!(r.most(), None);
        // One connection is never cut.
        assert_eq!(r.look(true, 1, 16, secs(40)), None);
        assert_eq!(r.most(), None);
    }
}
