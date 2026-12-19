//! The graphics card lost while DDM runs (a driver update or reset), or OpenGL that no longer
//! draws: DDM starts again, and goes on with the downloads that ran. A second loss soon after
//! counts as that way failing.

use std::time::Duration;

use super::*;

/// When the graphics card was last lost (its time inside).
pub(super) const LOST: &str = "lost";
/// Lost twice this close together, that way counts as failing.
const LOST_AGAIN_WITHIN: u64 = 600;

/// Is a loss at `now` the second within [`LOST_AGAIN_WITHIN`]?
pub(super) fn lost_again(last: Option<u64>, now: u64) -> bool {
    last.is_some_and(|at| now.saturating_sub(at) < LOST_AGAIN_WITHIN)
}

/// May this process start DDM again? The crash monitor's report window only draws: it has no
/// downloads to go on with.
pub(super) static RESTARTS: AtomicBool = AtomicBool::new(false);

/// `api` lost the graphics card, or draws no more: DDM starts again, with `api`, or after a
/// second loss within 10 minutes with another way.
pub(super) fn lost(api: Api, why: &str) {
    if !RESTARTS.load(Ordering::Relaxed) {
        tracing::warn!("{why}");
        return;
    }
    let now = now();
    if lost_again(time_in(api, LOST), now) {
        // OpenGL drawing though it failed here before is the last way there is, and may draw
        // again by itself: starting again would only bring it back.
        if api == Api::OpenGl && !details(api).is_empty() {
            tracing::error!("{why}; nothing else draws here, so DDM goes on");
            return;
        }
        remember(
            api,
            Why::LostTwice,
            &format!("{why}, twice within 10 minutes"),
        );
    } else if let Some(f) = file(api, LOST) {
        let _ = std::fs::write(f, now.to_string());
    }
    start_again(why);
}

/// Is a panic wgpu's own about a device that is gone? Between the loss and wgpu's word of it,
/// painting can unwrap an error that says only that.
pub(super) fn says_lost(message: &str, location: &str) -> bool {
    (message.ends_with("`Err` value: Lost")
        || message.to_ascii_lowercase().contains("device is lost"))
        && location
            .split(['/', '\\'])
            .any(|part| part.starts_with("wgpu-core") || part.starts_with("wgpu-hal"))
}

/// A panic, before it is reported: one about a lost graphics card starts DDM again instead (it
/// doesn't return then), as a loss wgpu tells of does.
pub fn lost_panic(message: &str, location: &str) {
    if let Some(&api) = ACTIVE.get()
        && api != Api::OpenGl
        && says_lost(message, location)
    {
        lost(
            api,
            &format!("the graphics card was lost while drawing ({message})"),
        );
    }
}

/// Has OpenGL stopped drawing, `in_a_row` paints of a window having failed over `failing_for`? A
/// few soon over are the driver busy for a moment, as when another window closes. The main window
/// counts sooner than a dialog.
pub(super) fn gl_stopped(main: bool, in_a_row: u32, failing_for: Duration) -> bool {
    if main {
        in_a_row >= 5 && failing_for >= Duration::from_secs(2)
    } else {
        in_a_row >= 10 && failing_for >= Duration::from_secs(5)
    }
}

/// A window couldn't be painted with OpenGL (eframe leaves that frame out and tries again).
pub(super) fn gl_paint_failed(main: bool, error: &str, in_a_row: u32, failing_for: Duration) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !gl_stopped(main, in_a_row, failing_for) || SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    lost(
        Api::OpenGl,
        &format!(
            "OpenGL couldn't draw {} for {} s ({error})",
            if main { "the main window" } else { "a window" },
            failing_for.as_secs()
        ),
    );
}

/// `/show renderer-lost` (off-screen test copies): what draws is lost on purpose (DDM starts
/// again).
#[cfg(gpu)]
pub fn test_device_lost() {
    if active() == Some(Api::OpenGl) {
        gl_paint_failed(true, "testing", 5, Duration::from_secs(2));
    } else {
        gpu::lose_device();
    }
}

/// End this copy and start DDM again: the new one waits for this one to be gone (as after
/// an update), and draws as the failures remembered now say.
pub(super) fn start_again(why: &str) {
    tracing::warn!("{why}: starting DDM again");
    // The AppImage file itself on Linux (this program sits in its temporary mount).
    #[cfg(windows)]
    let program = std::env::current_exe().ok();
    #[cfg(unix)]
    let program = crate::unix::program();
    let started = program.and_then(|exe| {
        std::process::Command::new(exe)
            .arg(crate::update::UPDATED)
            // An override would bring the same failure back.
            .env_remove("MDM_RENDERER")
            .spawn()
            .ok()
    });
    if started.is_none() {
        tracing::error!("DDM couldn't start again");
    }
    crate::crash::clean_exit();
    // The window thread may be stuck in the driver: end at once, without unwinding.
    #[cfg(windows)]
    crate::win32::end_process(std::process::id());
    #[cfg(unix)]
    crate::unix::end_process(std::process::id());
    std::process::exit(1);
}
