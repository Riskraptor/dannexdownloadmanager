//! The part that reads YouTube's scripts (`mdm_tools::scripts`), got by itself the first time one
//! of its pages needs it and this computer has nothing that can: never at DDM's start, as many
//! people never need it (about 45 MB). A look-up that found nothing without it waits for it and
//! looks again; one that found something goes on, and the next finds more.

use super::*;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

/// Not tried again for this long after a failure: the next look-up then asks for it once more.
const AGAIN_AFTER: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Getting {
    /// How far the download is, while there is one.
    progress: Option<Arc<Progress>>,
    /// When it last failed, and why, in words.
    failed: Option<(Instant, String)>,
}

static STATE: LazyLock<Mutex<Getting>> = LazyLock::new(Default::default);
/// One at a time: whoever else wants it waits for that one's end.
static ONE: Mutex<()> = Mutex::new(());
static WANTED: AtomicBool = AtomicBool::new(false);
/// The app's runtime, for what asks from where none is at hand (a failure put into words).
static RT: OnceLock<tokio::runtime::Handle> = OnceLock::new();

pub(super) fn remember(rt: &tokio::runtime::Handle) {
    let _ = RT.set(rt.clone());
}

fn state() -> std::sync::MutexGuard<'static, Getting> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether it failed a moment ago.
fn lately(g: &Getting) -> bool {
    (g.failed.as_ref()).is_some_and(|(at, _)| at.elapsed() < AGAIN_AFTER)
}

/// Whether the videos of `page` need it and nothing here reads their scripts.
pub fn missing_for(page: &str) -> bool {
    mdm_tools::scripts::needed_for(page) && !mdm_tools::scripts::there()
}

/// Get it now, waiting for its end: true once it is there. On a thread of its own, never the
/// window's.
pub fn get(rt: &tokio::runtime::Handle) -> bool {
    // (Neither do the app's own tests nor an off-screen copy.)
    if cfg!(test) || !super::fetches_here() {
        return false;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if mdm_tools::scripts::there() {
        return true;
    }
    let Some(dir) = mdm_tools::tools_dir().filter(|_| !lately(&state())) else {
        return false;
    };
    let progress = Arc::new(Progress::default());
    state().progress = Some(progress.clone());
    set(|_| {});
    tracing::info!("video helpers: getting what reads a page's scripts");
    let net = crate::settings::own_net();
    let got = rt.block_on(mdm_tools::scripts::install_latest(
        &dir,
        &net,
        Some(&progress),
    ));
    let mut s = state();
    s.progress = None;
    s.failed = match &got {
        Ok(i) => {
            tracing::info!("video helpers: {} {} is ready", i.exe.display(), i.version);
            None
        }
        Err(e) => {
            tracing::warn!("video helpers: what reads scripts could not be downloaded: {e}");
            Some((Instant::now(), crate::errors::part(e)))
        }
    };
    drop(s);
    set(|_| {});
    got.is_ok()
}

/// Get it in the background, unless it is on its way or failed a moment ago.
pub fn later() {
    if lately(&state()) {
        return;
    }
    let Some(rt) = RT.get().filter(|_| !WANTED.swap(true, Relaxed)) else {
        return;
    };
    crate::launch::spawn("video-scripts", move || {
        get(rt);
        WANTED.store(false, Relaxed);
    });
}

/// How far its download is, while there is one (None inside: not known yet).
pub fn downloading() -> Option<Option<f32>> {
    let s = state();
    (s.progress.as_ref()).map(|p| p.fraction().map(|f| f.min(1.0)))
}

/// Why it couldn't be got last time, in words.
pub fn failed() -> Option<String> {
    let s = state();
    s.failed.as_ref().map(|(_, why)| why.clone())
}
