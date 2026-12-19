//! Buttons with no frame of their own, for windows too small for framed ones, and the glyphs on
//! them (our own drawings).

use egui::epaint::PathStroke;

use super::*;

/// A button that shows nothing but what is drawn on it, and a light fill under the pointer. `tip`
/// (English, translated here) says what it does; `on`: it stays pressed in, or not.
pub fn flat_button(
    ui: &mut Ui,
    rc: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    tip: &str,
    on: Option<bool>,
) -> Response {
    let resp = ui.interact(rc, widget_id(ui, ("flat-button", id)), Sense::click());
    let tip = crate::i18n::t(tip);
    expose(&resp, egui::Role::Button, tip, true, on);
    if let Some(fill) = subtle_fill(State::of(&resp, true), crate::theme::colors()) {
        ui.painter().rect_filled(rc, control_radius(), fill);
    }
    show_focus(ui, &resp, rc.shrink(1.0));
    resp.on_hover_text(tip)
}

fn bar(p: &Painter, c: Pos2, (x, y): (f32, f32), (w, h): (f32, f32), ink: Color32) {
    p.rect_filled(Rect::from_min_size(c + vec2(x, y), vec2(w, h)), 0.5, ink);
}

fn line(p: &Painter, c: Pos2, points: &[(f32, f32)], ink: Color32) {
    let points = points.iter().map(|(x, y)| c + vec2(*x, *y)).collect();
    p.line(points, PathStroke::new(1.2, ink));
}

pub fn pause_glyph(p: &Painter, c: Pos2, ink: Color32) {
    let c = c.round();
    bar(p, c, (-4.0, -5.0), (3.0, 10.0), ink);
    bar(p, c, (1.0, -5.0), (3.0, 10.0), ink);
}

/// Points right whichever way the language runs, as on every player.
pub fn play_glyph(p: &Painter, c: Pos2, ink: Color32) {
    let c = c.round();
    let points = vec![
        c + vec2(-3.5, -5.5),
        c + vec2(5.5, 0.0),
        c + vec2(-3.5, 5.5),
    ];
    p.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
}

/// A frame and an arrow out of it: opens something outside this window.
pub fn open_glyph(p: &Painter, c: Pos2, ink: Color32) {
    let c = c.round();
    let frame = [
        (-0.5, -3.5),
        (-4.5, -3.5),
        (-4.5, 4.5),
        (3.5, 4.5),
        (3.5, 0.5),
    ];
    line(p, c, &frame, ink);
    line(p, c, &[(-0.5, 0.5), (4.5, -4.5)], ink);
    line(p, c, &[(1.0, -4.5), (4.5, -4.5), (4.5, -1.0)], ink);
}

pub fn cross_glyph(p: &Painter, c: Pos2, ink: Color32) {
    line(p, c, &[(-4.0, -4.0), (4.0, 4.0)], ink);
    line(p, c, &[(-4.0, 4.0), (4.0, -4.0)], ink);
}

/// A drawing pin: upright and full while it is `down`, else on its side and empty.
pub fn pin_glyph(p: &Painter, c: Pos2, ink: Color32, down: bool) {
    let (sin, cos) = if down {
        (0.0, 1.0)
    } else {
        std::f32::consts::FRAC_PI_4.sin_cos()
    };
    let at = |(x, y): (f32, f32)| (x * cos - y * sin, x * sin + y * cos);
    let body = [(-2.5, -5.5), (2.5, -5.5), (2.5, -0.5), (-2.5, -0.5)].map(at);
    if down {
        let points = body.iter().map(|(x, y)| c + vec2(*x, *y)).collect();
        p.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
    }
    line(p, c, &[body[3], body[0], body[1], body[2]], ink);
    line(p, c, &[at((-4.5, -0.5)), at((4.5, -0.5))], ink);
    line(p, c, &[at((0.0, -0.5)), at((0.0, 5.5))], ink);
}
