//! The search's share of the connection: one token bucket for everything it sends and receives
//! (DHT packets and metadata), at the rate the person set. What is sent is paid before it
//! goes; what arrives is paid when it comes, and the bucket's debt holds the next sends back,
//! so the average stays at the rate.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

// tokio's clock, which tests can pause and move.
use tokio::time::Instant;

pub struct Budget {
    /// Bytes per second; 0: no limit.
    rate: AtomicU64,
    bucket: Mutex<Bucket>,
}

struct Bucket {
    /// May go below zero: bytes received beyond what was paid.
    tokens: f64,
    at: Instant,
}

/// How long a burst may run at full speed: a second's worth.
const BURST_SECS: f64 = 1.0;

impl Budget {
    pub fn new(rate: u64) -> Budget {
        Budget {
            rate: AtomicU64::new(rate),
            bucket: Mutex::new(Bucket {
                tokens: 0.0,
                at: Instant::now(),
            }),
        }
    }

    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Relaxed)
    }

    pub fn set_rate(&self, rate: u64) {
        self.rate.store(rate, Ordering::Relaxed);
    }

    /// How long until `n` bytes may go, paying for them if they may go now.
    fn try_take(&self, n: u64) -> Option<Duration> {
        let rate = self.rate() as f64;
        let mut b = self.bucket.lock().unwrap();
        let now = Instant::now();
        if rate <= 0.0 {
            b.at = now;
            return None;
        }
        let elapsed = now.duration_since(b.at).as_secs_f64();
        b.tokens = (b.tokens + elapsed * rate).min(rate * BURST_SECS);
        b.at = now;
        if b.tokens >= 0.0 {
            b.tokens -= n as f64;
            None
        } else {
            Some(Duration::from_secs_f64((-b.tokens / rate).min(5.0)))
        }
    }

    /// Waits until the bucket isn't in debt, then pays `n` bytes.
    pub async fn take(&self, n: u64) {
        while let Some(wait) = self.try_take(n) {
            tokio::time::sleep(wait.max(Duration::from_millis(5))).await;
        }
    }

    /// Gives back bytes paid for that never came (a reply that didn't).
    pub fn charge_back(&self, n: u64) {
        let rate = self.rate() as f64;
        if rate <= 0.0 {
            return;
        }
        let mut b = self.bucket.lock().unwrap();
        b.tokens = (b.tokens + n as f64).min(rate * BURST_SECS);
    }

    /// Whether the bucket owes more than `secs` seconds' worth (what isn't needed waits then:
    /// answers to other nodes).
    pub fn over(&self, secs: f64) -> bool {
        let rate = self.rate() as f64;
        rate > 0.0 && self.bucket.lock().unwrap().tokens < -rate * secs
    }

    /// Pays for bytes that came without asking (a reply, a peer's message).
    pub fn charge(&self, n: u64) {
        if self.rate() == 0 {
            return;
        }
        self.bucket.lock().unwrap().tokens -= n as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_average_stays_at_the_rate() {
        let b = Budget::new(10_000);
        let t0 = tokio::time::Instant::now();
        for _ in 0..50 {
            b.take(1_000).await;
            b.charge(1_000);
        }
        // 100 KB at 10 KB/s: about ten seconds (the first second's burst aside).
        let secs = t0.elapsed().as_secs_f64();
        assert!((8.5..=11.0).contains(&secs), "{secs}");
    }

    #[tokio::test(start_paused = true)]
    async fn no_rate_never_waits() {
        let b = Budget::new(0);
        let t0 = tokio::time::Instant::now();
        for _ in 0..1000 {
            b.take(1 << 20).await;
            b.charge(1 << 20);
        }
        assert!(t0.elapsed() < Duration::from_millis(1));
    }
}
