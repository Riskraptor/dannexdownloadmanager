//! A download's speed and time left, as the update window shows them.

/// A download's speed, smoothed over its last seconds, from samples of its bytes.
#[derive(Clone, Debug, Default)]
pub struct Rate {
    last: Option<(f64, u64)>,
    speed: f64,
}

impl Rate {
    /// `got` bytes at `t` seconds. Fewer bytes than before (a try that started over) starts the
    /// count afresh.
    pub fn sample(&mut self, t: f64, got: u64) {
        let Some((t0, got0)) = self.last else {
            self.last = Some((t, got));
            return;
        };
        if got < got0 {
            *self = Rate {
                last: Some((t, got)),
                speed: 0.0,
            };
            return;
        }
        let dt = t - t0;
        if dt < 0.5 {
            return;
        }
        let now = (got - got0) as f64 / dt;
        self.speed = if self.speed == 0.0 {
            now
        } else {
            self.speed * 0.6 + now * 0.4
        };
        self.last = Some((t, got));
    }

    /// Bytes a second, once known.
    pub fn speed(&self) -> Option<f64> {
        (self.speed >= 1.0).then_some(self.speed)
    }

    /// Seconds until `total`, at this speed.
    pub fn secs_left(&self, got: u64, total: u64) -> Option<f64> {
        let speed = self.speed()?;
        (total > got).then(|| (total - got) as f64 / speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_and_time_left_settle() {
        let mut r = Rate::default();
        assert_eq!(r.speed(), None);
        r.sample(0.0, 0);
        r.sample(0.2, 100_000);
        assert_eq!(r.speed(), None, "too soon to tell");
        r.sample(1.0, 1_000_000);
        assert_eq!(r.speed(), Some(1_000_000.0));
        assert_eq!(r.secs_left(1_000_000, 11_000_000), Some(10.0));
        // A steadier rate pulls it, not at once.
        r.sample(2.0, 1_500_000);
        let s = r.speed().unwrap();
        assert!(s < 1_000_000.0 && s > 500_000.0, "{s}");
        // Done: no time left to show.
        assert_eq!(r.secs_left(5, 5), None);
        // A try that started over starts the count afresh.
        r.sample(3.0, 100);
        assert_eq!(r.speed(), None);
    }
}
