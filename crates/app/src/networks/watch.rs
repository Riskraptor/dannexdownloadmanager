//! The computer's adapters, watched by a thread of its own: read again at once when the system
//! says something changed (Windows), and every two seconds. Nobody asking (the feature off, its
//! page closed), it sleeps.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

use super::{Adapter, Kind};

/// How often the adapters are read (a few milliseconds each time).
const EVERY: Duration = Duration::from_secs(2);
/// After the system's word of a change: an adapter coming up changes several things in a row.
const SETTLE: Duration = Duration::from_millis(200);
/// Nobody asked for this long: nothing is read until somebody does.
const IDLE: Duration = Duration::from_secs(10);
/// The clock jumped by this much between two looks: the computer slept.
const SLEPT: Duration = Duration::from_secs(10);

/// What the last look saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The adapters were read: an empty list is the system's answer.
    pub read: bool,
    pub all: Vec<Adapter>,
    /// The ids of those the system doesn't hold a connection to (`mdm_engine::net::holds`).
    pub not_held: Vec<String>,
    /// Networks seen since DDM started that are not there now: (id, kind, the system's name).
    pub away: Vec<(String, Kind, String)>,
    /// Windows' policy keeps the computer to one connection.
    pub policy: bool,
}

#[derive(Default)]
struct State {
    found: Arc<Found>,
    ctx: Option<egui::Context>,
    asked: Option<Instant>,
    /// Look now.
    ring: bool,
    running: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();
static WAKES: AtomicU64 = AtomicU64::new(0);

/// What was seen last; the watch is started by the first who asks, who waits for its first look
/// (a few milliseconds; half a second at most). The window is drawn again when that changes.
pub fn found(ctx: Option<&egui::Context>) -> Arc<Found> {
    let mut lock = STATE.lock().unwrap();
    let s = lock.get_or_insert_with(State::default);
    if s.asked.is_none_or(|at| at.elapsed() >= IDLE) {
        s.ring = true;
        BELL.notify_all();
    }
    s.asked = Some(Instant::now());
    if let (None, Some(ctx)) = (&s.ctx, ctx) {
        s.ctx = Some(ctx.clone());
    }
    if !s.running {
        s.running = true;
        drop(lock);
        crate::launch::spawn_else("ddm-networks", watch, || {
            if let Some(s) = &mut *STATE.lock().unwrap() {
                s.running = false;
            }
        });
        lock = STATE.lock().unwrap();
        let until = Instant::now() + Duration::from_millis(500);
        while lock.as_ref().is_some_and(|s| !s.found.read && s.running) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            lock = BELL.wait_timeout(lock, left).unwrap().0;
        }
    }
    let s = lock.as_ref().expect("set above");
    s.found.clone()
}

/// The adapters are looked at now rather than in a moment (the system's word of a change).
#[cfg(windows)]
fn look_again() {
    if let Some(s) = &mut *STATE.lock().unwrap() {
        s.ring = true;
        BELL.notify_all();
    }
}

/// Goes up each time the computer woke from sleep.
pub fn wakes() -> u64 {
    WAKES.load(Ordering::Relaxed)
}

/// One look, for a run without a watch (the command line).
pub fn once() -> Found {
    look(&Found::default())
}

fn watch() {
    #[cfg(windows)]
    crate::win32::on_network_change(look_again);
    let mut last = SystemTime::now();
    let mut before = Arc::new(Found::default());
    loop {
        let now = SystemTime::now();
        let gap = now.duration_since(last).unwrap_or_default();
        last = now;
        if gap > EVERY + SLEPT {
            WAKES.fetch_add(1, Ordering::Relaxed);
        }
        let found = look(&before);
        let mut lock = STATE.lock().unwrap();
        let Some(s) = lock.as_mut() else { return };
        if *before != found {
            tracing::info!("networks: {}", said(&found));
            before = Arc::new(found);
            s.found = before.clone();
            BELL.notify_all();
            if let Some(ctx) = &s.ctx {
                ctx.request_repaint();
            }
        }
        // Until something happens, or it is time.
        let idle = |s: &State| s.asked.is_none_or(|at| at.elapsed() >= IDLE);
        let until = Instant::now() + EVERY;
        loop {
            let s = lock.as_mut().expect("never taken away");
            if std::mem::take(&mut s.ring) {
                drop(lock);
                std::thread::sleep(SETTLE);
                break;
            }
            let left = until.saturating_duration_since(Instant::now());
            if idle(s) {
                lock = BELL.wait(lock).unwrap();
                // However long nobody asked is no sleep of the computer's.
                last = SystemTime::now();
            } else if left.is_zero() {
                break;
            } else {
                lock = BELL.wait_timeout(lock, left).unwrap().0;
            }
        }
    }
}

/// For the log: names and kinds, no addresses.
fn said(f: &Found) -> String {
    let one = |a: &Adapter| {
        let main = if a.main { ", main" } else { "" };
        let up = if a.binding().is_some() {
            ""
        } else {
            ", no way out"
        };
        format!("{} ({:?}{main}{up})", a.system, a.kind)
    };
    let all: Vec<String> = f.all.iter().map(one).collect();
    all.join("; ")
}

fn look(before: &Found) -> Found {
    let (all, policy) = adapters();
    let not_held = all.iter().filter(|a| {
        // The tests' networks, on loopback, are there to be bound.
        let b = a.binding().filter(|_| !a.loopback);
        // Asked again only when something about it changed.
        let known = before.all.iter().find(|b| b.id == a.id);
        match b {
            Some(_) if known.is_some_and(|k| k == *a) => before.not_held.contains(&a.id),
            Some(b) => !mdm_engine::net::holds(&b),
            None => false,
        }
    });
    let not_held = not_held.map(|a| a.id.clone()).collect();
    let here = |id: &str| all.iter().any(|a| a.id == id);
    let mut away = before.away.clone();
    for a in before.all.iter().filter(|a| a.binding().is_some()) {
        if !away.iter().any(|(id, ..)| *id == a.id) {
            away.push((a.id.clone(), a.kind, a.system.clone()));
        }
    }
    away.retain(|(id, ..)| !here(id));
    // As many as a computer could have; the latest.
    let extra = away.len().saturating_sub(16);
    away.drain(..extra);
    Found {
        read: true,
        not_held,
        away,
        policy,
        all,
    }
}

/// The adapters, and whether Windows' policy keeps the computer to one connection.
fn adapters() -> (Vec<Adapter>, bool) {
    #[cfg(debug_assertions)]
    if let Some(tests) = test_networks() {
        return (tests, false);
    }
    #[cfg(windows)]
    {
        let mut all = crate::win32::network_adapters();
        // A phone by what it is; a second one of the same kind by its adapter.
        for i in 0..all.len() {
            if all[i].kind == Kind::Phone {
                let id = super::adapter::phone_id(&all[i].what);
                if !all.iter().any(|a| a.id == id) {
                    all[i].id = id;
                }
            }
        }
        // 3: Wi-Fi goes off while a cable is in. 1 (what Windows does by itself too) and 2 only
        // keep it from joining by itself (`Hint::OnlyOne` says it).
        let policy = crate::win32::simultaneous_policy() == Some(3);
        (all, policy)
    }
    #[cfg(not(windows))]
    {
        (crate::unix::network_adapters(), false)
    }
}

/// Debug builds: the networks `MDM_TEST_NETWORKS` names, in place of the computer's own, each on
/// an address of this computer's loopback, where the lab server is too:
/// `Wi-Fi=127.0.0.2,wifi,main;Phone=127.0.0.3,phone,metered`. "@file" reads that from a file
/// each time, so a network taken out of it is a network disconnected.
#[cfg(debug_assertions)]
fn test_networks() -> Option<Vec<Adapter>> {
    let text = std::env::var("MDM_TEST_NETWORKS").ok()?;
    let text = match text.strip_prefix('@') {
        Some(file) => std::fs::read_to_string(file).unwrap_or_default(),
        None => text,
    };
    Some(parse_tests(&text))
}

#[cfg(any(debug_assertions, test))]
pub fn parse_tests(text: &str) -> Vec<Adapter> {
    let one = |line: &str| {
        let (name, rest) = line.trim().split_once('=')?;
        let mut words = rest.split(',').map(str::trim);
        let ip: std::net::Ipv4Addr = words.next()?.parse().ok().filter(|ip| {
            // Nowhere else, whatever is written.
            std::net::Ipv4Addr::is_loopback(ip)
        })?;
        let mut a = Adapter {
            id: format!("test:{}", name.trim().to_lowercase()),
            system: name.trim().to_owned(),
            v4: vec![(ip, 24)],
            loopback: true,
            ..Adapter::default()
        };
        for w in words {
            match w {
                "wifi" => a.kind = Kind::Wifi,
                "cable" => a.kind = Kind::Cable,
                "phone" => a.kind = Kind::Phone,
                "mobile" => a.kind = Kind::Mobile,
                "vpn" => a.kind = Kind::Vpn,
                "virtual" => a.kind = Kind::Virtual,
                "metered" => a.metered = Some(true),
                "main" => a.main = true,
                // Two that name the same one are on one router's line.
                w => {
                    if let Some(gateway) = w.strip_prefix("router ") {
                        a.gateways = gateway.parse().into_iter().collect();
                    }
                }
            }
        }
        Some(a)
    };
    text.split([';', '\n']).filter_map(one).collect()
}
