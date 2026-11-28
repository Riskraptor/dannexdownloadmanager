//! The network side end to end: the engine downloading from the lab server, measured as the app
//! measures it, and the findings and the controller acting on what was measured.
//!
//! - "Why is it slow?" fed real situations: a server that holds each answer to 200 KB/s, one
//!   that turns a third connection away, one without ranges; the quick sample asked of the same
//!   server.
//! - "Leave room for other apps" against a line with a deep buffer between the engine and the
//!   lab server (`Line`, a proxy): a call joins and leaves, the controller holds the line's
//!   queueing delay near its target and gives the speed back (`#[ignore]`: 60 s, run for the
//!   measurements with `cargo test -p mdm-app leave_room -- --ignored --nocapture`). Measured
//!   2026-11-28 (4 MB/s, a 0.5 s buffer, a 0.5 MB/s call from 10 s to 20 s): without it the
//!   delay stays at 500 ms; with it, alone 95 % of the line at 62 ms (its start included), the
//!   call at 43 ms with all its speed, then 100 % of the line at 44 ms.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_engine::download::ConnStatus;
use mdm_engine::limiter::Limiter;
use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, LabServer};

use super::diagnose::{Finding, diagnose};
use super::*;

const KB: u64 = 1024;

fn opts(conns: u32) -> Options {
    Options {
        max_connections: conns,
        ..Options::default()
    }
}

fn start(url: &str, dir: &std::path::Path, o: Options) -> Download {
    Download::start(
        Request {
            url: url.parse().unwrap(),
            headers: Default::default(),
            dest: Destination::File(dir.join("file.bin")),
        },
        o,
    )
}

/// The facts as `App::why_facts` gathers them, from the running download's snapshot, its
/// speed over the last `secs`, and the sample's answer beside it.
async fn measure(dl: &Download, url: &str, conns: u32, sample: bool) -> Facts {
    // Let it settle, then its speed over two seconds.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let (t0, b0) = (Instant::now(), dl.snapshot().downloaded);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let snap = dl.snapshot();
    let rate = (snap.downloaded - b0) as f64 / t0.elapsed().as_secs_f64();
    let conns_now: Vec<Conn> = snap
        .connections
        .iter()
        .map(|c| Conn {
            speed: c.speed,
            receiving: matches!(c.status, ConnStatus::Receiving),
        })
        .collect();
    let retired = snap.connections.iter().find_map(|c| match &c.status {
        ConnStatus::Retired { cap, .. } => Some(*cap),
        _ => None,
    });
    let mut s = None;
    if sample {
        let segs: Vec<(u64, u64, u64)> = snap
            .segments
            .iter()
            .map(|g| (g.start, g.cursor, g.end))
            .collect();
        let at = sample::offset(&segs).unwrap_or(1 << 20);
        let before = rate as u64;
        let (t1, b1) = (Instant::now(), dl.snapshot().downloaded);
        let f = sample::sample_for_tests(url, at).await;
        let during = ((dl.snapshot().downloaded - b1) as f64 / t1.elapsed().as_secs_f64()) as u64;
        s = match f {
            sample::Found::Refused => Some(Sample::Refused),
            f => f.speed().map(|extra| Sample::Took {
                extra,
                before,
                during,
            }),
        };
    }
    Facts {
        running: true,
        engine: true,
        rate,
        total: rate,
        conns: conns_now,
        max_conns: conns,
        ceiling: 32,
        server_cap: retired,
        resumable: snap.resumable,
        retries: snap
            .connections
            .iter()
            .filter(|c| matches!(c.status, ConnStatus::Retrying(_) | ConnStatus::Failed(_)))
            .count(),
        sample: s,
        running_for: Duration::from_secs(4),
        ..Facts::default()
    }
}

async fn lab() -> LabServer {
    LabServer::start(Config::default()).await.unwrap()
}

/// The lab server's `rate=200K`: each answer held to 200 KB/s. Two connections get 200 KB/s
/// each; a third (the sample) gets as much without taking from them: the server limits each
/// connection, and more connections is the fix.
#[tokio::test(flavor = "multi_thread")]
async fn why_a_server_that_limits_each_connection() {
    let lab = lab().await;
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/64M?seed=7&rate=200K");
    let dl = start(&url, dir.path(), opts(2));
    let f = measure(&dl, &url, 2, true).await;
    dl.cancel();
    let found = diagnose(&f);
    eprintln!("measured: {f:?}\nfound: {found:?}");
    assert!(
        matches!(
            found[0],
            (
                Finding::PerConnection { conns: 2, .. },
                Some(Fix::Connections(16))
            )
        ),
        "{found:?}"
    );
}

/// `max_conns=2`: the server turns a third connection away (503); the engine retires the
/// extra connections and the sample is refused: the server allows two.
#[tokio::test(flavor = "multi_thread")]
async fn why_a_server_that_allows_two_connections() {
    let lab = lab().await;
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/64M?seed=8&rate=300K&max_conns=2");
    let dl = start(&url, dir.path(), opts(6));
    let f = measure(&dl, &url, 6, true).await;
    dl.cancel();
    let found = diagnose(&f);
    eprintln!("measured: {f:?}\nfound: {found:?}");
    assert!(
        matches!(found[0].0, Finding::ServerConnections(2)),
        "{found:?}"
    );
}

/// `no_range=1`: the whole file over one answer, whatever DDM asks.
#[tokio::test(flavor = "multi_thread")]
async fn why_a_server_without_ranges() {
    let lab = lab().await;
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/64M?seed=9&rate=400K&no_range=1");
    let dl = start(&url, dir.path(), opts(8));
    let f = measure(&dl, &url, 8, false).await;
    dl.cancel();
    let found = diagnose(&f);
    eprintln!("measured: {f:?}\nfound: {found:?}");
    assert_eq!(found[0].0, Finding::OneConnection, "{found:?}");
}

/// A limit for all downloads together (the Speed Limiter's), held by the engine: said first,
/// with its settings as the fix. 100 KB/s: a debug build holds it while the app's other tests
/// run beside it (at 300 KB/s, it once fell under the 70% that makes the limit the cause).
#[tokio::test(flavor = "multi_thread")]
async fn why_the_limit_for_all_downloads() {
    let lab = lab().await;
    let dir = tempfile::tempdir().unwrap();
    let url = lab.url("/gen/64M?seed=10");
    let global = Arc::new(Limiter::new(Some(100 * KB)));
    let dl = start(
        &url,
        dir.path(),
        Options {
            global: Some(global),
            ..opts(4)
        },
    );
    let mut f = measure(&dl, &url, 4, false).await;
    dl.cancel();
    f.all_limit = Some(100 * KB);
    let found = diagnose(&f);
    eprintln!("measured: {f:?}\nfound: {found:?}");
    assert_eq!(
        found[0],
        (Finding::AllLimit(100 * KB), Some(Fix::AllLimitSettings))
    );
}

// ---- "Leave room for other apps" against a line with a deep buffer ---------------------------

/// A line between the engine and the lab server: `rate` bytes/s shared by every connection
/// through it, a buffer that fills when more is offered than it carries (TCP pushes until it is
/// full), and another app's traffic (`other`, a call) taking its part of the line first. The
/// queueing delay is what waits in the buffer over the line's speed.
///
/// What DDM offers the line is what its limit lets TCP send (`limit`, the global limiter's), or
/// half as much again as the line carries without one (TCP pushes until the buffer is full):
/// the buffer fills by what is offered past the line's speed and drains by what isn't. (The
/// proxy's own pacing can't say: this computer's socket buffers between it and the engine hold
/// megabytes a real line doesn't.)
struct Line {
    rate: f64,
    buffer: f64,
    state: Mutex<LineState>,
}

struct LineState {
    other: f64,
    /// The limit DDM's downloads are under now (None: none).
    limit: Option<f64>,
    queued: f64,
    /// Bytes the connections may forward now (refilled at what the call leaves).
    tokens: f64,
}

impl Line {
    fn delay(&self) -> Duration {
        Duration::from_secs_f64(self.state.lock().unwrap().queued / self.rate)
    }

    /// Every 10 ms: the line carries `rate`; what DDM didn't take drains the buffer, what it
    /// pushed past fills it.
    async fn run(self: Arc<Self>) {
        let mut last = tokio::time::Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(10)).await;
            let now = tokio::time::Instant::now();
            let dt = now.duration_since(last).as_secs_f64();
            last = now;
            let mut s = self.state.lock().unwrap();
            let room = (self.rate - s.other).max(0.0);
            let offered = s.limit.unwrap_or(self.rate * 1.5) + s.other;
            s.queued = (s.queued + (offered - self.rate) * dt).clamp(0.0, self.buffer);
            s.tokens = (s.tokens + room * dt).min(room * 0.05);
        }
    }

    async fn take(&self, n: usize) {
        loop {
            {
                let mut s = self.state.lock().unwrap();
                if s.tokens >= n as f64 {
                    s.tokens -= n as f64;
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
}

/// The proxy carrying the engine's connections through the `Line` to the lab server.
async fn proxy(line: Arc<Line>, to: std::net::SocketAddr) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((client, _)) = listener.accept().await else {
                return;
            };
            let line = line.clone();
            tokio::spawn(async move {
                let Ok(server) = tokio::net::TcpStream::connect(to).await else {
                    return;
                };
                let (mut cr, mut cw) = client.into_split();
                let (mut sr, mut sw) = server.into_split();
                tokio::spawn(async move {
                    let _ = tokio::io::copy(&mut cr, &mut sw).await;
                });
                let mut buf = vec![0u8; 8 * 1024];
                while let Ok(n) = sr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    line.take(n).await;
                    if cw.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    addr
}

/// The measurements behind "Leave room for other apps": DDM alone, then with a call on the
/// line, then alone again; with the controller and without it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "30 s: run for the measurements"]
async fn leave_room_yields_to_a_call_and_takes_the_line_back() {
    for controlled in [false, true] {
        let lab = lab().await;
        let line = Arc::new(Line {
            rate: 4.0 * (KB * KB) as f64,
            buffer: 2.0 * (KB * KB) as f64,
            state: Mutex::new(LineState {
                other: 0.0,
                limit: None,
                queued: 0.0,
                tokens: 0.0,
            }),
        });
        tokio::spawn(line.clone().run());
        let via = proxy(line.clone(), lab.addr()).await;
        let dir = tempfile::tempdir().unwrap();
        let global = Arc::new(Limiter::new(None));
        let url = format!("http://{via}/gen/1G?seed=11");
        let dl = start(
            &url,
            dir.path(),
            Options {
                global: Some(global.clone()),
                ..opts(8)
            },
        );
        let mut c = Controller::default();
        let mut delays = Delays::default();
        let addr: std::net::SocketAddr = "192.0.2.1:443".parse().unwrap();
        let t0 = Instant::now();
        let mut last = (Instant::now(), 0u64);
        let mut speed = 0.0;
        let mut phases: [(f64, f64, u32); 3] = [(0.0, 0.0, 0); 3];
        let call = 0.5 * (KB * KB) as f64;
        while t0.elapsed() < Duration::from_secs(30) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let t = t0.elapsed().as_secs_f64();
            line.state.lock().unwrap().other = if (10.0..20.0).contains(&t) { call } else { 0.0 };
            let now = Instant::now();
            let got = dl.snapshot().downloaded;
            let s = (got - last.1) as f64 / now.duration_since(last.0).as_secs_f64();
            last = (now, got);
            speed += (s - speed) * 0.5;
            // The probe: the line's round trip (20 ms) and its queue, twice a second.
            let rtt = Duration::from_millis(20) + line.delay();
            delays.push(now, addr, Some(rtt));
            if controlled {
                let limit = c.update(Input {
                    now,
                    queue: delays.queue(now),
                    throughput: speed,
                    target: TARGET_ACTIVE,
                    line_best: Some(line.rate),
                });
                global.set(limit);
            }
            line.state.lock().unwrap().limit = global.get().map(|l| l as f64);
            // Measured after each phase's first 3 s (the controller's settling).
            let phase = if t < 10.0 {
                0
            } else if t < 20.0 {
                1
            } else {
                2
            };
            if t - (phase as f64 * 10.0) >= 3.0 {
                let p = &mut phases[phase];
                p.0 += s;
                p.1 += line.delay().as_secs_f64();
                p.2 += 1;
            }
        }
        dl.cancel();
        let avg = |p: (f64, f64, u32)| (p.0 / p.2 as f64 / line.rate, p.1 / p.2 as f64 * 1000.0);
        let (alone, call_on, after) = (avg(phases[0]), avg(phases[1]), avg(phases[2]));
        eprintln!(
            "{}: alone {:.0}% of the line, delay {:.0} ms | with a call: DDM {:.0}%, delay {:.0} \
             ms | after: {:.0}%, delay {:.0} ms",
            if controlled {
                "leave room on"
            } else {
                "leave room off"
            },
            alone.0 * 100.0,
            alone.1,
            call_on.0 * 100.0,
            call_on.1,
            after.0 * 100.0,
            after.1
        );
        if controlled {
            assert!(call_on.1 < 120.0, "the call's delay held down: {call_on:?}");
            assert!(
                alone.0 > 0.8 && after.0 > 0.8,
                "DDM keeps the line: {alone:?} {after:?}"
            );
        } else {
            assert!(
                call_on.1 > 300.0,
                "without it the buffer fills: {call_on:?}"
            );
        }
    }
}
