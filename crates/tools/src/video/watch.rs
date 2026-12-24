//! The media servers a run's streams come from, checked beside the engine's first connections
//! rather than before them (an ISP's dead YouTube cache, `crate::servers`): a server that
//! answers costs the download nothing; one that doesn't, while an alternative the site lists
//! does, stops the engine's try (nothing came from it) and the run moves its streams as a check
//! before the start would have ([`moved`]).

use std::collections::BTreeSet;
use std::sync::atomic::AtomicU64;

use super::*;
use crate::servers::alive;

/// The servers of `plan`'s streams that have alternatives (`mn`, YouTube's), each once.
fn hosts_of(plan: &crate::streams::Plan) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for s in &plan.streams {
        let Some(host) = s.url.host_str() else {
            continue;
        };
        let alternatives = servers::alternatives_of(&s.url);
        if alternatives.is_empty() || out.iter().any(|(h, _)| h == host) {
            continue;
        }
        out.push((host.to_owned(), alternatives));
    }
    out
}

/// What the check shares with the run.
struct Shared {
    /// Still watching: the run's engine part hasn't ended. Under its lock the check halts it.
    armed: Mutex<bool>,
    /// The servers found dead (each with an alternative that answers), once halted.
    gone: Mutex<Vec<String>>,
    /// The engine's try is to end (the run's report says stopped).
    halt: AtomicBool,
    /// Bytes the engine has received: a server that sent some answers, whatever a check says.
    got: AtomicU64,
}

/// A check of a plan's servers running beside its download.
pub(super) struct Watch {
    shared: Arc<Shared>,
}

impl Watch {
    /// Check `plan`'s servers (but `dead`, already known) on a thread of its own; a dead one
    /// with a live alternative halts the engine's try (`current`). None: nothing to check.
    pub(super) fn start(
        plan: &crate::streams::Plan,
        dead: &BTreeSet<String>,
        current: Arc<crate::streams::Current>,
    ) -> Option<Watch> {
        let hosts: Vec<(String, Vec<String>)> = hosts_of(plan)
            .into_iter()
            .filter(|(h, _)| !dead.contains(h))
            .collect();
        if hosts.is_empty() {
            return None;
        }
        let shared = Arc::new(Shared {
            armed: Mutex::new(true),
            gone: Mutex::default(),
            halt: AtomicBool::new(false),
            got: AtomicU64::new(0),
        });
        let s = shared.clone();
        std::thread::Builder::new()
            .name("ddm-video-servers".into())
            .spawn(move || {
                let t = Instant::now();
                let gone = check(&hosts);
                tracing::info!(
                    "start time: video: {} media server(s) checked beside the download in {} ms{}",
                    hosts.len(),
                    t.elapsed().as_millis(),
                    if gone.is_empty() {
                        String::new()
                    } else {
                        format!(", {} unreachable", gone.len())
                    }
                );
                if gone.is_empty() {
                    return;
                }
                let armed = s.armed.lock().unwrap_or_else(|e| e.into_inner());
                // Ended already, or bytes came (the server answers after all): nothing to do.
                if !*armed || s.got.load(Ordering::Acquire) > 0 {
                    return;
                }
                *s.gone.lock().unwrap_or_else(|e| e.into_inner()) = gone;
                s.halt.store(true, Ordering::Release);
                current.cancel();
            })
            .ok()?;
        Some(Watch { shared })
    }

    /// The run's report, its "stopped" also true once the check halts the try.
    pub(super) fn report<'a>(&'a self, inner: &'a dyn crate::streams::Report) -> Watched<'a> {
        Watched {
            inner,
            shared: &self.shared,
        }
    }

    /// The engine's try ended: the servers found dead if the check halted it, else none (and
    /// the check, still running, changes nothing any more).
    pub(super) fn end(self) -> Vec<String> {
        let mut armed = self.shared.armed.lock().unwrap_or_else(|e| e.into_inner());
        *armed = false;
        if self.shared.halt.load(Ordering::Acquire) {
            std::mem::take(&mut *self.shared.gone.lock().unwrap_or_else(|e| e.into_inner()))
        } else {
            Vec::new()
        }
    }
}

/// The dead ones of `hosts` that have an alternative that answers (all checked at once; the
/// alternatives only for a server that doesn't answer).
fn check(hosts: &[(String, Vec<String>)]) -> Vec<String> {
    let down: Vec<&(String, Vec<String>)> = std::thread::scope(|sc| {
        let checks: Vec<_> = hosts
            .iter()
            .map(|h| (h, sc.spawn(|| alive(&h.0))))
            .collect();
        checks
            .into_iter()
            .map(|(h, c)| (h, c.join().unwrap_or(true)))
            .filter(|(_, alive)| !alive)
            .map(|(h, _)| h)
            .collect()
    });
    down.into_iter()
        .filter(|(_, alternatives)| {
            std::thread::scope(|sc| {
                let checks: Vec<_> = alternatives.iter().map(|a| sc.spawn(|| alive(a))).collect();
                checks.into_iter().any(|c| c.join().unwrap_or(false))
            })
        })
        .map(|(h, _)| h.clone())
        .collect()
}

/// A run's report while its servers are checked.
pub(super) struct Watched<'a> {
    inner: &'a dyn crate::streams::Report,
    shared: &'a Shared,
}

impl crate::streams::Report for Watched<'_> {
    fn progress(
        &self,
        downloaded: u64,
        total: Option<u64>,
        exact: bool,
        speed: f64,
        view: crate::streams::View,
    ) {
        self.shared.got.fetch_max(downloaded, Ordering::AcqRel);
        self.inner.progress(downloaded, total, exact, speed, view);
    }

    fn note(&self, text: String) {
        self.inner.note(text);
    }

    fn waits(&self, until: Option<u64>) {
        self.inner.waits(until);
    }

    fn missing(&self, ms: u64) {
        self.inner.missing(ms);
    }

    fn stopped(&self) -> bool {
        self.shared.halt.load(Ordering::Acquire) || self.inner.stopped()
    }
}
