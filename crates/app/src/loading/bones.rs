//! Bones: the places of what is coming, in a quiet fill, with the sheen that sweeps across them
//! from the reading edge and rests (one sheen for the whole window, so every bone in it moves
//! together). The phone app's motion (`android/.../ui/oneui/Loading.kt`, which the owner chose
//! for both): a soft white light half the window wide crossing it in 1.5 s on Material's
//! "fast out, slow in" curve, then resting 0.8 s.

use std::time::Duration;

use egui::emath::GuiRounding as _;
use egui::{Color32, Painter, Rect, Ui, pos2};

use super::{FRAME, reduced};

/// One sweep of the sheen across the window (seconds), then its rest.
const SWEEP: f64 = 1.5;
const REST: f64 = 0.8;
/// The sheen's width, of the window's: its light rises to its middle and falls over this.
const BAND: f32 = 0.5;
/// How much of the text colour a bone takes into its surface's.
const BONE: f32 = 0.085;
/// How much white the sheen's middle adds to a bone: a little on a dark surface, much on a
/// light one (the phone's 7% and 72%).
const SHINE_DARK: f32 = 0.07;
const SHINE_LIGHT: f32 = 0.72;

/// Material's "fast out, slow in" (cubic Bézier 0.4, 0, 0.2, 1) at `x` (0 to 1).
pub(super) fn fast_out_slow_in(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    // The curve's x and y for its parameter `t` (control points (0.4, 0) and (0.2, 1)).
    let bez = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // `t` for `x` by bisection: the curve's x grows with `t`.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.4, 0.2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez((lo + hi) / 2.0, 0.0, 1.0)
}

/// The sheen's middle colour over a bone of `base`.
fn shine(base: Color32) -> Color32 {
    let t = if crate::theme::dark_surface() {
        SHINE_DARK
    } else {
        SHINE_LIGHT
    };
    mix(base, Color32::WHITE, t)
}
/// Rows a skeleton list draws at most (the ones below would only be the same again).
const MOST_ROWS: usize = 14;

/// `a` with `t` of `b` mixed in.
pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// A bone's fill on `surface` (the Library's empty pictures share it).
pub fn bone_fill(surface: Color32) -> Color32 {
    mix(surface, crate::theme::colors().text, BONE)
}

/// How far the sheen is through its sweep at `time` (seconds), eased in and out; None while it
/// rests.
pub(super) fn sweep_at(time: f64) -> Option<f32> {
    let t = time.rem_euclid(SWEEP + REST);
    if t >= SWEEP {
        return None;
    }
    Some(fast_out_slow_in((t / SWEEP) as f32))
}

/// The sheen now: its middle (a screen x) and its half width; None while it rests or with less
/// motion. Asks for the frame that moves it (the end of its rest while it rests).
fn sheen(ui: &Ui) -> Option<(f32, f32)> {
    if reduced() {
        return None;
    }
    let time = ui.input(|i| i.time);
    let Some(p) = sweep_at(time) else {
        let left = (SWEEP + REST) - time.rem_euclid(SWEEP + REST);
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(left.max(0.0)).max(FRAME));
        return None;
    };
    ui.ctx().request_repaint_after(FRAME);
    let area = ui.ctx().content_rect();
    // From a band's width before the reading edge to a band's width past the far one.
    let band = area.width() * BAND;
    let span = area.width() + 2.0 * band;
    let middle = if crate::i18n::rtl() {
        area.right() + band - p * span
    } else {
        area.left() - band + p * span
    };
    Some((middle, band / 2.0))
}

/// Draws bones (screen rects) on `surface`, faded in by `alpha` (0 to 1, `loading::shown`),
/// with the sheen across them.
pub fn bones(
    ui: &Ui,
    p: &Painter,
    surface: Color32,
    alpha: f32,
    rects: impl IntoIterator<Item = Rect>,
) {
    let text = crate::theme::colors().text;
    let alpha = alpha.clamp(0.0, 1.0);
    let bone = mix(surface, text, BONE);
    let base = mix(surface, bone, alpha);
    let glow = mix(surface, shine(bone), alpha);
    let sheen = sheen(ui);
    for rc in rects {
        paint(p, rc, base, glow, sheen);
    }
}

/// A bone's corners: a line of text's round ends, an icon's small corners, a picture's as the
/// Library rounds its own.
fn radius(h: f32) -> f32 {
    if h <= 12.0 {
        h / 2.0
    } else if h <= 24.0 {
        3.0
    } else {
        6.0
    }
}

/// One bone, and the sheen over it where it passes, its rounded ends too: `sheen` its middle
/// and half width, its light falling evenly to nothing at its edges (the phone's gradient:
/// clear, white, clear).
fn paint(p: &Painter, rc: Rect, base: Color32, glow: Color32, sheen: Option<(f32, f32)>) {
    // On whole pixels, as the bone's own fill is: a light half a pixel off left a line of the
    // bone along its edge.
    let rc = rc.round_to_pixels(p.pixels_per_point());
    let radius = radius(rc.height());
    p.rect_filled(rc, radius, base);
    let Some((s, half)) = sheen else { return };
    let half = half.max(1.0);
    let columns = light(rc, radius, s - half, s + half, s);
    if columns.len() < 2 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for (k, (x, inset)) in columns.into_iter().enumerate() {
        let g = 1.0 - ((x - s) / half).abs().min(1.0);
        let c = mix(base, glow, g);
        mesh.colored_vertex(pos2(x, rc.top() + inset), c);
        mesh.colored_vertex(pos2(x, rc.bottom() - inset), c);
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The columns the light from `from` to `to` is drawn between on the bone `rc`: each one's x,
/// and how far the bone's rounded corners take its two ends in there. The light's peak is one
/// of them where it is on the bone, and so are the corners' own steps.
pub(super) fn light(rc: Rect, radius: f32, from: f32, to: f32, peak: f32) -> Vec<(f32, f32)> {
    let (l, r) = (rc.left().max(from), rc.right().min(to));
    if r <= l {
        return Vec::new();
    }
    const STEPS: u32 = 8;
    const CORNER: u32 = 4;
    let mut xs: Vec<f32> = (0..=STEPS)
        .map(|k| l + (r - l) * k as f32 / STEPS as f32)
        .collect();
    xs.push(peak);
    for k in 1..=CORNER {
        // Closer together where the corner is steepest.
        let d = radius * (k as f32 / CORNER as f32).powi(2);
        xs.push(rc.left() + d);
        xs.push(rc.right() - d);
    }
    xs.retain(|x| (l..=r).contains(x));
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    xs.into_iter()
        .map(|x| {
            let d = (x - rc.left()).min(rc.right() - x).clamp(0.0, radius);
            (x, radius - (d * (2.0 * radius - d)).sqrt())
        })
        .collect()
}

/// A column of a skeleton row ([`rows`]).
#[derive(Clone, Copy, Debug)]
pub struct Col {
    /// From the row's leading edge (its trailing edge with `from_end`) to the bone.
    at: f32,
    /// The bone's width (at most, for a line of text: it varies from row to row).
    w: f32,
    /// Its height; 0: a line of text's, from the row's height.
    h: f32,
    from_end: bool,
    vary: bool,
}

impl Col {
    /// A line of text at most `w` wide, `x` from the row's leading edge; its width varies from
    /// row to row, as names do.
    pub const fn text(x: f32, w: f32) -> Col {
        Col {
            at: x,
            w,
            h: 0.0,
            from_end: false,
            vary: true,
        }
    }

    /// An icon's square, `size` wide, `x` from the row's leading edge.
    pub const fn icon(x: f32, size: f32) -> Col {
        Col {
            at: x,
            w: size,
            h: size,
            from_end: false,
            vary: false,
        }
    }

    /// A short value (a size, a count) `w` wide, ending `inset` before the row's trailing edge.
    pub const fn end(inset: f32, w: f32) -> Col {
        Col {
            at: inset,
            w,
            h: 0.0,
            from_end: true,
            vary: false,
        }
    }
}

/// How much of its width a line of text takes in row `i`, column `c`: a fixed pattern, so the
/// rows look like names of different lengths and stay put from frame to frame.
fn varied(i: usize, c: usize) -> f32 {
    const PATTERN: [f32; 8] = [0.82, 0.55, 0.7, 0.92, 0.62, 0.76, 0.5, 0.88];
    PATTERN[(i + c * 3) % PATTERN.len()]
}

/// The bones of skeleton rows filling `area` (a screen rect; rows `row_h` apart from its top),
/// each with `cols`, and how strong each row is: the rows fade towards the bottom (more of the
/// same coming). `rtl`: leading edges on the right.
pub(super) fn row_bones(area: Rect, row_h: f32, cols: &[Col], rtl: bool) -> Vec<(Rect, f32)> {
    if row_h <= 0.0 || area.width() <= 0.0 {
        return Vec::new();
    }
    let n = ((area.height() / row_h).floor() as usize).min(MOST_ROWS);
    let text_h = (row_h * 0.4).clamp(6.0, 10.0).round();
    // A line of text ends short of the values at the trailing edge (a narrow list).
    let room = cols
        .iter()
        .filter(|c| c.from_end)
        .map(|c| area.width() - c.at - c.w - 12.0)
        .fold(area.width(), f32::min);
    let mut out = Vec::with_capacity(n * cols.len());
    for i in 0..n {
        let strength = 1.0 - 0.55 * i as f32 / (n.max(2) - 1) as f32;
        let mid = area.top() + i as f32 * row_h + row_h / 2.0;
        for (c, col) in cols.iter().enumerate() {
            let h = if col.h > 0.0 { col.h } else { text_h };
            let w = if col.vary {
                (col.w * varied(i, c)).round().min(room - col.at)
            } else {
                col.w
            };
            // English: from the left edge (or to the right one); mirrored in RTL.
            let left = if col.from_end {
                area.width() - col.at - w
            } else {
                col.at
            };
            let x = if rtl {
                area.right() - left - w
            } else {
                area.left() + left
            };
            let rc = Rect::from_min_max(
                pos2(x, (mid - h / 2.0).round()),
                pos2(x + w, (mid - h / 2.0).round() + h),
            )
            .intersect(area);
            if rc.width() > 0.0 && rc.height() > 0.0 {
                out.push((rc, strength));
            }
        }
    }
    out
}

/// Skeleton rows filling `area` (a screen rect, the list's inside): each row `row_h` tall with
/// the bones of `cols`, on `surface`, faded in by `alpha`.
pub fn rows(
    ui: &Ui,
    p: &Painter,
    area: Rect,
    row_h: f32,
    cols: &[Col],
    surface: Color32,
    alpha: f32,
) {
    let text = crate::theme::colors().text;
    let alpha = alpha.clamp(0.0, 1.0);
    let sheen = sheen(ui);
    let p = p.with_clip_rect(p.clip_rect().intersect(area));
    for (rc, strength) in row_bones(area, row_h, cols, crate::i18n::rtl()) {
        let a = alpha * strength;
        let bone = mix(surface, text, BONE);
        let base = mix(surface, bone, a);
        let glow = mix(surface, shine(bone), a);
        paint(&p, rc, base, glow, sheen);
    }
}
