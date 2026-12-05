//! How the Library draws a picture and what goes on it: a thumbnail with rounded corners (its
//! file type's icon on a quiet surface until there is one), how far along (a thin bar), a
//! watched mark, and the play mark under the pointer. Every colour from the theme.

use egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::winui;

/// The pictures' corners.
pub const RADIUS: u8 = 6;

/// What a picture shows.
pub struct Look<'a> {
    /// The thumbnail and its size (cropped to fill the frame: a cover in a video's tile).
    pub texture: Option<(egui::TextureId, egui::Vec2)>,
    /// A file's name: its type's icon stands in for a missing thumbnail.
    pub file: &'a str,
    /// How far along (0..1), drawn as a thin bar near its foot.
    pub progress: Option<f32>,
    pub watched: bool,
    pub hovered: bool,
    /// Its thumbnail is on its way: the picture's bone, with the sheen (crate::loading).
    pub waiting: bool,
    /// How much of a thumbnail that just came shows (it fades in), 0 to 1.
    pub shown: f32,
    /// The Dannex Player is starting it: a ring in the play mark's place.
    pub starting: bool,
}

/// A surface a little apart from the Library's background, for pictures not there yet (a bone's,
/// crate::loading).
pub fn placeholder_fill() -> Color32 {
    crate::loading::bone_fill(crate::theme::colors().list)
}

/// `a` with `t` of `b` mixed in.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The part of a picture of `size` that fills a frame of `frame` (its middle, cut at its sides
/// or its top and foot), as texture coordinates.
pub fn fill_uv(size: egui::Vec2, frame: egui::Vec2) -> Rect {
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if size.x <= 0.0 || size.y <= 0.0 || frame.x <= 0.0 || frame.y <= 0.0 {
        return full;
    }
    let (pic, room) = (size.x / size.y, frame.x / frame.y);
    if pic > room {
        let w = room / pic;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = pic / room;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// Draw `look` in `rc` (on screen) with `p`.
pub fn picture(ui: &Ui, p: &Painter, rc: Rect, look: &Look) {
    let c = crate::theme::colors();
    let radius = CornerRadius::same(RADIUS);
    match look.texture {
        Some((tex, size)) => {
            let uv = fill_uv(size, rc.size());
            // Just come: faded in over the bone it replaces.
            let a = look.shown.clamp(0.0, 1.0);
            if a < 1.0 {
                p.rect_filled(rc, radius, placeholder_fill());
            }
            let tint = Color32::from_white_alpha((a * 255.0).round() as u8);
            p.add(egui::epaint::RectShape::filled(rc, radius, tint).with_texture(tex, uv));
        }
        None if look.waiting => crate::loading::bones(ui, p, c.list, 1.0, [rc]),
        None => {
            p.rect_filled(rc, radius, placeholder_fill());
            let side = (rc.height() * 0.32).clamp(16.0, 48.0).round();
            let icon = Rect::from_center_size(rc.center(), vec2(side, side));
            crate::fileicons::paint(ui, p, crate::fileicons::Kind::File(look.file), icon);
        }
    }
    let edge = if look.hovered {
        Stroke::new(2.0, winui::accent())
    } else {
        Stroke::new(1.0, c.list_frame.gamma_multiply(0.6))
    };
    p.rect_stroke(rc, radius, edge, StrokeKind::Inside);
    if let Some(f) = look.progress {
        progress_bar(p, rc, f);
    }
    if look.watched {
        watched_mark(p, rc);
    }
    if look.starting {
        // The player on its way (from the click to its picture): a calm ring in a dark disc.
        let r = (rc.height() * 0.2).clamp(14.0, 24.0);
        p.circle_filled(rc.center(), r, Color32::from_black_alpha(150));
        crate::loading::ring(ui, p, rc.center(), r * 0.55);
    } else if look.hovered {
        play_mark(p, rc.center(), (rc.height() * 0.2).clamp(14.0, 24.0));
    }
}

/// How far along: a thin bar across the picture's foot, inset from its corners. A media
/// timeline: left to right in every language, as players draw theirs.
fn progress_bar(p: &Painter, rc: Rect, f: f32) {
    let inset = 8.0;
    let h = 4.0;
    let track = Rect::from_min_max(
        pos2(rc.left() + inset, rc.bottom() - inset - h),
        pos2(rc.right() - inset, rc.bottom() - inset),
    );
    p.rect_filled(track, 2.0, Color32::from_black_alpha(140));
    let w = (track.width() * f.clamp(0.0, 1.0)).max(h);
    let fill = Rect::from_min_max(track.min, pos2(track.left() + w, track.bottom()));
    p.rect_filled(fill, 2.0, winui::accent());
}

/// A watched file's mark: a small tick in a dark disc in the picture's top corner (the trailing
/// one).
fn watched_mark(p: &Painter, rc: Rect) {
    let r = 9.0;
    let x = if winui::rtl() {
        rc.left() + 8.0 + r
    } else {
        rc.right() - 8.0 - r
    };
    let c = pos2(x, rc.top() + 8.0 + r);
    p.circle_filled(c, r, Color32::from_black_alpha(150));
    tick(p, c, r * 0.5, Stroke::new(1.6, Color32::WHITE));
}

/// A tick centred at `c`, `s` wide on each side.
pub fn tick(p: &Painter, c: egui::Pos2, s: f32, stroke: Stroke) {
    p.line_segment([c + vec2(-s, 0.0), c + vec2(-s * 0.3, s * 0.7)], stroke);
    p.line_segment([c + vec2(-s * 0.3, s * 0.7), c + vec2(s, -s * 0.7)], stroke);
}

/// The play mark: a dark disc with a white triangle, `r` its radius.
pub fn play_mark(p: &Painter, c: egui::Pos2, r: f32) {
    p.circle_filled(c, r, Color32::from_black_alpha(160));
    triangle(p, c, r * 0.45, Color32::WHITE);
}

/// A play triangle centred at `c`, `s` its half height: pointing right in every language, as
/// media controls do.
pub fn triangle(p: &Painter, c: egui::Pos2, s: f32, color: Color32) {
    let points = vec![
        c + vec2(-s * 0.8, -s),
        c + vec2(s * 1.1, 0.0),
        c + vec2(-s * 0.8, s),
    ];
    p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}
