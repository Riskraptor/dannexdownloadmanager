//! The kinds' buttons over Link grabber's list: "All" and each kind of file the links have, with
//! its count; a click (or Alt+1 to Alt+9) shows that kind only.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use super::{ACCENT, CHIP, CHIP_EDGE, CHIPS_Y, M, ON_ACCENT};
use crate::grabber::{Grabber, Kind};
use crate::winui::{self, LIGHT_TEXT, text};

const CHIP_H: f32 = 24.0;

/// The buttons from `o`, in a window `wide`; `key`: the one a key chose.
pub(super) fn show(g: &mut Grabber, ui: &mut Ui, o: Pos2, wide: f32, key: Option<Option<Kind>>) {
    let p = ui.painter().clone();
    let counts = g.kind_counts();
    let all: usize = counts.iter().sum();
    // i18n: Link grabber: the filter button showing links of every kind
    let all_label = crate::i18n::t("All");
    // Every kind the links have, and the one shown even when the search leaves none of it.
    let items: Vec<(Option<Kind>, &str, usize)> = std::iter::once((None, all_label, all))
        .chain(
            Kind::ALL
                .iter()
                .filter(|k| counts[**k as usize] > 0 || g.filter == Some(**k))
                .map(|k| (Some(*k), crate::i18n::t(k.label()), counts[*k as usize])),
        )
        .collect();
    let count_text = |n: usize| crate::i18n::integer(n as u64);
    // Each one's width: its name and its count with room around them; made narrower together
    // when a language's names don't fit in one row.
    let natural = |pad: f32| -> Vec<f32> {
        items
            .iter()
            .map(|(_, label, n)| {
                (pad * 2.0
                    + winui::text_width(&p, label)
                    + 6.0
                    + winui::text_width(&p, &count_text(*n)))
                .ceil()
            })
            .collect()
    };
    let room = wide - 2.0 * M;
    let gap = 6.0;
    let mut pad = 10.0;
    let mut widths = natural(pad);
    let need = |w: &[f32]| w.iter().sum::<f32>() + gap * (w.len() - 1) as f32;
    if need(&widths) > room {
        pad = 6.0;
        widths = natural(pad);
    }
    let squeeze = if need(&widths) > room {
        (room - gap * (widths.len() - 1) as f32) / widths.iter().sum::<f32>()
    } else {
        1.0
    };
    let mut x = o.x + M;
    let y = o.y + CHIPS_Y;
    for ((kind, label, count), w) in items.iter().zip(widths) {
        let w = if squeeze < 1.0 {
            (w * squeeze).floor()
        } else {
            w
        };
        let chip = Rect::from_min_size(pos2(x, y), vec2(w, CHIP_H));
        x += w + gap;
        let chosen = g.filter == *kind;
        let n = kind.map_or(0, |k| k as usize + 1);
        let resp = ui.interact(
            winui::rect(chip),
            ui.scope_id().with(("grabber-chip", n)),
            Sense::click(),
        );
        let state = winui::State::of(&resp, true);
        let (fill_c, ink, count_ink) = if chosen {
            (ACCENT(), ON_ACCENT(), ON_ACCENT())
        } else {
            let c = crate::theme::colors();
            let f = winui::subtle_fill(state, c).unwrap_or(CHIP());
            (f, LIGHT_TEXT(), winui::MUTED())
        };
        let shape = winui::rect(chip);
        p.rect_filled(shape, CHIP_H / 2.0, fill_c);
        if !chosen {
            p.rect_stroke(
                shape,
                CHIP_H / 2.0,
                egui::Stroke::new(1.0, CHIP_EDGE()),
                egui::StrokeKind::Inside,
            );
        }
        let base = y + 16.0;
        let tx = chip.left() + pad;
        let label_w = winui::text_width(&p, label);
        let count_s = count_text(*count);
        let count_w = winui::text_width(&p, &count_s);
        let label_room = (chip.right() - pad - count_w - 6.0 - tx).max(10.0);
        let shown = if label_w > label_room + 0.5 {
            winui::ellipsize(&p, &winui::tahoma(), label, label_room)
        } else {
            (*label).to_owned()
        };
        let drawn = text(&p, tx, base, &shown, ink);
        let after = tx + drawn.width().min(label_room) + 6.0;
        text(&p, after, base, &count_s, count_ink);
        winui::expose(&resp, egui::Role::RadioButton, label, true, Some(chosen));
        let resp = if shown != *label {
            resp.on_hover_text(*label)
        } else {
            resp
        };
        if resp.clicked() {
            g.set_filter(*kind);
        }
    }
    if let Some(kind) = key {
        g.set_filter(kind);
    }
}
