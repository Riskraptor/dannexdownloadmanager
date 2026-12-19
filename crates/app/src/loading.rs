//! Loading, shown (2.3, item 27): what a window draws while something it asked for is on its way,
//! in one calm motion for all of them.
//!
//! - A wait whose shape is known (a list's rows, the Library's tiles, a panel's lines) draws
//!   **bones**: the places of what is coming, in a quiet fill, with a soft sheen that sweeps
//!   across them from the reading edge and rests ([`bones`], [`rows`]).
//! - A wait whose progress is known draws a bar that glides to it ([`glide`]); one with neither,
//!   the moving bar (`winui::progress_bar` with no fraction) or the small ring ([`spinner`]):
//!   the phone app's comet, an amber head turning once every 1.8 s.
//! - What arrives after a wait fades in ([`arrived`]); what was there already doesn't.
//! - A wait shorter than [`SHOW_AFTER`] shows nothing ([`shown`]): an answer that comes at once
//!   never flashes a sign.
//! - The system's ask for less motion ([`reduced`]: Windows' "Animation effects" off, GNOME's,
//!   KDE's or macOS's own): the bones stand still, the ring stops turning, nothing fades or
//!   glides, and no frame is asked for to move them. What each sign means stays.
//! - A frame is asked for only while a moving sign is drawn, [`FRAME`] apart: a window that
//!   waits for nothing draws nothing more.

mod bones;

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use egui::{Id, Ui};

pub use self::bones::{Col, bone_fill, bones, rows};

/// Frames a moving sign asks for: 30 a second. A calm sweep needs no more, and a window that
/// waits costs half the frames of a free-running one.
pub const FRAME: Duration = Duration::from_millis(33);

/// A wait shorter than this shows nothing (the phone app's: 200 ms).
pub const SHOW_AFTER: Duration = Duration::from_millis(200);

/// A sign that shows, and content that arrives, fades in over this long, on Material's "fast
/// out, slow in" curve (the phone app's bones: 280 ms).
pub const FADE_IN: Duration = Duration::from_millis(280);

/// A known progress glides to its new value over this long (seconds).
const GLIDE: f32 = 0.25;

/// The system asks for less motion. Asked of it again every 2 s (a switch in Settings is
/// followed); `MDM_REDUCE_MOTION=1` (or `0`) says so instead, for the tests and screenshots.
pub fn reduced() -> bool {
    static FORCED: OnceLock<Option<bool>> = OnceLock::new();
    let forced = *FORCED.get_or_init(|| {
        std::env::var("MDM_REDUCE_MOTION")
            .ok()
            .map(|v| !v.is_empty() && v != "0")
    });
    if let Some(f) = forced {
        return f;
    }
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    #[cfg(windows)]
    let animates = crate::win32::animation_effects();
    #[cfg(unix)]
    let animates = crate::unix::animation_effects();
    *last = Some((Instant::now(), !animates));
    !animates
}

/// Keeps a moving sign moving: its next frame asked for, [`FRAME`] from now (none with less
/// motion: it stands).
pub fn keep_moving(ui: &Ui) {
    if !reduced() {
        ui.ctx().request_repaint_after(FRAME);
    }
}

/// When a wait began, and the pass it was last drawn in (a wait not drawn for a pass is over:
/// the next one starts from nothing).
#[derive(Clone, Copy)]
struct Since {
    at: Instant,
    pass: u64,
}

/// A wait, shown: None while it is younger than [`SHOW_AFTER`] (nothing drawn; a frame is asked
/// for when it would show), then how far its signs have faded in, 0 to 1 over [`FADE_IN`] (1
/// at once with less motion). `waiting` false ends it; so does a pass that doesn't ask.
pub fn shown(ui: &Ui, id: Id, waiting: bool) -> Option<f32> {
    let ctx = ui.ctx();
    let key = id.with("loading-since");
    if !waiting {
        ctx.data_mut(|d| d.remove::<Since>(key));
        return None;
    }
    let now = Instant::now();
    let pass = ctx.cumulative_pass_nr();
    let since = ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_insert_with(key, || Since { at: now, pass });
        if s.pass + 1 < pass {
            s.at = now;
        }
        s.pass = pass;
        s.at
    });
    let waited = now.saturating_duration_since(since);
    shown_after(waited, reduced()).or_else(|| {
        ctx.request_repaint_after(SHOW_AFTER.saturating_sub(waited));
        None
    })
}

/// [`shown`]'s answer for a wait `waited` long.
fn shown_after(waited: Duration, reduced: bool) -> Option<f32> {
    if waited < SHOW_AFTER {
        return None;
    }
    if reduced {
        return Some(1.0);
    }
    Some(bones::fast_out_slow_in(
        (waited - SHOW_AFTER).as_secs_f32() / FADE_IN.as_secs_f32(),
    ))
}

/// Content `id` drawn now, `ready` or still on its way: how much of it shows, 0 to 1. Content
/// that was waited for (drawn while not ready before) fades in over [`FADE_IN`] from the pass it
/// came; content ready the first time it is drawn shows at once, as with less motion.
pub fn arrived(ui: &Ui, id: Id, ready: bool) -> f32 {
    #[derive(Clone, Copy)]
    enum Seen {
        Waiting,
        Came(Instant),
    }
    let ctx = ui.ctx();
    let key = id.with("loading-arrived");
    if !ready {
        ctx.data_mut(|d| d.insert_temp(key, Seen::Waiting));
        return 0.0;
    }
    let seen = ctx.data_mut(|d| d.get_temp::<Seen>(key));
    let came = match seen {
        None => return 1.0,
        Some(Seen::Waiting) => {
            if reduced() {
                ctx.data_mut(|d| d.remove::<Seen>(key));
                return 1.0;
            }
            let now = Instant::now();
            ctx.data_mut(|d| d.insert_temp(key, Seen::Came(now)));
            now
        }
        Some(Seen::Came(at)) => at,
    };
    let t = came.elapsed().as_secs_f32() / FADE_IN.as_secs_f32();
    if t >= 1.0 {
        ctx.data_mut(|d| d.remove::<Seen>(key));
        return 1.0;
    }
    ctx.request_repaint_after(FRAME);
    bones::fast_out_slow_in(t)
}

/// A known progress (`target`, 0 to 1), as its bar draws it now: gliding to a new value over
/// [`GLIDE`], or there at once with less motion (and when it goes back: a new transfer).
pub fn glide(ui: &Ui, id: Id, target: f32) -> f32 {
    let target = target.clamp(0.0, 1.0);
    let ctx = ui.ctx();
    let key = id.with("loading-glide");
    let now = ctx.animate_value_with_time(key, target, if reduced() { 0.0 } else { GLIDE });
    if now > target {
        return ctx.animate_value_with_time(key, target, 0.0);
    }
    now
}

/// The moving bar's frames: one for each of the screen's. It crosses a whole window, so a frame
/// now and then late ([`FRAME`]'s fall between two of a 60 Hz screen's) shows as a jitter; the
/// ring's and the sheen's don't.
const BAR_FRAME: Duration = Duration::from_millis(16);

/// One run of the moving bar's segment along its track (seconds).
const BAR_RUN: f64 = 2.0;

/// A wait with no progress to show, under the line that says what it waits for (connecting):
/// the moving bar in `rc` (in English: `winui::progress_bar` mirrors it), standing in the middle
/// with less motion.
pub fn busy_bar(ui: &Ui, p: &egui::Painter, rc: egui::Rect) {
    // `winui::progress_bar`'s segment runs from 0.3 to 0.7 of the track at this time.
    const STILL: f64 = 0.5 / 0.6;
    if reduced() {
        crate::winui::progress_bar(p, rc, None, STILL);
        return;
    }
    crate::winui::progress_bar(p, rc, None, bar_time(ui.input(|i| i.time)));
    ui.ctx().request_repaint_after(BAR_FRAME);
}

/// The time `winui::progress_bar` is drawn at for the window's `time`: a run every [`BAR_RUN`],
/// setting off and ending gently rather than at one hard speed.
fn bar_time(time: f64) -> f64 {
    let runs = time / BAR_RUN;
    let x = runs.fract();
    let gentle = x * x * (3.0 - 2.0 * x);
    // Its own runs are 1 / 0.6 s long.
    (runs.floor() + (x + gentle) / 2.0) / 0.6
}

/// A small turning ring at `center`: a wait with neither a shape nor a progress to show (a
/// status line's). Turns at [`FRAME`]s; stands still with less motion.
pub fn spinner(ui: &Ui, center: egui::Pos2, radius: f32) {
    ring(ui, ui.painter(), center, radius);
}

/// The ring before a line of text that waits for something (a status line's, centred on `y`),
/// which would have begun at `x` (in English: on screen it is mirrored with the text). Returns
/// where the text begins now.
pub fn before_line(ui: &Ui, p: &egui::Painter, x: f32, y: f32) -> f32 {
    const R: f32 = 5.0;
    let at = egui::Rect::from_center_size(egui::pos2(x + R + 1.0, y), egui::Vec2::splat(R * 2.0));
    ring(ui, p, crate::winui::rect(at).center(), R);
    x + R * 2.0 + 8.0
}

/// One turn of the ring's comet, clockwise from the top (the phone app's: 1.8 s), on the clock
/// every sign shares.
const TURN: f64 = 1.8;

/// The comet's tail: a third of the ring, fading out behind its head.
const TAIL: f32 = std::f32::consts::TAU / 3.0;

/// The comet's head, a cream dot in an amber glow.
const CREAM: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xF7, 0xE6);

/// The comet's warm colours (the phone app's): its amber and the ember its tail fades through,
/// brighter on a dark theme.
fn comet_colors(dark: bool) -> (egui::Color32, egui::Color32) {
    use egui::Color32;
    if dark {
        (
            Color32::from_rgb(0xFF, 0xB2, 0x3E),
            Color32::from_rgb(0xFF, 0x6A, 0x45),
        )
    } else {
        (
            Color32::from_rgb(0xF5, 0x9E, 0x1B),
            Color32::from_rgb(0xF2, 0x55, 0x3A),
        )
    }
}

/// Where the comet's head is at `time` (seconds): radians from the right, clockwise on the
/// screen, the top at the start of each turn. With less motion it stands a third of the way
/// round, its tail from the top.
fn comet_head(time: f64, still: bool) -> f32 {
    let turned = if still {
        1.0 / 3.0
    } else {
        (time / TURN).fract() as f32
    };
    -std::f32::consts::FRAC_PI_2 + turned * std::f32::consts::TAU
}

/// The tail's colour `k` of the way from its end (0, clear) to the head (1, amber), through
/// ember half way.
fn tail_color(k: f32, amber: egui::Color32, ember: egui::Color32) -> egui::Color32 {
    let k = k.clamp(0.0, 1.0);
    if k < 0.5 {
        ember.gamma_multiply(k * 2.0)
    } else {
        bones::mix(ember, amber, (k - 0.5) * 2.0)
    }
}

/// [`spinner`] drawn with `p` (its clip): the phone app's comet, its quiet track and a tail
/// that fades from clear through ember to amber behind a cream head.
pub fn ring(ui: &Ui, p: &egui::Painter, center: egui::Pos2, radius: f32) {
    use egui::{Stroke, pos2};
    let still = reduced();
    let head = comet_head(ui.input(|i| i.time), still);
    let width = (radius / 3.0).clamp(1.5, 3.0);
    let (amber, ember) = comet_colors(crate::theme::dark());
    let at = |a: f32| pos2(center.x + radius * a.cos(), center.y + radius * a.sin());
    p.circle_stroke(
        center,
        radius,
        Stroke::new(width, crate::theme::colors().table_line),
    );
    const STEPS: usize = 20;
    for s in 0..STEPS {
        let (k0, k1) = (s as f32 / STEPS as f32, (s + 1) as f32 / STEPS as f32);
        let color = tail_color((k0 + k1) / 2.0, amber, ember);
        let (a0, a1) = (head - TAIL * (1.0 - k0), head - TAIL * (1.0 - k1));
        p.line_segment([at(a0), at(a1)], Stroke::new(width, color));
    }
    let tip = at(head);
    p.circle_filled(tip, width * 1.5, amber.gamma_multiply(0.35));
    p.circle_filled(tip, width * 0.75, CREAM);
    keep_moving(ui);
}

#[cfg(test)]
mod tests;
