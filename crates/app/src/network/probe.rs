//! The round-trip probe behind "Leave room for other apps": twice a second while DDM downloads,
//! one TCP handshake to the server it downloads from (or the gateway, or the DNS server, when
//! no server of its own is known: torrents), closed at once with a reset. A handshake is a few
//! dozen bytes each way; its time is the round trip, and the part above the quickest one seen is
//! the time spent waiting in queues on the way ([`Delay`]).
//!
//! TCP rather than ping or a DNS question: no privileges, nothing Windows' firewall asks about
//! (a UDP socket is a listening one to it, `mdm_engine::dns`), and through the chosen network
//! adapter like every connection of DDM's (`net::tcp_connect`).

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the probe asks.
pub const EVERY: Duration = Duration::from_millis(500);
/// A handshake slower than this is lost.
const TIMEOUT: Duration = Duration::from_secs(1);
/// The base is the quickest round trip of the last ten minutes, kept per half minute.
const BUCKET: Duration = Duration::from_secs(30);
const BUCKETS: usize = 20;
/// The current delay: the latest sample, while it is this recent. Not the quickest of the last
/// few: that lags a queue as it builds, and the controller held a line's delay at 300 ms with it
/// (a 1.6 s window, measured in `backoff`'s simulation) where the latest holds it at 40; a late
/// answer alone is smoothed by the controller, which needs 1.5 s over its target to act.
const RECENT: Duration = Duration::from_millis(1600);
/// Samples before a target's delay is trusted.
const WARM: usize = 3;

/// One target's round trips: its base (the quickest of the last ten minutes, or the
/// download's own connection opening if quicker) and the recent ones.
#[derive(Clone, Debug, Default)]
pub struct Delay {
    buckets: VecDeque<(Instant, Duration)>,
    recent: VecDeque<(Instant, Duration)>,
    /// The quickest connection the download itself opened to this server (`Server::rtt`).
    pub hint: Option<Duration>,
    count: usize,
}

impl Delay {
    pub fn push(&mut self, now: Instant, rtt: Duration) {
        self.count += 1;
        match self.buckets.back_mut() {
            Some((start, min)) if now.saturating_duration_since(*start) < BUCKET => {
                *min = (*min).min(rtt);
            }
            _ => {
                self.buckets.push_back((now, rtt));
                while self.buckets.len() > BUCKETS {
                    self.buckets.pop_front();
                }
            }
        }
        self.recent.push_back((now, rtt));
        while self
            .recent
            .front()
            .is_some_and(|(t, _)| now.saturating_duration_since(*t) > RECENT)
        {
            self.recent.pop_front();
        }
    }

    /// The round trip without queues.
    pub fn base(&self) -> Option<Duration> {
        let seen = self.buckets.iter().map(|(_, d)| *d).min();
        match (seen, self.hint) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, _) => a,
        }
    }

    /// The queueing delay now (None until warmed up, or with no recent sample).
    pub fn queue(&self, now: Instant) -> Option<Duration> {
        if self.count < WARM {
            return None;
        }
        let current = self
            .recent
            .back()
            .filter(|(t, _)| now.saturating_duration_since(*t) <= RECENT)
            .map(|(_, d)| *d)?;
        Some(current.saturating_sub(self.base()?))
    }
}

/// What the app tells the probe, and what it finds.
#[derive(Default)]
struct Shared {
    /// Where to ask, best first: the server of the fastest download, then the gateways and DNS
    /// servers. The first that answers is used.
    targets: Vec<SocketAddr>,
    route: mdm_engine::Route,
    /// Samples not taken yet: (when, target, round trip; None: lost).
    found: Vec<(Instant, SocketAddr, Option<Duration>)>,
    running: bool,
    /// The probe should be asking (downloads run, the switch is on).
    wanted: bool,
}

/// The probe, running on the app's Tokio runtime while wanted.
#[derive(Clone, Default)]
pub struct Prober {
    shared: Arc<Mutex<Shared>>,
}

impl Prober {
    /// Ask `targets` (best first) through `route` from now on; an empty list stops it.
    pub fn want(
        &self,
        targets: Vec<SocketAddr>,
        route: &mdm_engine::Route,
        rt: &tokio::runtime::Handle,
    ) {
        let mut s = self.shared.lock().unwrap();
        s.wanted = !targets.is_empty();
        if s.targets != targets {
            s.targets = targets;
        }
        if s.route != *route {
            s.route = route.clone();
        }
        if s.wanted && !s.running {
            s.running = true;
            let shared = self.shared.clone();
            rt.spawn(run(shared));
        }
    }

    /// The samples found since the last call.
    pub fn take(&self) -> Vec<(Instant, SocketAddr, Option<Duration>)> {
        std::mem::take(&mut self.shared.lock().unwrap().found)
    }
}

async fn run(shared: Arc<Mutex<Shared>>) {
    // The target answering now (an index into the list), and how many in a row were lost.
    let mut at = 0usize;
    let mut lost = 0u32;
    let mut tick = tokio::time::interval(EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let (targets, route) = {
            let mut s = shared.lock().unwrap();
            if !s.wanted {
                s.running = false;
                return;
            }
            (s.targets.clone(), s.route.clone())
        };
        if targets.is_empty() {
            continue;
        }
        if at >= targets.len() {
            at = 0;
        }
        let addr = targets[at];
        let rtt = handshake(&route, addr).await;
        if rtt.is_some() {
            lost = 0;
        } else {
            lost += 1;
            // Three lost in a row: the next target (a gateway that drops handshakes).
            if lost >= 3 {
                lost = 0;
                at += 1;
            }
        }
        let mut s = shared.lock().unwrap();
        s.found.push((Instant::now(), addr, rtt));
        // A list nobody takes (the app's window gone): only the last few.
        let n = s.found.len();
        if n > 64 {
            s.found.drain(..n - 64);
        }
    }
}

/// One handshake to `addr`: its round trip, None when it fails or takes too long. Closed with a
/// reset at once, so nothing waits in TIME_WAIT. A refusal (the port closed) is a round trip too
/// on Linux and macOS; Windows tries a refused port again before it says so, so there it isn't.
pub async fn handshake(route: &mdm_engine::Route, addr: SocketAddr) -> Option<Duration> {
    let t = Instant::now();
    match tokio::time::timeout(TIMEOUT, mdm_engine::net::tcp_connect(route, addr)).await {
        Ok(Ok(stream)) => {
            let rtt = t.elapsed();
            #[allow(deprecated)]
            let _ = stream.set_linger(Some(Duration::ZERO));
            drop(stream);
            Some(rtt)
        }
        Ok(Err(e)) if !cfg!(windows) && e.kind() == std::io::ErrorKind::ConnectionRefused => {
            Some(t.elapsed())
        }
        _ => None,
    }
}

/// Every target's delay, and which one speaks for the line now.
#[derive(Default)]
pub struct Delays {
    by: HashMap<SocketAddr, Delay>,
    /// The target of the last good sample.
    pub current: Option<SocketAddr>,
}

impl Delays {
    pub fn push(&mut self, now: Instant, addr: SocketAddr, rtt: Option<Duration>) {
        if let Some(rtt) = rtt {
            self.by.entry(addr).or_default().push(now, rtt);
            self.current = Some(addr);
        }
    }

    /// The download's own measure of its server's round trip (`Server::rtt`).
    pub fn hint(&mut self, addr: SocketAddr, rtt: Duration) {
        let d = self.by.entry(addr).or_default();
        d.hint = Some(d.hint.map_or(rtt, |h| h.min(rtt)));
    }

    /// The queueing delay now, as the current target sees it.
    pub fn queue(&self, now: Instant) -> Option<Duration> {
        self.by.get(&self.current?)?.queue(now)
    }

    /// Forget targets not asked for a while (servers of downloads long finished).
    pub fn prune(&mut self, keep: &[SocketAddr]) {
        if self.by.len() > 16 {
            self.by.retain(|a, _| keep.contains(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_queue_is_what_the_latest_round_trip_takes_above_the_base() {
        let t = Instant::now();
        let mut d = Delay::default();
        assert_eq!(d.queue(t), None);
        for (at, rtt) in [(0, 20), (2000, 22), (2500, 21)] {
            d.push(t + ms(at), ms(rtt));
        }
        assert_eq!(d.base(), Some(ms(20)));
        assert_eq!(d.queue(t + ms(2600)), Some(ms(1)), "the latest, 21 ms");
        // A queue builds: the samples rise, and the latest says how far.
        let later = t + ms(10_000);
        for (k, rtt) in [180, 175, 190].into_iter().enumerate() {
            d.push(later + ms(500 * k as u64), ms(rtt));
        }
        assert_eq!(d.queue(later + ms(1000)), Some(ms(170)));
        // The download's own connection opened quicker: the base follows it.
        d.hint = Some(ms(12));
        assert_eq!(d.base(), Some(ms(12)));
        // Nothing recent: no measure.
        assert_eq!(d.queue(later + ms(10_000)), None);
    }

    #[test]
    fn the_base_forgets_after_ten_minutes() {
        let t = Instant::now();
        let mut d = Delay::default();
        d.push(t, ms(5));
        for k in 1..=25u64 {
            d.push(t + Duration::from_secs(30 * k), ms(40));
        }
        assert_eq!(
            d.base(),
            Some(ms(40)),
            "a route that changed is learned again"
        );
    }

    #[test]
    fn delays_follow_the_target_that_answers() {
        let t = Instant::now();
        let a: SocketAddr = "192.0.2.1:443".parse().unwrap();
        let b: SocketAddr = "192.0.2.2:53".parse().unwrap();
        let mut ds = Delays::default();
        for k in 0..3 {
            ds.push(t + ms(500 * k), a, Some(ms(30)));
        }
        ds.push(t + ms(1500), b, None);
        assert_eq!(ds.current, Some(a), "a lost sample changes nothing");
        assert_eq!(ds.queue(t + ms(1600)), Some(ms(0)));
        ds.hint(a, ms(25));
        assert_eq!(
            ds.queue(t + ms(1600)),
            Some(ms(5)),
            "the base follows the hint"
        );
    }

    /// A real handshake on this computer: a listening port answers within a few ms; a port
    /// nobody listens on is refused (a round trip on Linux and macOS, nothing on Windows).
    #[tokio::test]
    async fn handshakes_time_a_listener() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let route = mdm_engine::Route::Any;
        let rtt = handshake(&route, addr).await.expect("answered");
        assert!(rtt < ms(500), "{rtt:?}");
        drop(listener);
        let refused = handshake(&route, addr).await;
        assert_eq!(refused.is_some(), !cfg!(windows), "{refused:?}");
    }
}
