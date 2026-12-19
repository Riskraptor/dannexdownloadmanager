//! Whether several networks together bring more than one alone. Two adapters on the same router
//! share one line: nothing is gained, and the person should know why.

use super::{Clock, Duration};

/// A speed counts once the same networks received for this long.
const STEADY: Duration = Duration::from_secs(6);
/// Below this share of one network's own speed on top of it, nothing is gained.
const WORTH: f64 = 1.1;

/// The speeds seen while one network received and while several did.
#[derive(Debug, Default)]
pub(super) struct Gain {
    /// Which networks received at the last look, and since when.
    now: Option<(Vec<bool>, Clock)>,
    /// The best one brought alone, and the best of several together, bytes/s.
    alone: f64,
    together: f64,
}

impl Gain {
    /// The networks' `speeds` at `now`. `held_back`: a limit or the disk decides them, they say
    /// nothing.
    pub(super) fn look(&mut self, now: Clock, speeds: &[u64], held_back: bool) {
        let who: Vec<bool> = speeds.iter().map(|s| *s > 0).collect();
        let since = match &self.now {
            Some((same, since)) if *same == who && !held_back => *since,
            _ => {
                self.now = Some((who, now));
                return;
            }
        };
        if held_back || now - since < STEADY {
            return;
        }
        let all = speeds.iter().sum::<u64>() as f64;
        match who.iter().filter(|r| **r).count() {
            0 => {}
            1 => self.alone = self.alone.max(all),
            _ => self.together = self.together.max(all),
        }
    }

    /// Measured: together no faster than one of them alone.
    pub(super) fn none(&self) -> bool {
        self.alone > 0.0 && self.together > 0.0 && self.together < self.alone * WORTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut Gain, from: Clock, at: u64, speeds: &[u64]) {
        for s in 0..8 {
            g.look(from + Duration::from_secs(at + s), speeds, false);
        }
    }

    #[test]
    fn two_adapters_on_one_line_gain_nothing() {
        let t = Clock::now();
        let mut g = Gain::default();
        run(&mut g, t, 0, &[10_000_000, 0]);
        assert!(!g.none(), "nothing to compare with yet");
        run(&mut g, t, 10, &[5_200_000, 4_900_000]);
        assert!(g.none());
        // Really more together.
        let mut g = Gain::default();
        run(&mut g, t, 0, &[10_000_000, 0]);
        run(&mut g, t, 10, &[9_800_000, 4_000_000]);
        assert!(!g.none());
        // A limit says nothing.
        let mut g = Gain::default();
        for s in 0..20 {
            g.look(t + Duration::from_secs(s), &[1_000_000, 0], true);
        }
        run(&mut g, t, 30, &[500_000, 500_000]);
        assert!(!g.none());
    }
}
