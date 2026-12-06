//! Update now's job: the release file downloaded and checked (mdm-tools), then put in place on
//! a thread of its own, through its phases; Cancel stops it until the point of no return.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use mdm_tools::update::{Install, Progress};

use super::apply::apply;
#[cfg(test)]
use super::apply::no_return;
use super::{Failure, Next, Phase, folder};

struct State {
    phase: Phase,
    /// Cancel asked for: the job stops at its next look.
    stop: bool,
}

pub(super) struct Shared {
    state: Mutex<State>,
    /// The download's try (1 for the first).
    attempt: AtomicU32,
    result: Mutex<Option<Result<Next, Failure>>>,
}

impl Shared {
    /// Move on to `phase`, unless Cancel came first (then false: the job stops).
    pub(super) fn enter(&self, phase: Phase) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.stop {
            return false;
        }
        if s.phase != phase {
            tracing::info!("update: phase {phase:?}");
        }
        s.phase = phase;
        true
    }

    /// Cancel, while the phase allows it: true when it will stop.
    fn cancel(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.phase.cancellable() {
            s.stop = true;
        }
        s.stop
    }

    pub(super) fn stopped(&self) -> bool {
        self.state.lock().unwrap().stop
    }

    pub(super) fn phase(&self) -> Phase {
        self.state.lock().unwrap().phase
    }
}

/// A release file on its way: its progress and phase, then the checked file put in place
/// ([`apply`]), or why not. Dropped (Cancel, the window closed), it stops while it still can.
pub struct Job {
    pub progress: Arc<Progress>,
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Job {
    fn drop(&mut self) {
        // Past the point of no return the thread finishes (or puts the old files back) by
        // itself; only its result goes unread.
        if self.shared.cancel() {
            self.task.abort();
        }
    }
}

impl Job {
    pub fn start(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        install: Install,
        assets: Vec<(String, String)>,
        name: String,
    ) -> Job {
        let progress = Arc::new(Progress::default());
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                phase: Phase::Downloading,
                stop: false,
            }),
            attempt: AtomicU32::new(1),
            result: Mutex::new(None),
        });
        let (p, sh, ctx) = (progress.clone(), shared.clone(), ctx.clone());
        let net = crate::settings::own_net();
        tracing::info!("update: Update now ({install:?}, {name})");
        let task = rt.spawn(async move {
            let res = run(&sh, &p, install, &assets, &name, &net).await;
            match &res {
                Ok(next) => tracing::info!("update: in place, next {next:?}"),
                Err(f) => tracing::warn!("update: not installed: {f:?}"),
            }
            *sh.result.lock().unwrap() = Some(res);
            ctx.request_repaint();
        });
        Job {
            progress,
            shared,
            task,
        }
    }

    /// The update put in place (what follows), or why not, once it ended.
    pub fn result(&self) -> Option<Result<Next, Failure>> {
        self.shared.result.lock().unwrap().take()
    }

    pub fn phase(&self) -> Phase {
        self.shared.phase()
    }

    /// The download's try, 1 for the first.
    pub fn attempt(&self) -> u32 {
        self.shared.attempt.load(Ordering::Relaxed)
    }

    /// Stop the update, when it still can be stopped: true when it stops.
    pub fn cancel(&self) -> bool {
        let stops = self.shared.cancel();
        if stops {
            self.task.abort();
        }
        stops
    }
}

async fn run(
    shared: &Arc<Shared>,
    progress: &Arc<Progress>,
    install: Install,
    assets: &[(String, String)],
    name: &str,
    net: &mdm_engine::Options,
) -> Result<Next, Failure> {
    let dir = folder().ok_or_else(|| Failure::Other("no data folder".into()))?;
    let file = download(shared, progress, assets, name, &dir, net).await?;
    if !shared.enter(Phase::Preparing) {
        return Err(Failure::Cancelled);
    }
    let sh = shared.clone();
    crate::launch::blocking_here(move || apply(install, &file, &sh))
        .await
        .map_err(|e| Failure::Other(e.to_string()))?
}

/// The release file, downloaded and checked (`mdm_tools::update::fetch_with`: DDM's engine,
/// several connections, a try cut off by the network tried again, resuming, a try that goes
/// quiet too), each try shown in the window.
async fn download(
    shared: &Shared,
    progress: &Progress,
    assets: &[(String, String)],
    name: &str,
    dir: &Path,
    net: &mdm_engine::Options,
) -> Result<PathBuf, Failure> {
    use mdm_tools::update::Try;
    let on = |t: Try| match t {
        Try::Starting(n) => {
            shared.attempt.store(n, Ordering::Relaxed);
            shared.enter(Phase::Downloading);
        }
        Try::Waiting(n, wait) => {
            tracing::warn!(
                "update: download try {n} cut off; again in {} s",
                wait.as_secs()
            );
            shared.attempt.store(n + 1, Ordering::Relaxed);
            shared.enter(Phase::Retrying);
        }
    };
    mdm_tools::update::fetch_with(assets, name, dir, net, progress, &on)
        .await
        .map_err(|e| Failure::from_tools(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cancel stops the update until the new files start going in; from there it can't, and
    /// the window says so. A Cancel that came first keeps it from going in at all.
    #[test]
    fn cancel_works_until_the_point_of_no_return() {
        let shared = || Shared {
            state: Mutex::new(State {
                phase: Phase::Downloading,
                stop: false,
            }),
            attempt: AtomicU32::new(1),
            result: Mutex::new(None),
        };
        for phase in [Phase::Downloading, Phase::Retrying, Phase::Preparing] {
            let sh = shared();
            assert!(sh.enter(phase));
            assert!(sh.cancel(), "{phase:?}");
            assert!(sh.stopped());
            // Nothing goes in after it.
            assert!(!sh.enter(Phase::Replacing));
            assert!(no_return(&sh, Phase::Replacing).is_err());
        }
        for phase in [Phase::Authorizing, Phase::Replacing] {
            let sh = shared();
            assert!(sh.enter(phase));
            assert!(!sh.cancel(), "{phase:?}");
            assert!(!sh.stopped());
            assert!(!phase.cancellable());
        }
    }
}
