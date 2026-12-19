//! Windows asked for outside DDM (its entry in a browser's menu, a file opened with it): on Linux
//! and macOS they come to the front as they open, where they opened behind the browser. Windows
//! gives them the foreground itself, as the browser passes it on with its command.

use std::time::{Duration, Instant};

/// How long after the command a window that opens counts as asked for by it (a page's links are
/// read first).
const WITHIN: Duration = Duration::from_secs(5);

fn asked() -> egui::Id {
    egui::Id::unique("asked-outside")
}

/// A person asked DDM for something from another program, now.
pub fn asked_outside(ctx: &egui::Context) {
    if cfg!(not(windows)) {
        ctx.data_mut(|d| d.insert_temp(asked(), Instant::now()));
    }
}

/// Whether the window of dialog `key` opened for such a command: decided at its first frame, so
/// that one open already keeps its place.
pub(super) fn opened_outside(ctx: &egui::Context, key: egui::Id) -> bool {
    ctx.data_mut(|d| {
        let said = key.with("outside");
        if let Some(said) = d.get_temp::<bool>(said) {
            return said;
        }
        let at = d.get_temp::<Instant>(asked());
        let opened = at.is_some_and(|at| at.elapsed() < WITHIN);
        d.insert_temp(said, opened);
        opened
    })
}

/// Forgotten with the window.
pub(super) fn forget(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| d.remove::<bool>(key.with("outside")));
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_that_opens_after_the_command_comes_forward() {
        let ctx = egui::Context::default();
        let (before, after) = (egui::Id::unique("a"), egui::Id::unique("b"));
        assert!(!opened_outside(&ctx, before));
        asked_outside(&ctx);
        assert!(!opened_outside(&ctx, before), "it was open already");
        assert!(opened_outside(&ctx, after));
        forget(&ctx, before);
        assert!(opened_outside(&ctx, before));
    }
}
