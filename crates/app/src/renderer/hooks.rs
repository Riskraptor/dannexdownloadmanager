//! What eframe asks and tells DDM about each window: a frame painted, one OpenGL couldn't paint,
//! whether a new window may open now, and whether a window's frames wait for the screen.

use std::time::{Duration, Instant};

use egui::{ViewportId, ViewportInfo};

use super::*;

/// Set in [`configure`], for every way of drawing.
pub(super) struct Hooks;

impl eframe::ViewportHooks for Hooks {
    fn painted(&self, viewport: ViewportId) {
        if viewport == ViewportId::ROOT {
            first_frame::painted();
        }
    }

    fn gl_paint_failed(
        &self,
        viewport: ViewportId,
        error: &str,
        in_a_row: u32,
        failing_for: Duration,
    ) {
        gl_paint_failed(viewport == ViewportId::ROOT, error, in_a_row, failing_for);
    }

    fn window_may_open(&self, _viewport: ViewportId) -> bool {
        window_may_open()
    }

    fn swap_waits(&self, viewport: ViewportId, info: &ViewportInfo) -> bool {
        swap_waits(swaps(), viewport == ViewportId::ROOT, shown(info))
    }
}

// ---- New windows --------------------------------------------------------------------------------

/// The longest a new window is held back while the graphics card is busy. One busy for longer
/// (its work never seems to end) gets the window all the same.
const NEW_WINDOW_WAIT: Duration = Duration::from_secs(10);

/// May a window that isn't there yet be made now? Not while the graphics card still has work of
/// DDM's to do: making a window waits for all of it, and held the window's thread, every window of
/// DDM with it, for as long as another program or the driver kept the card busy. It opens as soon
/// as the card is done; the others answer meanwhile.
fn window_may_open() -> bool {
    static SINCE: Mutex<Option<Instant>> = Mutex::new(None);
    // MDM_TEST_NEW_WINDOWS_WAIT=1 (off-screen test copies): the card is always busy.
    #[cfg(gpu)]
    let busy = testing("MDM_TEST_NEW_WINDOWS_WAIT") || gpu::earlier_work_busy();
    #[cfg(not(gpu))]
    let busy = testing("MDM_TEST_NEW_WINDOWS_WAIT");
    let Ok(mut since) = SINCE.lock() else {
        return true;
    };
    let waited = since.map(|s| s.elapsed());
    let may = may_open(busy, waited);
    match waited {
        None if !may => {
            tracing::info!("a new window waits for the graphics card");
            *since = Some(Instant::now());
        }
        Some(waited) if may => {
            tracing::info!(
                "a new window opens after {} ms, the graphics card {}",
                waited.as_millis(),
                if busy { "still busy" } else { "done" }
            );
            *since = None;
            #[cfg(gpu)]
            gpu::stop_waiting();
        }
        _ => {}
    }
    may
}

pub(super) fn may_open(busy: bool, waited: Option<Duration>) -> bool {
    !busy || waited.is_some_and(|w| w >= NEW_WINDOW_WAIT)
}

// ---- Pacing -------------------------------------------------------------------------------------

/// Which windows' frames wait for the screen's refresh when they are given to it.
///
/// DDM's windows are all painted in one pass of the main window, one after the other. On Linux's
/// X11 and XWayland each could wait for a refresh of its own: with a dialog and a menu open a pass
/// took three, and one that isn't on the screen (minimized, on another workspace, covered) waits
/// for a slow timer instead, up to a second under XWayland. What was typed or clicked showed that
/// much later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(super) enum Swaps {
    /// All, as eframe made them: Windows and macOS; on Wayland none, the compositor paces them.
    AsMade,
    /// X11: the main window only, and only while it is shown.
    MainOnly,
    /// XWayland: none, as DDM can't tell there which windows are on the screen. The compositor
    /// draws them whole all the same.
    NoneWaits,
}

pub(super) fn swaps() -> Swaps {
    #[cfg(target_os = "linux")]
    {
        if crate::unix::on_wayland() {
            Swaps::AsMade
        } else if crate::unix::on_xwayland() {
            Swaps::NoneWaits
        } else {
            Swaps::MainOnly
        }
    }
    #[cfg(not(target_os = "linux"))]
    Swaps::AsMade
}

/// Does a window's next frame wait for the screen?
pub(super) fn swap_waits(swaps: Swaps, main: bool, shown: bool) -> bool {
    match swaps {
        Swaps::AsMade => true,
        Swaps::MainOnly => main && shown,
        Swaps::NoneWaits => false,
    }
}

/// Not minimized nor covered, as far as the system says.
fn shown(info: &ViewportInfo) -> bool {
    info.visible() != Some(false)
}

/// The shortest time between two passes that don't wait for the screen: 60 a second.
const PACE: Duration = Duration::from_micros(16_667);

/// The start of a main-window pass whose frames won't wait for the screen: held until [`PACE`] has
/// passed since the last one, or something that moves would be drawn as often as the processor
/// can.
pub(super) fn pace(ctx: &egui::Context) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let waits_by_itself = match swaps() {
        Swaps::AsMade => true,
        // The system's API presents the same way for every window (gpu.rs).
        swaps => {
            ACTIVE.get() == Some(&Api::OpenGl)
                && swap_waits(swaps, true, ctx.input(|i| shown(i.viewport())))
        }
    };
    if waits_by_itself {
        return;
    }
    let Ok(mut last) = LAST.lock() else { return };
    if let Some(left) = last.and_then(|t| PACE.checked_sub(t.elapsed())) {
        std::thread::sleep(left);
    }
    *last = Some(Instant::now());
}
