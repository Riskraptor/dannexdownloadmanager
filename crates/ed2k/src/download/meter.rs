//! Speeds: bytes counted as they come, over the last few seconds, for the download and each peer.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// The window a speed is measured over.
const WINDOW: Duration = Duration::from_secs(4);

/// Bytes by tenth of a second, the last `WINDOW` of them.
#[derive(Default)]
struct Series {
    ticks: VecDeque<(Instant, u64)>,
}

impl Series {
    fn add(&mut self, n: u64) {
        let now = Instant::now();
        match self.ticks.back_mut() {
            Some((at, bytes)) if now.duration_since(*at) < Duration::from_millis(100) => {
                *bytes += n;
            }
            _ => self.ticks.push_back((now, n)),
        }
        self.prune(now);
    }

    fn prune(&mut self, now: Instant) {
        while self
            .ticks
            .front()
            .is_some_and(|(at, _)| now.duration_since(*at) > WINDOW)
        {
            self.ticks.pop_front();
        }
    }

    fn rate(&self) -> u64 {
        let now = Instant::now();
        let recent = self
            .ticks
            .iter()
            .filter(|(at, _)| now.duration_since(*at) <= WINDOW);
        let (mut bytes, mut oldest) = (0u64, now);
        for (at, n) in recent {
            bytes += n;
            oldest = oldest.min(*at);
        }
        // Over the time the bytes span, at least a second (a first burst isn't a speed).
        let secs = now
            .duration_since(oldest)
            .max(Duration::from_secs(1))
            .as_secs_f64();
        (bytes as f64 / secs) as u64
    }
}

#[derive(Default)]
pub(crate) struct Meter {
    all: Series,
    by_peer: HashMap<u64, Series>,
}

impl Meter {
    pub fn add(&mut self, n: u64) {
        self.all.add(n);
    }

    pub fn add_for(&mut self, peer: u64, n: u64) {
        self.all.add(n);
        self.by_peer.entry(peer).or_default().add(n);
    }

    pub fn rate(&self) -> u64 {
        self.all.rate()
    }

    pub fn rate_of(&self, peer: u64) -> u64 {
        self.by_peer.get(&peer).map_or(0, Series::rate)
    }

    pub fn forget(&mut self, peer: u64) {
        self.by_peer.remove(&peer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_by_peer() {
        let mut m = Meter::default();
        assert_eq!(m.rate(), 0);
        m.add_for(1, 1000);
        m.add(500);
        assert_eq!(m.rate(), 1500, "a first burst over one second");
        assert_eq!(m.rate_of(1), 1000);
        assert_eq!(m.rate_of(2), 0);
        m.forget(1);
        assert_eq!(m.rate_of(1), 0);
    }
}
