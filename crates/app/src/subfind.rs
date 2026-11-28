//! Find subtitles… (the list's right-click for a video, D in the Dannex Player): subtitles for a
//! finished video, a torrent's (while it downloads too), or the one playing, in the person's
//! language (the interface's, then the languages picked before, then English), saved beside
//! the video as `<video name>.<lang>.srt` so it is found next time, and shown in the playing
//! player at once (`sub-add`, selected).
//!
//! The providers, the matching and what is kept are `mdm_tools::subtitles_find`'s; here: which
//! video ([`target`]: its hash from the disk or from the torrent's first and last pieces), the
//! search and the pick on the runtime ([`job`]), the window ([`window`]) and the person's own
//! OpenSubtitles account ([`account`], kept by [`prefs`] in the keychain). One clearly right is
//! taken by itself ("Subtitles: English ✓"); otherwise a short list to pick from. From the player,
//! no window opens unless there is a choice to make.

mod account;
mod job;
mod prefs;
mod sample;
mod target;
#[cfg(test)]
mod tests;
mod window;

use std::time::Duration;

pub use job::open;
#[cfg(test)]
pub use job::{find, take};
pub use sample::show_named;
#[cfg(test)]
pub use target::resolve;
pub use target::{Ask, Video, add_saved, offered};

use job::Stage;
use window::Act;

/// How long "Subtitles: English ✓" stays before the window closes by itself.
const CLOSE_AFTER: Duration = Duration::from_millis(1600);

/// The window, when it shows (in the UI pass), and what the person did in it.
pub fn show(ctx: &egui::Context, rt: &tokio::runtime::Handle) {
    let mut g = job::lock();
    let Some(j) = g.as_mut() else { return };
    if !j.shown {
        return;
    }
    let done_at = match (&j.stage, j.done_at) {
        (Stage::Done(_), Some(at)) if j.ui.account.is_none() => Some(at),
        _ => None,
    };
    if let Some(at) = done_at {
        if at.elapsed() >= CLOSE_AFTER {
            *g = None;
            return;
        }
        ctx.request_repaint_after(CLOSE_AFTER.saturating_sub(at.elapsed()));
    }
    let act = window::draw(ctx, j);
    if let Some(f) = j.ui.account.as_mut()
        && f.show(ctx, rt).is_some()
    {
        j.ui.account = None;
    }
    match act {
        Some(Act::Close) => *g = None,
        Some(Act::Pick(i)) => {
            drop(g);
            job::pick(rt, i);
        }
        Some(Act::Language(code)) => {
            drop(g);
            job::again(rt, Some(code));
        }
        Some(Act::Account) if j.ui.account.is_none() => {
            j.ui.account = Some(account::Form::new(j.account_user.clone(), j.account));
        }
        Some(Act::Account) | None => {}
    }
}
