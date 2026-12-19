//! Per-viewport native window and raw-input hooks.
//!
//! eframe exposes the root window's handles through [`crate::CreationContext`] only, and runs
//! [`crate::App::raw_input_hook`] for the root and deferred viewports but not for immediate ones.
//! Integrations that need every viewport's native window (for example to match Wayland surfaces
//! named by a protocol the windowing layer doesn't implement) or that must add input to every
//! viewport before egui processes it can set [`crate::NativeOptions::viewport_hooks`].

use std::{sync::Arc, time::Duration};

use parking_lot::RwLock;

/// Callbacks eframe makes for every viewport. All methods have empty defaults.
///
/// They run on the event loop thread, inside eframe's frame handling: keep them short and don't
/// call back into eframe or block.
pub trait ViewportHooks: Send + Sync {
    /// eframe created the native window of `viewport` (root, deferred or immediate).
    fn window_created(&self, _viewport: egui::ViewportId, _window: &winit::window::Window) {}

    /// eframe dropped `viewport`; its window is about to be (or has been) destroyed.
    fn window_destroyed(&self, _viewport: egui::ViewportId) {}

    /// The raw input of one viewport (`raw_input.viewport_id`), before egui processes it. Runs for
    /// root, deferred and immediate viewports, before [`crate::App::raw_input_hook`].
    fn raw_input(&self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {}

    /// DDM: a frame of `viewport` was painted and given to the display.
    fn painted(&self, _viewport: egui::ViewportId) {}

    /// DDM: may the window of `viewport`, an immediate one that has none yet, be made now? Until
    /// it may, its UI runs unseen and eframe asks again every [`AGAIN_AFTER`].
    fn window_may_open(&self, _viewport: egui::ViewportId) -> bool {
        true
    }

    /// DDM: a window couldn't be painted with OpenGL: the driver didn't make its context current
    /// on it, or didn't show the frame. That frame is skipped and painted again after
    /// [`AGAIN_AFTER`]; `in_a_row` such paints of this window have failed, over `failing_for`.
    fn gl_paint_failed(
        &self,
        _viewport: egui::ViewportId,
        _error: &str,
        _in_a_row: u32,
        _failing_for: Duration,
    ) {
    }

    /// DDM: does the next OpenGL swap of `viewport` wait for the display? Asked before each swap
    /// of a window that is shown, where the app's swaps wait at all
    /// ([`crate::NativeOptions`]'s `vsync`, never on Wayland).
    fn swap_waits(&self, _viewport: egui::ViewportId, _info: &egui::ViewportInfo) -> bool {
        true
    }
}

/// DDM: how soon a window that couldn't be made or painted is tried again.
pub const AGAIN_AFTER: Duration = Duration::from_millis(100);

static HOOKS: RwLock<Option<Arc<dyn ViewportHooks>>> = RwLock::new(None);

pub(crate) fn install(hooks: Option<Arc<dyn ViewportHooks>>) {
    *HOOKS.write() = hooks;
}

pub(crate) fn with(f: impl FnOnce(&dyn ViewportHooks)) {
    let hooks = HOOKS.read().clone();
    if let Some(hooks) = hooks {
        f(&*hooks);
    }
}

/// DDM: what the hooks answer, or `otherwise` without any.
pub(crate) fn ask(otherwise: bool, f: impl FnOnce(&dyn ViewportHooks) -> bool) -> bool {
    let mut answer = otherwise;
    with(|hooks| answer = f(hooks));
    answer
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct CountRawInput(AtomicUsize);

    impl ViewportHooks for CountRawInput {
        fn raw_input(&self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
            self.0.fetch_add(1, Ordering::Relaxed);
            raw_input.focused = false;
        }
    }

    #[test]
    fn installed_hooks_run_until_replaced() {
        let hooks = Arc::new(CountRawInput(AtomicUsize::new(0)));
        let options = crate::NativeOptions {
            viewport_hooks: Some(Arc::clone(&hooks) as Arc<dyn ViewportHooks>),
            ..Default::default()
        };
        install(options.clone().viewport_hooks);

        let ctx = egui::Context::default();
        let mut raw_input = egui::RawInput::default();
        with(|h| h.raw_input(&ctx, &mut raw_input));
        assert_eq!(hooks.0.load(Ordering::Relaxed), 1);
        assert!(!raw_input.focused, "the hook can change the input");

        install(None);
        with(|h| h.raw_input(&ctx, &mut raw_input));
        assert_eq!(hooks.0.load(Ordering::Relaxed), 1);
    }
}
