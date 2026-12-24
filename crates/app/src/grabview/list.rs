//! Link grabber's list: its column titles (each sorts by its column) and its rows, one or several
//! chosen by keys and pointer (Ctrl and Shift as in Explorer): a chosen row's box ticks them all,
//! Space too; Delete takes them out; a split archive's or a site's row opens and closes (its
//! arrow, a double-click, Left / Right).

use std::collections::HashSet;

use egui::{Rect, Ui, pos2, vec2};

use super::{HEADER_SEP, LIST_HEAD, LIST_LINE, SORT_ARROW, SORTED};
use crate::grabber::{Col, Grabber, Row};
use crate::winui::{self, fill_l as fill, text};

pub(super) const HEADER_H: f32 = 24.0;
/// Between a cell's text and the column's edge, on both sides.
pub(super) const CELL_PAD: f32 = 8.0;

/// A column's place in the list (English x from the list's inner left), its title and whether
/// its text ends at its right (sizes).
pub(super) struct Column {
    pub(super) col: Col,
    pub(super) left: f32,
    pub(super) right: f32,
    title: &'static str,
    end: bool,
}

/// The Size column's width for sizes, and the widest it gets for what it says of links without one.
const SIZE_W: (f32, f32) = (108.0, 190.0);

/// How wide the longest short answer of a look-up is ([`crate::grabber::short_texts`]).
fn widest(p: &egui::Painter) -> f32 {
    crate::grabber::short_texts()
        .map(|s| winui::text_width(p, &s).ceil())
        .fold(0.0, f32::max)
}

/// The columns, laid out for the list's inner width `w`: the sizes' is as wide as the longest
/// short answer (`widest`) needs; the names, the texts and the addresses (what is left) share the
/// rest.
pub(super) fn columns(w: f32, widest: f32) -> [Column; 4] {
    let name = (w * 0.392).round();
    // A cell's margins, and a pixel for the text's last.
    let size = name + (widest + 2.0 * CELL_PAD + 1.0).clamp(SIZE_W.0, SIZE_W.1);
    let words = size + (w * 0.218).round();
    [
        Column {
            col: Col::Name,
            left: 0.0,
            right: name,
            // i18n: column title: file name
            title: crate::i18n::mark("Name"),
            end: false,
        },
        Column {
            col: Col::Size,
            left: name,
            right: size,
            // i18n: column title: file size
            title: crate::i18n::mark("Size"),
            end: true,
        },
        Column {
            col: Col::Text,
            left: size,
            right: words,
            // i18n: Link grabber: column title: the words the page shows for the link (its text, a picture's description)
            title: crate::i18n::mark("Link text"),
            end: false,
        },
        Column {
            col: Col::Address,
            left: words,
            right: w,
            // i18n: Link grabber: column title: the link's web address (URL)
            title: crate::i18n::mark("Address"),
            end: false,
        },
    ]
}

pub(super) fn show(g: &mut Grabber, ui: &mut Ui, list: Rect) {
    let p = ui.painter().clone();
    winui::solid(&p, winui::rect(list), winui::FIELD_EDGE());
    let inner = list.shrink(1.0);
    p.rect_filled(winui::rect(inner), 0.0, winui::FIELD());
    let head = Rect::from_min_size(inner.min, vec2(inner.width(), HEADER_H));
    header(g, ui, head);
    let body = Rect::from_min_max(pos2(inner.left(), head.bottom()), inner.max);
    let rows: Vec<Row> = g.rows().to_vec();
    if rows.is_empty() {
        empty(g, ui, body);
        return;
    }
    // The selection follows its row through changes (sorting, filtering, links arriving).
    if let Some(sel) = g.selected_row {
        g.rows.selected = rows.iter().position(|r| *r == sel);
    }
    if !g.picked_rows.is_empty() {
        let chosen: HashSet<Row> = g.picked_rows.iter().copied().collect();
        let at = |(k, row): (usize, &Row)| chosen.contains(row).then_some(k);
        g.picks.set(rows.iter().enumerate().filter_map(at));
    }
    // i18n: what a screen reader calls Link grabber's list
    g.rows.name = crate::i18n::t("Links");
    let row_h = g.row_h;
    let cols = columns(inner.width() - crate::scrollbar::THICK, widest(&p));
    let arrows = rows.iter().any(|r| !matches!(r, Row::Link(_)));
    let mut acts = super::rows::Acts::default();
    let mut st = g.rows;
    let mut picks = std::mem::take(&mut g.picks);
    // The painter reads the model as it is (the rows were made above), only for the rows it
    // draws.
    let model: &Grabber = g;
    let ev = winui::row_list_many(
        ui,
        "grabber-list",
        winui::rect(body.expand(1.0)),
        rows.len(),
        row_h,
        &mut st,
        (&mut picks, false),
        |ui, clip, k, row, look| {
            super::rows::paint(
                model, &cols, arrows, ui, clip, rows[k], row, look, &mut acts,
            );
        },
    );
    g.rows = st;
    g.picks = picks;
    g.picked_rows = g
        .picks
        .rows()
        .filter_map(|k| rows.get(k).copied())
        .collect();
    if let Some(k) = ev.space.or(ev.double_clicked) {
        match rows[k] {
            Row::Site(_) | Row::Set(_) if ev.double_clicked == Some(k) => acts.flip = Some(rows[k]),
            row => acts.toggle = Some(row),
        }
    }
    if ev.delete.is_some() {
        // The row under them is chosen next, the one over them at the list's end.
        let after = g.picks.rows().last().map_or(0, |k| k + 1);
        let next = if after < rows.len() {
            Some(after)
        } else {
            (0..rows.len()).rev().find(|k| !g.picks.has(*k))
        };
        for row in std::mem::take(&mut g.picked_rows) {
            g.remove(row);
        }
        g.rows.selected = next;
        g.picked_rows = next.map(|k| rows[k]).into_iter().collect();
    }
    g.selected_row = g.rows.selected.and_then(|k| rows.get(k).copied());
    if ev.focused {
        keys(g, ui, &rows, &mut acts);
    }
    if let Some(row) = acts.flip {
        g.flip_row(row);
    }
    if let Some((k, on)) = acts.extract {
        g.set_extract(k, on);
    }
    if let Some(row) = acts.toggle {
        // The box of a row chosen with others ticks them all.
        let chosen = std::mem::take(&mut g.picked_rows);
        if chosen.len() > 1 && chosen.contains(&row) {
            g.tick_rows(row, &chosen);
        } else {
            g.tick_row(row);
        }
        g.picked_rows = chosen;
    }
}

/// A browser with DDM's extension is open, its line to DDM too, and the extension is one that
/// reads the open tabs (an older one, the browser not updated yet, takes no notice): its tabs can
/// be asked for.
fn browsers_hear() -> bool {
    mdm_ipc::session::tab_readers() > 0
}

/// The list with nothing in it: why, and what can be done about it.
fn empty(g: &mut Grabber, ui: &mut Ui, body: Rect) {
    let p = ui.painter().clone();
    let pages = g.hidden() as u64;
    let hidden = pages > 0 && g.filter.is_none() && g.search.trim().is_empty();
    let note = if g.links.is_empty() && g.reading_tabs() {
        // i18n: Link grabber, while it is empty and the browser's open tabs are being read for their links
        crate::i18n::t("Reading the browser's open tabs...").to_owned()
    } else if g.links.is_empty() && g.has_tabs() {
        // i18n: Link grabber, while it is empty: no page open in the browser has a link
        crate::i18n::t("No link was found in the open tabs.").to_owned()
    } else if g.links.is_empty() {
        // i18n: Link grabber, while it is empty
        crate::i18n::t("Paste links here (Ctrl+V), or send a page's links from the browser.")
            .to_owned()
    } else if let Some(reading) = super::reading_text(g) {
        reading
    } else if hidden && g.looks_at_given() {
        crate::i18n::t("Checking...").to_owned()
    } else if hidden {
        // i18n: Link grabber, when all the page's links ({n} of them) are hidden by "Hide web pages"
        let text = crate::i18n::tn(
            pages,
            "The {n} link here leads to a web page, not to a file or a video.",
            "The {n} links here lead to web pages, not to files or videos.",
        );
        crate::i18n::fmt(&text, &[("n", &crate::i18n::integer(pages))])
    } else {
        // i18n: Link grabber, when no link is found by the search or shown by the kind chosen
        crate::i18n::t("No links match the search or the kind of file chosen.").to_owned()
    };
    let middle = |s: &str| body.center().x - winui::text_width(&p, s) / 2.0;
    let mut y = body.center().y + 4.0;
    text(&p, middle(&note), y, &note, winui::MUTED());
    y += 26.0;
    if g.links.is_empty() && !g.reading_tabs() && browsers_hear() {
        // i18n: a link in Link grabber's empty list: finds the links in every tab open in the web browsers
        let tabs = crate::i18n::mark("Get the links of the browser's open tabs");
        let x = middle(crate::i18n::t(tabs));
        g.ask_tabs = winui::link(ui, &p, x, y, tabs, "grabber-open-tabs");
    }
    if !hidden {
        return;
    }
    // i18n: a link in Link grabber's empty list: shows the links to web pages after all
    let show = crate::i18n::mark("Show the web pages");
    let x = middle(crate::i18n::t(show));
    if winui::link(ui, &p, x, y, show, "grabber-show-pages") {
        g.set_hide_pages(false);
    }
}

/// The column titles: each a button that sorts by its column (again: the other way; a third
/// time: the page's order).
fn header(g: &mut Grabber, ui: &mut Ui, head: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(winui::rect(head), 0.0, LIST_HEAD());
    fill(
        &p,
        head.left(),
        head.bottom() - 1.0,
        head.right() - 1.0,
        head.bottom() - 1.0,
        LIST_LINE(),
    );
    let lx = head.left();
    let cols = columns(head.width() - crate::scrollbar::THICK, widest(&p));
    for (n, c) in cols.iter().enumerate() {
        let cell = Rect::from_min_max(
            pos2(lx + c.left, head.top()),
            pos2(lx + c.right, head.bottom() - 1.0),
        );
        let resp = ui.interact(
            winui::rect(cell),
            ui.scope_id().with(("grabber-head", n)),
            winui::pointer_only(),
        );
        let sorted = g.sort.filter(|(s, _)| *s == c.col);
        let state = winui::State::of(&resp, true);
        if sorted.is_some() {
            p.rect_filled(winui::rect(cell), 0.0, SORTED());
        }
        if let Some(f) = winui::subtle_fill(state, crate::theme::colors()) {
            p.rect_filled(winui::rect(cell), 0.0, f);
        }
        let title = crate::i18n::t(c.title);
        let base = head.top() + 16.0;
        let arrow_room = if sorted.is_some() { 16.0 } else { 0.0 };
        if c.end {
            winui::text_right(
                &p,
                cell.right() - 8.0 - arrow_room,
                base,
                title,
                winui::TEXT(),
            );
        } else {
            let left = if c.col == Col::Name {
                cell.left() + 28.0
            } else {
                cell.left() + 8.0
            };
            let shown = winui::ellipsize(
                &p,
                &winui::tahoma(),
                title,
                cell.right() - left - 8.0 - arrow_room,
            );
            text(&p, left, base, &shown, winui::TEXT());
        }
        if let Some((_, down)) = sorted {
            let cx = cell.right() - 10.0;
            let mid = head.top() + (HEADER_H / 2.0).floor() - 2.0;
            for i in 0..4 {
                let y = mid + if down { 3.0 - i as f32 } else { i as f32 };
                let half = i as f32;
                fill(&p, cx - half, y, cx + half, y, SORT_ARROW());
            }
        }
        if n + 1 < cols.len() {
            fill(
                &p,
                cell.right(),
                head.top() + 4.0,
                cell.right(),
                head.bottom() - 5.0,
                HEADER_SEP(),
            );
        }
        winui::expose(&resp, egui::Role::ColumnHeader, title, true, None);
        if resp.clicked() {
            g.sort_by(c.col);
        }
    }
}

/// The list's own keys while it has them: Left / Right close and open the selected row, Ctrl+C
/// copies its address, typing goes to the row whose name starts so.
fn keys(g: &mut Grabber, ui: &Ui, rows: &[Row], acts: &mut super::rows::Acts) {
    if let Some(row) = g.selected_row {
        let right = winui::take_key(ui, egui::Key::ArrowRight);
        let left = winui::take_key(ui, egui::Key::ArrowLeft);
        if !matches!(row, Row::Link(_)) {
            let open = g.row_open(row);
            if (right && !open) || (left && open) {
                acts.flip = Some(row);
            }
        }
        let copy = ui.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, egui::Key::C));
        if copy {
            let address = |row: &Row| match row {
                Row::Link(i) => Some(g.links[*i].address().to_string()),
                _ => None,
            };
            let all: Vec<String> = g.picked_rows.iter().filter_map(address).collect();
            if !all.is_empty() {
                ui.ctx().copy_text(all.join("\n"));
            }
        }
    }
    // Each row's name read only when something was typed (thousands of rows).
    let (sets, sites, links) = (&g.sets, &g.sites, &g.links);
    let name = |k: usize| match rows[k] {
        Row::Site(n) => sites[n].name.clone(),
        Row::Set(n) => sets[n].name.clone(),
        Row::Link(i) => links[i].name.clone(),
    };
    if g.rows.type_to(ui, "grabber-list", rows.len(), name) {
        g.selected_row = g.rows.selected.and_then(|k| rows.get(k).copied());
        g.picked_rows = g.selected_row.into_iter().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At the window's first size the columns are where they always were, and wider or narrower
    /// they still share the list without a gap.
    #[test]
    fn the_columns_share_the_list() {
        let first = columns(918.0, 0.0);
        assert!((first[0].right - 360.0).abs() <= 1.0);
        assert!((first[2].right - 668.0).abs() <= 1.0);
        for w in [760.0, 918.0, 1600.0] {
            for widest in [0.0, 130.0, 900.0] {
                let cols = columns(w, widest);
                assert_eq!(cols[3].right, w);
                for k in 1..4 {
                    assert_eq!(cols[k].left, cols[k - 1].right);
                    assert!(cols[k].right - cols[k].left >= 100.0, "{w} {widest}");
                }
            }
        }
    }

    /// What the Size column says of a link without a size is never cut: it is as wide as its
    /// longest short answer (`a_failure_says_its_advice` keeps those the ones it is given).
    #[test]
    fn the_size_column_holds_its_longest_answer() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        winui::install_fonts(&mut fonts, None);
        ctx.set_fonts(fonts);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let p = ui.painter();
            let longest = widest(p);
            let size = &columns(918.0, longest)[1];
            let room = size.right - size.left - 2.0 * CELL_PAD;
            for s in crate::grabber::short_texts() {
                assert!(winui::text_width(p, &s) <= room, "{s}");
            }
            // Wider than for sizes alone: what is tested is there.
            assert!(longest > SIZE_W.0 - 2.0 * CELL_PAD, "{longest}");
        });
        out.textures_delta.clear();
    }
}
