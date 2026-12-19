//! The Library's header. On its first page, the All view's controls in one row, as a desktop
//! window has them: what to show (a drop-down of All, Movies, Series, Music, Videos, Podcasts,
//! each with how many), the order (another), whether a show's episodes and an album's songs
//! share a tile, and a search box at the far end. On a show's, an album's or Continue watching's
//! page, the way back. Laid out in English coordinates and mirrored in a right-to-left
//! interface.

use egui::{Rect, Sense, Ui, pos2, vec2};

use crate::winui;

use super::filter::{Filter, SortBy};
use super::layout::{self, Page};
use super::view::ViewState;
use super::words;

/// The controls' height (the drop-downs', the search box's).
const ROW_H: f32 = 23.0;

/// Draw the header in `rc` and take its clicks; `counts`: how many files each filter lists.
pub fn bar(ui: &mut Ui, rc: Rect, st: &mut ViewState, counts: &[usize; 6]) {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let line = winui::rect(Rect::from_min_max(
        pos2(rc.left(), rc.bottom() - 1.0),
        rc.max,
    ));
    p.rect_filled(line, 0.0, c.grid);
    let mut x = rc.left() + layout::PAD;
    if st.page != Page::Home {
        let y = rc.top() + (rc.height() - 28.0) / 2.0;
        if chip(ui, &p, &mut x, y, words::back(), "library-back") {
            st.back();
        }
        return;
    }
    let y = rc.top() + (rc.height() - ROW_H) / 2.0;
    let q = &mut st.query;

    // What to show.
    let items: Vec<String> = Filter::ALL
        .iter()
        .map(|&f| words::filter_item(f, counts[f.index()]))
        .collect();
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let w = winui::combo_fit_width(&p, &items, 120.0, 240.0);
    let at = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, ROW_H)));
    if let Some(i) = winui::combo_light(ui, at, &items, q.filter.index(), true, "library-filter") {
        q.filter = Filter::ALL[i];
    }
    x += w + 8.0;

    // The order.
    let sorts: Vec<&str> = SortBy::ALL.iter().map(|&s| words::sort(s)).collect();
    let w = winui::combo_fit_width(&p, &sorts, 110.0, 220.0);
    let at = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, ROW_H)));
    if let Some(i) = winui::combo_light(ui, at, &sorts, q.sort.index(), true, "library-sort") {
        q.sort = SortBy::ALL[i];
    }
    x += w + 16.0;

    // The search box at the far end, the grouping between when there is room for it.
    let sw = (rc.width() * 0.28).clamp(150.0, 300.0);
    let box_rc = Rect::from_min_size(
        pos2((rc.right() - layout::PAD - sw).max(x), y),
        vec2(sw, ROW_H),
    );
    if box_rc.left() - x > 60.0 {
        let mut group = q.group;
        // A search lists the files themselves: grouping waits.
        winui::checkbox_light_until(
            ui,
            pos2(x, y + (ROW_H - 13.0) / 2.0),
            &mut group,
            words::group(),
            !q.searching(),
            Some(box_rc.left() - 12.0),
        );
        q.group = group;
    }
    let resp = winui::edit_light(ui, winui::rect(box_rc), &mut q.search, true, false);
    if q.search.is_empty() && !resp.has_focus() {
        winui::text(
            &p,
            box_rc.left() + 6.0,
            winui::baseline_in(box_rc.top(), box_rc.height()),
            &winui::ellipsize(&p, &winui::tahoma(), words::search_hint(), sw - 12.0),
            c.muted,
        );
    }
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        q.search.clear();
    }
}

/// The way back: a rounded chip with a chevron at English `x` (moved past it); true when
/// clicked.
pub(crate) fn chip(
    ui: &mut Ui,
    p: &egui::Painter,
    x: &mut f32,
    y: f32,
    label: &str,
    salt: &str,
) -> bool {
    let c = crate::theme::colors();
    let font = winui::tahoma();
    let lead = 14.0;
    let w = winui::text_width_font(p, font.clone(), label) + 28.0 + lead;
    let rc = Rect::from_min_size(pos2(*x, y), vec2(w, 28.0));
    *x += w + 6.0;
    let screen = winui::rect(rc);
    let resp = ui.interact(screen, egui::Id::unique(salt), Sense::click());
    winui::expose(&resp, egui::Role::Button, label, true, None);
    let fill = if resp.is_pointer_button_down_on() {
        Some(c.subtle_pressed)
    } else if resp.hovered() {
        Some(c.subtle_hot)
    } else {
        None
    };
    if let Some(f) = fill {
        p.rect_filled(screen, 14.0, f);
    } else {
        p.rect_stroke(
            screen,
            14.0,
            egui::Stroke::new(1.0, c.list_frame),
            egui::StrokeKind::Inside,
        );
    }
    // A chevron pointing back (left, or right in a right-to-left interface).
    let cx = winui::mx(rc.left() + 16.0);
    let d = if winui::rtl() { -1.0 } else { 1.0 };
    let s = egui::Stroke::new(1.5, c.text);
    let cy = rc.center().y;
    p.line_segment([pos2(cx + 3.0 * d, cy - 5.0), pos2(cx - 2.0 * d, cy)], s);
    p.line_segment([pos2(cx - 2.0 * d, cy), pos2(cx + 3.0 * d, cy + 5.0)], s);
    let baseline = winui::baseline_in(rc.top(), rc.height());
    winui::text_font(p, font, rc.left() + 14.0 + lead, baseline, label, c.text);
    resp.clicked()
}
