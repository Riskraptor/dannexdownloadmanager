//! "Leave room for other apps": a delay-based controller of DDM's total speed, in LEDBAT's
//! spirit (RFC 6817). The probe (`probe.rs`) measures the round trip to the server DDM
//! downloads from; what it takes above its quickest is the time packets wait in queues on the
//! way, which grows as the line fills. While that queueing delay is under a target, DDM takes
//! everything (no limit at all). Above it, someone else needs the line (a call, a stream, a
//! page): DDM lowers its total speed, more the further over the target; as the delay falls, it
//! raises it again, and lets go entirely once the limit no longer holds anything back.
//!
//! Two guards keep it from costing speed for nothing: it acts only while DDM moves data, and a
//! delay that doesn't fall when DDM has backed far off isn't DDM's to fix (an upload filling
//! the line's other direction, a slow Wi-Fi): it lets go and stays out for a minute.
//!
//! Pure: the time comes with each update, so the tests run it against a simulated line.

use std::time::{Duration, Instant};

/// The queueing delay DDM keeps to while someone is at the computer (a video call stays
/// fluid), and while nobody is (a stream buffers; DDM takes more).
pub const TARGET_ACTIVE: Duration = Duration::from_millis(50);
pub const TARGET_AWAY: Duration = Duration::from_millis(120);
/// The least DDM keeps moving while it yields, bytes/s.
const FLOOR: f64 = 48.0 * 1024.0;
/// DDM moves less than this: it isn't what fills the line.
const ACTIVE: f64 = 64.0 * 1024.0;
/// Over the target this long before acting (a single burst of delay isn't a queue).
const ENGAGE_AFTER: Duration = Duration::from_millis(1500);
/// Calm (under half the target) this long, the limit holding nothing back: let go.
const RELEASE_AFTER: Duration = Duration::from_secs(4);
/// Backed far off this long without the delay falling: not DDM's queue.
const NOT_OURS_AFTER: Duration = Duration::from_secs(10);
const COOL_DOWN: Duration = Duration::from_secs(60);
/// No delay measured this long: DDM eases off its limit (no evidence, no holding back).
const NO_SAMPLE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Free,
    Holding {
        limit: f64,
        since: Instant,
        start_rate: f64,
        start_q: Duration,
        calm_since: Option<Instant>,
    },
    Cooling {
        until: Instant,
    },
}

/// What one update knows.
#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub now: Instant,
    /// The queueing delay now (None: no fresh measurement).
    pub queue: Option<Duration>,
    /// DDM's total speed now, bytes/s.
    pub throughput: f64,
    pub target: Duration,
    /// The best total speed this line has given (bytes/s), when known: the floor is a part of
    /// it, and a limit far above it holds nothing.
    pub line_best: Option<f64>,
}

/// Why DDM holds back, for the windows that say so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Yielding {
    pub limit: u64,
    pub queue: Duration,
}

#[derive(Clone, Debug)]
pub struct Controller {
    state: State,
    over_since: Option<Instant>,
    last: Option<Instant>,
    last_sample: Option<Instant>,
    last_queue: Option<Duration>,
    /// The delay falls quickly already (a queue draining after a cut): the limit holds still
    /// instead of cutting again, which would drain the line too.
    falling: bool,
}

impl Default for Controller {
    fn default() -> Self {
        Controller {
            state: State::Free,
            over_since: None,
            last: None,
            last_sample: None,
            last_queue: None,
            falling: false,
        }
    }
}

impl Controller {
    /// The limit for DDM's total speed after this update (None: no limit).
    pub fn update(&mut self, i: Input) -> Option<u64> {
        let dt = self
            .last
            .map_or(0.0, |l| i.now.saturating_duration_since(l).as_secs_f64())
            .min(1.0);
        self.last = Some(i.now);
        if let Some(q) = i.queue {
            // Falling by more than 50 ms a second since the last measurement.
            self.falling = match (self.last_sample, self.last_queue) {
                (Some(t), Some(before)) => {
                    let span = i.now.saturating_duration_since(t).as_secs_f64();
                    span > 0.0 && (before.as_secs_f64() - q.as_secs_f64()) / span > 0.05
                }
                _ => false,
            };
            self.last_sample = Some(i.now);
            self.last_queue = Some(q);
        }
        let fresh = self
            .last_sample
            .is_some_and(|t| i.now.saturating_duration_since(t) < NO_SAMPLE);
        let target = i.target.as_secs_f64().max(0.005);
        let floor = FLOOR.max(i.line_best.unwrap_or(0.0) * 0.05);
        match self.state {
            State::Cooling { until } => {
                if i.now >= until {
                    self.state = State::Free;
                }
                None
            }
            State::Free => {
                let over = i
                    .queue
                    .is_some_and(|q| q.as_secs_f64() > target && i.throughput >= ACTIVE);
                if !over {
                    if i.queue.is_some() {
                        self.over_since = None;
                    }
                    return None;
                }
                let since = *self.over_since.get_or_insert(i.now);
                if i.now.saturating_duration_since(since) < ENGAGE_AFTER {
                    return None;
                }
                let q = i.queue.unwrap_or_default();
                // Down from what DDM takes now, more the further over, to three quarters at
                // most: the queue drains at a quarter of the line meanwhile (the delay falling,
                // the limit holds still), and a download filling a deep buffer as it starts keeps
                // 96 % of the line over its first seconds (85 % when cut to half: `sim`).
                let cut = (1.0 - 0.5 * (q.as_secs_f64() - target) / target).clamp(0.75, 0.9);
                let limit = (i.throughput * cut).max(floor);
                self.over_since = None;
                self.state = State::Holding {
                    limit,
                    since: i.now,
                    start_rate: i.throughput,
                    start_q: q,
                    calm_since: None,
                };
                Some(limit as u64)
            }
            State::Holding {
                mut limit,
                since,
                start_rate,
                start_q,
                mut calm_since,
            } => {
                let q = if fresh { self.last_queue } else { None };
                match q {
                    Some(q) => {
                        let off = ((target - q.as_secs_f64()) / target).clamp(-1.5, 1.0);
                        // Multiplicative both ways, per second: at twice the target ×0.82 of
                        // what DDM gets now (never of a limit above it: that cut nothing), at
                        // no delay ×1.22; near the target almost still. Over the target while
                        // the queue drains already: held. Gentle on purpose: alone on a line
                        // with a deep buffer, the queue stays near the target and the line full
                        // (measured, `sim`: 100 % of the line, the call's delay 37 ms).
                        if off < 0.0 {
                            if !self.falling {
                                limit = limit.min(i.throughput.max(floor)) * (0.2 * off * dt).exp();
                            }
                        } else {
                            limit *= (0.2 * off * dt).exp();
                        }
                        if q.as_secs_f64() < target / 2.0 {
                            calm_since.get_or_insert(i.now);
                        } else {
                            calm_since = None;
                        }
                    }
                    // Nothing measured lately: ease off the limit.
                    None => {
                        limit *= (0.5 * dt).exp();
                        calm_since.get_or_insert(i.now);
                    }
                }
                limit = limit.max(floor);
                let calm =
                    calm_since.is_some_and(|c| i.now.saturating_duration_since(c) >= RELEASE_AFTER);
                let not_binding = limit >= i.throughput * 1.3;
                let above_line = i.line_best.is_some_and(|b| limit > b * 1.5);
                if (calm && not_binding) || above_line {
                    self.state = State::Free;
                    return None;
                }
                // Backed far off and the delay hasn't moved: someone else's queue.
                if i.now.saturating_duration_since(since) >= NOT_OURS_AFTER
                    && limit <= start_rate * 0.35
                    && q.is_some_and(|q| q.as_secs_f64() >= start_q.as_secs_f64() * 0.8)
                {
                    self.state = State::Cooling {
                        until: i.now + COOL_DOWN,
                    };
                    return None;
                }
                self.state = State::Holding {
                    limit,
                    since,
                    start_rate,
                    start_q,
                    calm_since,
                };
                Some(limit as u64)
            }
        }
    }

    /// The limit in force and the delay that set it, while DDM yields.
    pub fn yielding(&self) -> Option<Yielding> {
        match self.state {
            State::Holding { limit, .. } => Some(Yielding {
                limit: limit as u64,
                queue: self.last_queue.unwrap_or_default(),
            }),
            _ => None,
        }
    }

    /// Off ("Leave room for other apps" unticked, nothing running): forgets everything.
    pub fn reset(&mut self) {
        *self = Controller::default();
    }
}

/// The lower of two limits (None: no limit).
pub fn lower(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
pub(crate) mod sim {
    //! A line with a bottleneck and its buffer, as a fluid: DDM's flows fill whatever room the
    //! line has (TCP), up to DDM's limit; another app sends `other` bytes/s; what doesn't fit
    //! waits in the buffer, and the delay is what waits divided by the line's speed.

    pub struct Line {
        /// Bytes/s.
        pub rate: f64,
        /// The buffer, bytes.
        pub buffer: f64,
        pub queued: f64,
    }

    impl Line {
        /// One step of `dt` seconds: DDM wants `limit` (None: all it can), the other app
        /// `other`. Returns (DDM's bytes/s, the other app's, the queueing delay in s).
        pub fn step(&mut self, dt: f64, limit: Option<f64>, other: f64) -> (f64, f64, f64) {
            // TCP fills the line and then the buffer: unlimited, DDM offers more than fits.
            let ddm_offer = limit.unwrap_or(self.rate * 1.5);
            let offered = ddm_offer + other;
            let delivered = self.rate.min(offered + self.queued / dt);
            self.queued = (self.queued + (offered - self.rate) * dt).clamp(0.0, self.buffer);
            // The line's speed shared as offered (the other app gets its part while it fits).
            let ddm = if offered > 0.0 {
                delivered * ddm_offer / offered
            } else {
                0.0
            };
            (ddm, delivered - ddm, self.queued / self.rate)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sim::Line;
    use super::*;

    const MB: f64 = 1024.0 * 1024.0;

    /// Run the controller against a line for `secs`, the other app sending `other(t)`; returns
    /// per step (t, DDM's speed, the other app's, delay) and the controller.
    fn run(
        line: &mut Line,
        c: &mut Controller,
        t0: f64,
        secs: f64,
        other: impl Fn(f64) -> f64,
        noise: impl Fn(u64) -> f64,
    ) -> Vec<(f64, f64, f64, f64)> {
        let start = Instant::now();
        let dt = 0.05;
        let mut out = Vec::new();
        let mut limit = None;
        let mut speed = 0.0;
        let first = (t0 / dt) as u64;
        let steps = (secs / dt) as u64;
        for n in first..first + steps {
            let t = n as f64 * dt;
            let (ddm, oth, q) = line.step(dt, limit.map(|l: u64| l as f64), other(t));
            speed += (ddm - speed) * 0.2;
            // A probe every 0.5 s, with its noise.
            let queue = n
                .is_multiple_of(10)
                .then(|| Duration::from_secs_f64((q + noise(n)).max(0.0)));
            limit = c.update(Input {
                now: start + Duration::from_secs_f64(t),
                queue,
                throughput: speed,
                target: TARGET_ACTIVE,
                line_best: Some(line.rate),
            });
            out.push((t, ddm, oth, q));
        }
        out
    }

    fn mean(v: &[(f64, f64, f64, f64)], f: impl Fn(&(f64, f64, f64, f64)) -> f64) -> f64 {
        v.iter().map(&f).sum::<f64>() / v.len() as f64
    }

    /// The measurements this design stands on: alone on a line with a deep buffer, DDM keeps
    /// the line full; when a call starts, the delay falls back near the target within seconds
    /// and the call gets its speed; when it ends, DDM takes the line back.
    #[test]
    fn yields_to_a_call_and_takes_the_line_back() {
        // 4 MB/s, a 1 s buffer (bufferbloat), 20 ms round trip.
        let mut line = Line {
            rate: 4.0 * MB,
            buffer: 4.0 * MB,
            queued: 0.0,
        };
        let mut c = Controller::default();
        let call = 0.4 * MB;
        // 0-30 s alone, 30-90 s a call, 90-120 s alone again.
        let other = |t: f64| if (30.0..90.0).contains(&t) { call } else { 0.0 };
        let v = run(&mut line, &mut c, 0.0, 120.0, other, |_| 0.0);
        let part = |a: f64, b: f64| -> Vec<_> {
            v.iter()
                .copied()
                .filter(|s| s.0 >= a && s.0 < b)
                .collect::<Vec<_>>()
        };
        let alone = part(10.0, 30.0);
        let during = part(40.0, 90.0);
        let after = part(105.0, 120.0);
        let ddm_alone = mean(&alone, |s| s.1) / line.rate;
        let ddm_after = mean(&after, |s| s.1) / line.rate;
        let call_got = mean(&during, |s| s.2) / call;
        let delay_during = mean(&during, |s| s.3);
        let worst_during = during.iter().map(|s| s.3).fold(0.0, f64::max);
        eprintln!(
            "alone {:.1}% of the line, during the call: call got {:.1}%, delay {:.0} ms (worst \
             {:.0} ms), after {:.1}%",
            ddm_alone * 100.0,
            call_got * 100.0,
            delay_during * 1000.0,
            worst_during * 1000.0,
            ddm_after * 100.0
        );
        assert!(
            ddm_alone > 0.95,
            "alone, DDM keeps the line: {ddm_alone:.3}"
        );
        assert!(call_got > 0.97, "the call gets its speed: {call_got:.3}");
        assert!(
            delay_during < 0.08,
            "the delay stays near the target: {delay_during:.3} s"
        );
        assert!(ddm_after > 0.95, "DDM takes the line back: {ddm_after:.3}");
    }

    /// A line whose buffer never holds the target's worth: the delay never rises, DDM is never
    /// limited.
    #[test]
    fn a_shallow_buffer_never_costs_speed() {
        let mut line = Line {
            rate: 2.0 * MB,
            buffer: 2.0 * MB * 0.03,
            queued: 0.0,
        };
        let mut c = Controller::default();
        let v = run(&mut line, &mut c, 0.0, 60.0, |_| 0.0, |_| 0.0);
        assert!(v.iter().all(|s| s.3 < 0.05));
        assert!(c.yielding().is_none());
        let ddm = mean(&v[100..], |s| s.1) / line.rate;
        assert!(ddm > 0.99, "{ddm}");
    }

    /// Wi-Fi's jitter (±15 ms, a spike now and then) isn't a queue: no limit.
    #[test]
    fn jitter_alone_is_not_a_queue() {
        let mut line = Line {
            rate: 2.0 * MB,
            buffer: 2.0 * MB * 0.02,
            queued: 0.0,
        };
        let mut c = Controller::default();
        // A sample's noise: up to 30 ms, a 120 ms spike every 37th.
        let noise = |n: u64| {
            if (n / 10).is_multiple_of(37) {
                0.12
            } else {
                ((n * 7919) % 31) as f64 / 1000.0
            }
        };
        let v = run(&mut line, &mut c, 0.0, 120.0, |_| 0.0, noise);
        let ddm = mean(&v[100..], |s| s.1) / line.rate;
        assert!(ddm > 0.98, "{ddm}");
    }

    /// A delay DDM can't lower (another app's upload fills the line's other direction): DDM
    /// backs off, sees nothing change, and lets go for a minute.
    #[test]
    fn a_delay_that_is_not_ours_is_let_go() {
        let start = Instant::now();
        let mut c = Controller::default();
        let mut limited_at_end = None;
        for k in 0..400 {
            let now = start + Duration::from_millis(k * 100);
            limited_at_end = c.update(Input {
                now,
                queue: Some(Duration::from_millis(200)),
                throughput: 3.0 * MB,
                target: TARGET_ACTIVE,
                line_best: Some(4.0 * MB),
            });
        }
        assert_eq!(limited_at_end, None, "let go after seeing nothing change");
        // And not caught again within the minute.
        let later = start + Duration::from_secs(45);
        assert_eq!(
            c.update(Input {
                now: later,
                queue: Some(Duration::from_millis(200)),
                throughput: 3.0 * MB,
                target: TARGET_ACTIVE,
                line_best: Some(4.0 * MB),
            }),
            None
        );
    }

    #[test]
    fn idle_or_slow_ddm_never_engages_and_missing_samples_let_go() {
        let start = Instant::now();
        let mut c = Controller::default();
        for k in 0..100 {
            let r = c.update(Input {
                now: start + Duration::from_millis(k * 100),
                queue: Some(Duration::from_millis(300)),
                throughput: 10.0 * 1024.0,
                target: TARGET_ACTIVE,
                line_best: None,
            });
            assert_eq!(r, None, "DDM barely moves: not its queue");
        }
        let mut c = Controller::default();
        let mut limit = None;
        for k in 0..30 {
            limit = c.update(Input {
                now: start + Duration::from_millis(k * 100),
                queue: Some(Duration::from_millis(150)),
                throughput: MB,
                target: TARGET_ACTIVE,
                line_best: None,
            });
        }
        assert!(limit.is_some(), "engaged");
        for k in 30..200 {
            limit = c.update(Input {
                now: start + Duration::from_millis(k * 100),
                queue: None,
                throughput: MB * 0.5,
                target: TARGET_ACTIVE,
                line_best: None,
            });
        }
        assert_eq!(limit, None, "without measurements the limit goes");
        assert_eq!(lower(Some(5), Some(3)), Some(3));
        assert_eq!(lower(None, Some(3)), Some(3));
        assert_eq!(lower(None, None), None);
    }
}
