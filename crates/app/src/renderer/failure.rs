//! A start with the system's API that never drew, remembered (it ended before its first frame,
//! or the frame didn't come in time) so that the next starts draw with OpenGL, and why.

use super::*;

/// Written before a watched start with the system's API, removed once its first frame is drawn.
pub(super) const STARTING: &str = "starting";
/// Why the system's API couldn't draw here; while it is there, OpenGL draws.
pub(super) const FAILED: &str = "failed.txt";

/// Why the system's API couldn't draw here, for View → Draw with's note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No adapter for it (no driver; only a software renderer when a card was wanted), or no
    /// way to draw to the window with it.
    NoAdapter,
    /// Its first frame didn't come within [`FIRST_FRAME_WITHIN`].
    NoFirstFrame,
    /// A start with it ended before its first frame (a crash or a kill in the driver).
    EndedEarly,
    /// The graphics card was lost twice within 10 minutes.
    LostTwice,
    /// Anything else (the log has eframe's error).
    Other,
}

impl Why {
    pub(super) const ALL: [Why; 5] = [
        Why::NoAdapter,
        Why::NoFirstFrame,
        Why::EndedEarly,
        Why::LostTwice,
        Why::Other,
    ];

    /// Its first line in the failure file.
    pub(super) fn key(self) -> &'static str {
        match self {
            Why::NoAdapter => "no-adapter",
            Why::NoFirstFrame => "no-first-frame",
            Why::EndedEarly => "ended-early",
            Why::LostTwice => "lost-twice",
            Why::Other => "other",
        }
    }

    /// A failure file's text: its reason's key, then the details on the next line. An older
    /// one (one line of details, from test builds before 0.5.0 on Windows) is `Other`.
    pub(super) fn read(text: &str) -> (Why, &str) {
        let (first, rest) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
        match Why::ALL.into_iter().find(|w| w.key() == first.trim()) {
            Some(w) => (w, rest.trim()),
            None => (Why::Other, text.trim()),
        }
    }
}

/// The system's API failed here (before this start, or in it) and wasn't chosen again since:
/// why.
static GPU_FAILED: Mutex<Option<Why>> = Mutex::new(None);

/// The details of that failure, as its file has them (for the crash reports).
pub(super) static FAILED_DETAILS: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn set_failed(why: Option<Why>) {
    if let Ok(mut f) = GPU_FAILED.lock() {
        *f = why;
    }
}

/// For View → Draw with's note: why the system's API doesn't draw here, if it failed.
#[cfg(gpu)]
pub fn gpu_failed() -> Option<Why> {
    GPU_FAILED.lock().ok().and_then(|f| *f)
}

/// The system's API's file `name` in the data folder (`direct3d-failed.txt`,
/// `vulkan-starting`…). None where there is no such API.
pub(super) fn file(name: &str) -> Option<PathBuf> {
    let key = GPU?.key();
    mdm_ipc::data_dir().map(|d| d.join(format!("{key}-{name}")))
}

/// Why the system's API failed here before, if it did. A start that left its marker behind
/// ended before its first frame: that becomes the reason.
pub fn failed_before() -> Option<String> {
    let (starting, failed) = (file(STARTING)?, file(FAILED)?);
    let api = GPU?.name();
    if starting.exists() {
        let why = format!("the last start with {api} ended before its first frame");
        tracing::warn!("{api}: {why}; drawing with OpenGL until it is chosen again");
        remember_failure(Why::EndedEarly, &why);
        let _ = std::fs::remove_file(&starting);
    }
    let text = std::fs::read_to_string(&failed).ok()?;
    let (why, details) = Why::read(&text);
    tracing::info!("{api} failed here before ({why:?}: {details})");
    set_failed(Some(why));
    if let Ok(mut d) = FAILED_DETAILS.lock() {
        *d = Some(details.to_owned());
    }
    Some(details.to_owned())
}

/// Has the system's API failed here, or is a start with it not yet drawn? Only looks (the crash
/// monitor: its report may be about that start).
pub fn suspect() -> bool {
    [STARTING, FAILED]
        .into_iter()
        .filter_map(file)
        .any(|f| f.exists())
}

/// The system's API could not start: remembered with its reason.
pub(super) fn remember_failure(why: Why, details: &str) {
    if let Some(f) = file(FAILED) {
        let _ = std::fs::write(f, format!("{}\n{details}", why.key()));
    }
}

/// The system's API chosen again (View → Draw with): its next start is tried.
#[cfg(gpu)]
pub fn forget_failure() {
    set_failed(None);
    for name in [FAILED, STARTING] {
        if let Some(f) = file(name) {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// A test's failure asked for (`name`=1), honoured only by off-screen test copies.
pub(super) fn testing(name: &str) -> bool {
    crate::offscreen() && std::env::var_os(name).is_some_and(|v| v == "1")
}

/// MDM_TEST_SLOW_START=<ms> (off-screen test copies): making the app takes that much longer, as
/// on a slow computer just after it starts (#280, the first frame's clock).
pub fn test_slow_start() {
    let ms = std::env::var("MDM_TEST_SLOW_START")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|_| crate::offscreen());
    if let Some(ms) = ms {
        tracing::info!("testing: making the app {ms} ms slower");
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
