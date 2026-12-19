//! The era themes' title bars (#45): Windows XP's, Windows 7's and Mac OS X's bars and buttons,
//! drawn after how those systems' look, on whole screen pixels at every scaling.
use super::*;
use crate::derive::{mix, shade};

/// The era's bar, shaded from its top: XP's light edge on a deep colour; Windows 7's glass, one
/// smooth fall from a light top that ends in the frame's light and dark inner edges; Mac OS X's
/// light grey falling to the bar's colour.
pub(super) fn bar_stops(era: Shine, bar: Color32, g: Color32) -> Vec<(f32, Color32)> {
    match era {
        Shine::Luna => vec![
            (0.0, mix(bar, g, 0.45)),
            (0.12, mix(bar, g, 0.12)),
            (0.5, bar),
            (1.0, shade(bar, -0.06)),
        ],
        Shine::Aero => {
            let row = |n: f32| 1.0 - n / CAPTION_H;
            let (light, dark) = (mix(bar, g, 0.55), shade(bar, -0.3));
            vec![
                (0.0, mix(bar, g, 0.45)),
                (0.5, mix(bar, g, 0.22)),
                (row(2.0), bar),
                (row(2.0), light),
                (row(1.0), light),
                (row(1.0), dark),
                (1.0, dark),
            ]
        }
        Shine::Aqua => vec![(0.0, mix(bar, g, 0.6)), (1.0, bar)],
    }
}

/// Where a button stands among the bar's, for Windows 7's joined strip: whether another button
/// of the strip is beside it toward the window's end, and toward the title.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Joined {
    pub end: bool,
    pub title: bool,
}

impl Joined {
    /// The place of button `i` of `buttons` (from the window's end inwards). Ours (Hide) is a
    /// button of its own.
    pub(super) fn of(buttons: &[(CaptionButton, bool)], i: usize) -> Self {
        let in_strip = |i: usize| {
            buttons
                .get(i)
                .is_some_and(|(b, _)| *b != CaptionButton::ToTray)
        };
        if !in_strip(i) {
            return Joined::default();
        }
        Joined {
            end: i > 0 && in_strip(i - 1),
            title: in_strip(i + 1),
        }
    }
}

/// Mac OS X's amber and green for Minimize and Maximize beside Close's red.
fn aqua_face(b: CaptionButton) -> Color32 {
    match b {
        CaptionButton::Minimize => Color32::from_rgb(0xee, 0xae, 0x33),
        CaptionButton::Maximize => Color32::from_rgb(0x66, 0xb8, 0x44),
        _ => CLOSE_HOVER(),
    }
}

/// The tile of a button in its place `rc`, on whole pixels: `size` points (a zero width: its
/// place's), hung from the bar's top or centred in it.
pub(super) fn tile_in(rc: Rect, size: egui::Vec2, hang: bool, ppp: f32) -> Rect {
    let size = vec2(if size.x > 0.0 { size.x } else { rc.width() }, size.y);
    let tile = if hang {
        Rect::from_min_size(pos2(rc.center().x - size.x / 2.0, rc.top()), size)
    } else {
        Rect::from_center_size(rc.center(), size)
    };
    // From its corner, so every button of a bar comes out as wide and as high.
    let px = |v: f32| on_pixel(ppp, v);
    Rect::from_min_size(
        pos2(px(tile.min.x), px(tile.min.y)),
        vec2(px(size.x), px(size.y)),
    )
}

/// The boxes of a glyph made of straight bars (Minimize, Maximize, Restore) on the tile `tile`,
/// on whole pixels; none for Close (an X) and Hide (a picture). XP's sit low and to the left
/// with a thick top; Windows 7's are 2 points thick all round.
fn bars(b: CaptionButton, maximized: bool, era: Shine, tile: Rect, ppp: f32) -> Vec<Rect> {
    // Left, top, right and bottom in points, from the tile's corner (XP) or centre (7).
    type Bars = &'static [[f32; 4]];
    const XP_MINIMIZE: Bars = &[[5.0, 13.0, 12.0, 16.0]];
    const XP_MAXIMIZE: Bars = &[
        [5.0, 5.0, 16.0, 8.0],
        [5.0, 8.0, 6.0, 15.0],
        [15.0, 8.0, 16.0, 15.0],
        [5.0, 15.0, 16.0, 16.0],
    ];
    const XP_RESTORE: Bars = &[
        [8.0, 5.0, 16.0, 7.0],
        [15.0, 7.0, 16.0, 12.0],
        [13.0, 11.0, 15.0, 12.0],
        [5.0, 8.0, 13.0, 10.0],
        [5.0, 10.0, 6.0, 15.0],
        [12.0, 10.0, 13.0, 15.0],
        [5.0, 15.0, 13.0, 16.0],
    ];
    const MINIMIZE: Bars = &[[-5.0, 0.0, 5.0, 3.0]];
    const MAXIMIZE: Bars = &[
        [-5.0, -4.0, 5.0, -2.0],
        [-5.0, -2.0, -3.0, 2.0],
        [3.0, -2.0, 5.0, 2.0],
        [-5.0, 2.0, 5.0, 4.0],
    ];
    const RESTORE: Bars = &[
        [-2.0, -5.0, 5.0, -3.0],
        [3.0, -3.0, 5.0, 2.0],
        [-5.0, -2.0, 2.0, 0.0],
        [-5.0, 0.0, -3.0, 3.0],
        [0.0, 0.0, 2.0, 3.0],
        [-5.0, 3.0, 2.0, 5.0],
    ];
    let (from, bars) = match (era, b) {
        (Shine::Luna, CaptionButton::Minimize) => (tile.min, XP_MINIMIZE),
        (Shine::Luna, CaptionButton::Maximize) if maximized => (tile.min, XP_RESTORE),
        (Shine::Luna, CaptionButton::Maximize) => (tile.min, XP_MAXIMIZE),
        (Shine::Aero, CaptionButton::Minimize) => (glyph_centre(tile, ppp), MINIMIZE),
        (Shine::Aero, CaptionButton::Maximize) if maximized => (glyph_centre(tile, ppp), RESTORE),
        (Shine::Aero, CaptionButton::Maximize) => (glyph_centre(tile, ppp), MAXIMIZE),
        _ => return Vec::new(),
    };
    bars.iter()
        .map(|&[l, t, r, b]| {
            snap(
                ppp,
                Rect::from_min_max(from + vec2(l, t), from + vec2(r, b)),
            )
        })
        .collect()
}

/// An era theme's caption button in its place `rc`: a shaded tile with an edge, its own face at
/// rest (Close red; Mac OS X's amber and green beside it), lighter under the pointer and darker
/// pressed, its colour half gone while greyed or the window inactive (Mac OS X's graphite then);
/// the glyph light on it, outlined in Windows 7's, or Mac OS X's dark one shown only under the
/// pointer. There, our Hide button is a plain picture in the bar, as a toolbar's.
pub(super) fn button(
    ui: &Ui,
    resp: &Response,
    rc: Rect,
    (b, joined): (CaptionButton, Joined),
    era: Shine,
    (hover, pressed, enabled, active): (bool, bool, bool, bool),
    maximized: bool,
) {
    let p = ui.painter();
    let c = crate::theme::colors();
    let st = style();
    let ppp = ui.ctx().pixels_per_point();
    // One screen pixel (two from 150 %), in points: every edge and outline here.
    let line = ppp.round().max(1.0) / ppp;
    let bar = bar_colour(active);
    let lit = enabled && active;
    if era == Shine::Aqua && b == CaptionButton::ToTray {
        let at = glyph_centre(rc, ppp);
        let around = Rect::from_center_size(at, vec2(22.0, 22.0));
        if hover || pressed {
            let tint = if pressed {
                CAPTION_PRESSED()
            } else {
                CAPTION_HOVER()
            };
            p.rect_filled(around, 4.0, tint);
        }
        let ink = if lit {
            CAPTION_INK()
        } else {
            caption_ink_inactive()
        };
        b.glyph(ui, p, at, ink, maximized, 1.0, 1.0);
        show_focus(ui, resp, around);
        return;
    }
    let mut tile = tile_in(rc, st.tile, st.hang, ppp);
    let base = match era {
        // Graphite while the window isn't the active one, until the pointer is on it.
        Shine::Aqua if !active && !hover && !pressed => CAPTION_BUTTON(),
        Shine::Aqua => aqua_face(b),
        _ if b == CaptionButton::Close => CLOSE_HOVER(),
        _ => CAPTION_BUTTON(),
    };
    let base = if pressed {
        shade(base, -0.1)
    } else if hover {
        mix(base, c.gloss, 0.3)
    } else {
        base
    };
    let base = match era {
        _ if lit => base,
        // XP's stay blue and rose in a window that isn't the active one, half-way to its bar.
        Shine::Luna => mix(base, bar, 0.45),
        _ => mix(base, bar, 0.55),
    };
    // Windows 7's buttons are one strip: a button's edge is its neighbour's (one line between
    // them), only the strip's outer bottom corners round.
    let rtl = rtl();
    if joined.title {
        // One line wider toward the title, over the next button's edge.
        if rtl {
            tile.max.x += line;
        } else {
            tile.min.x -= line;
        }
    }
    let (top, bottom) = match era {
        Shine::Luna => (3.0, (3.0, 3.0)),
        Shine::Aero => {
            let round = |joined: bool| if joined { 0.0 } else { 4.0 };
            let (toward_title, toward_end) = (round(joined.title), round(joined.end));
            if rtl {
                (0.0, (toward_end, toward_title))
            } else {
                (0.0, (toward_title, toward_end))
            }
        }
        Shine::Aqua => {
            let r = tile.height() / 2.0;
            (r, (r, r))
        }
    };
    let corners = [top, top, bottom.0, bottom.1];
    fill_shaded_each(p, tile, corners, &era.stops(base, c.gloss));
    let edge = match era {
        Shine::Luna if lit => c.gloss,
        Shine::Luna => mix(c.gloss, bar, 0.35),
        Shine::Aero => shade(bar, -0.35),
        Shine::Aqua => shade(base, -0.2),
    };
    p.rect_stroke(
        tile,
        egui::CornerRadius {
            nw: top as u8,
            ne: top as u8,
            sw: bottom.0 as u8,
            se: bottom.1 as u8,
        },
        Stroke::new(line, edge),
        StrokeKind::Inside,
    );
    let at = glyph_centre(tile, ppp);
    let glyph = |by: egui::Vec2, ink: Color32, size: f32, width: f32| {
        let bars = bars(b, maximized, era, tile, ppp);
        if bars.is_empty() {
            b.glyph(ui, p, at + by, ink, maximized, size, width);
        }
        for bar in bars {
            solid(p, bar.translate(by), ink);
        }
    };
    match era {
        // XP's symbols stay solid white, active or not.
        Shine::Luna if enabled => glyph(egui::Vec2::ZERO, CLOSE_INK(), 0.95, 2.4),
        Shine::Luna => glyph(egui::Vec2::ZERO, CLOSE_INK().gamma_multiply(0.6), 0.95, 2.4),
        Shine::Aero => {
            let dark = mix(base, Color32::BLACK, 0.6);
            for by in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                glyph(vec2(by.0, by.1) * line, dark, 0.85, 2.0);
            }
            let ink = if lit {
                CLOSE_INK()
            } else {
                mix(CLOSE_INK(), base, 0.3)
            };
            glyph(egui::Vec2::ZERO, ink, 0.85, 2.0);
        }
        // Mac OS X shows its buttons' glyphs only under the pointer.
        Shine::Aqua if hover || pressed => {
            glyph(egui::Vec2::ZERO, shade(base, -0.45), 0.55, 1.6);
        }
        Shine::Aqua => {}
    }
    show_focus(ui, resp, tile);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(CaptionButton, bool); 4] = [
        (CaptionButton::Close, true),
        (CaptionButton::Maximize, true),
        (CaptionButton::Minimize, true),
        (CaptionButton::ToTray, true),
    ];

    /// Windows 7's strip joins the buttons that are there: one alone keeps both its corners.
    #[test]
    fn only_neighbours_are_joined() {
        let at = |buttons: &[(CaptionButton, bool)], i| {
            let j = Joined::of(buttons, i);
            (j.end, j.title)
        };
        assert_eq!(at(&ALL, 0), (false, true));
        assert_eq!(at(&ALL, 1), (true, true));
        assert_eq!(at(&ALL, 2), (true, false));
        assert_eq!(at(&ALL, 3), (false, false));
        assert_eq!(at(&ALL[..1], 0), (false, false));
    }

    /// A button's tile and its glyph's bars start and end on whole screen pixels at every
    /// scaling, and stay inside the tile.
    #[test]
    fn tiles_and_bars_are_on_whole_pixels() {
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let whole = |v: f32| ((v * ppp).round() - v * ppp).abs() < 0.01;
            for (era, size, hang) in [
                (Shine::Luna, vec2(21.0, 21.0), false),
                (Shine::Aero, vec2(0.0, 20.0), true),
                (Shine::Aqua, vec2(15.0, 15.0), false),
            ] {
                for x in [300.0, 323.0, 346.0, 373.0] {
                    let x = on_pixel(ppp, x);
                    let rc = Rect::from_min_size(pos2(x, 0.0), vec2(on_pixel(ppp, 27.0), 32.0));
                    let tile = tile_in(rc, size, hang, ppp);
                    let mut all = vec![tile];
                    for b in [CaptionButton::Minimize, CaptionButton::Maximize] {
                        for maximized in [false, true] {
                            let bars = bars(b, maximized, era, tile, ppp);
                            assert_eq!(bars.is_empty(), era == Shine::Aqua);
                            for bar in &bars {
                                assert!(tile.contains_rect(*bar), "{era:?} {ppp} {b:?} {bar}");
                            }
                            all.extend(bars);
                        }
                    }
                    for r in all {
                        let edges = [r.min.x, r.min.y, r.max.x, r.max.y];
                        assert!(edges.into_iter().all(whole), "{era:?} {ppp} {r}");
                    }
                }
            }
        }
    }

    /// Windows 7's bar falls smoothly: no two neighbouring rows of its glass far apart (a hard
    /// step showed across its middle), but the light and dark edges at its foot.
    #[test]
    fn the_glass_bar_has_no_step() {
        let stops = bar_stops(
            Shine::Aero,
            Color32::from_rgb(0x2a, 0x3a, 0x4f),
            Color32::WHITE,
        );
        for pair in stops.windows(2) {
            if pair[0].0 == pair[1].0 {
                assert!(pair[0].0 > 0.9, "a step at {}", pair[0].0);
            }
        }
    }
}
