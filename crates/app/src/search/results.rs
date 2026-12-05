//! The results: a header of columns (a click sorts by one, again the other way; the first
//! click on Name after a search is by name, the search's own order is "best match"), and the
//! rows, each its type's icon, name, size, files, seeds and when it was found. Only the rows in
//! view are drawn ([`winui::row_list`]); the keys move along them, Enter adds the selected one.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};
use mdm_search::{Hit, Kind, Order};

use crate::winui;

use super::words;

pub const HEADER_H: f32 = 24.0;
pub const ROW_H: f32 = 24.0;

/// The columns after the name, from the right edge in: (order, English width). They read Name,
/// Size, Seeds, Found.
const COLUMNS: [(Order, f32); 3] = [
    (Order::Added, 100.0),
    (Order::Seeds, 64.0),
    (Order::Size, 84.0),
];

/// A row's bones while a search is on its way (item 27): its type's icon and name, then its
/// size, seeds and when it was found, each ending where its column's text ends.
const BONES: [crate::loading::Col; 5] = {
    use crate::loading::Col;
    [
        Col::icon(6.0, 16.0),
        Col::text(6.0 + crate::fileicons::INDENT, 340.0),
        Col::end(173.0, 46.0),
        Col::end(109.0, 22.0),
        Col::end(9.0, 56.0),
    ]
};

/// The rows to come in the table in `rc` (English, its header drawn by [`show`]), faded in
/// by `alpha`.
pub fn skeleton(ui: &Ui, rc: Rect, alpha: f32) {
    let list = Rect::from_min_max(pos2(rc.left(), rc.top() + HEADER_H), rc.max);
    crate::loading::rows(
        ui,
        ui.painter(),
        winui::rect(list),
        ROW_H,
        &BONES,
        crate::theme::colors().list,
        alpha,
    );
}

fn title(o: Order) -> &'static str {
    match o {
        // i18n: Search: the results' column of the torrents' names (a click sorts by it)
        Order::Name => crate::i18n::tc("column", "Name"),
        // i18n: Search: the results' column of the torrents' sizes (a click sorts by it)
        Order::Size => crate::i18n::tc("column", "Size"),
        // i18n: Search: the results' column of how many computers have the whole torrent, as the DHT last said (a click sorts by it)
        Order::Seeds => crate::i18n::tc("column", "Seeds"),
        // i18n: Search: the results' column of when DDM found the torrent on the DHT (a click sorts by it)
        Order::Added => crate::i18n::tc("column", "Found"),
        Order::Relevance => "",
    }
}

/// A representative file name for a kind's icon.
pub fn icon_name(h: &Hit) -> crate::fileicons::Kind<'_> {
    use crate::fileicons::Kind as F;
    match h.kind {
        Kind::Video => F::File("a.mp4"),
        Kind::Audio => F::File("a.mp3"),
        Kind::Software => F::File("a.exe"),
        Kind::Document => F::File("a.pdf"),
        Kind::Image => F::File("a.jpg"),
        Kind::Archive => F::File("a.zip"),
        Kind::Other if h.files > 1 => F::Folder,
        Kind::Other => F::File(&h.name),
    }
}

/// What the rows asked for this frame.
#[derive(Default)]
pub struct Events {
    /// The selection moved to this row.
    pub picked: Option<usize>,
    /// Double-click or Enter on this row: Add torrent.
    pub open: Option<usize>,
    /// Right-click on this row at this point.
    pub context: Option<(usize, Pos2)>,
    /// A column's title was clicked: sort by it.
    pub sort: Option<Order>,
}

/// The table in `rc` (English): its header and rows.
pub fn show(
    ui: &mut Ui,
    rc: Rect,
    hits: &[Hit],
    rows: &mut winui::RowList,
    order: Order,
    descending: bool,
    now: i64,
) -> Events {
    let mut ev = Events::default();
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    // Where each column starts (English): the name takes what the others leave.
    let bar = crate::scrollbar::THICK;
    let right = rc.right()
        - 1.0
        - if hits.len() as f32 * ROW_H > rc.height() - HEADER_H {
            bar
        } else {
            0.0
        };
    let mut edges = Vec::new();
    let mut x = right;
    for (o, w) in COLUMNS.iter() {
        x -= w;
        edges.push((*o, x, x + w));
    }
    let name_end = x;
    edges.push((Order::Name, rc.left() + 1.0, name_end));

    // The header.
    let header = Rect::from_min_size(rc.min, vec2(rc.width(), HEADER_H));
    p.rect_filled(winui::rect(header), 0.0, c.list);
    p.rect_filled(
        winui::rect(Rect::from_min_max(
            pos2(header.left(), header.bottom() - 1.0),
            header.max,
        )),
        0.0,
        c.grid,
    );
    for (o, a, b) in &edges {
        let cell = Rect::from_min_max(pos2(*a, header.top()), pos2(*b, header.bottom()));
        let resp = ui.interact(
            winui::rect(cell),
            egui::Id::unique(("search-col", format!("{o:?}"))),
            Sense::click(),
        );
        let label = title(*o);
        winui::expose(&resp, egui::Role::ColumnHeader, label, true, None);
        if resp.hovered() {
            p.rect_filled(winui::rect(cell), 0.0, c.subtle_hot);
        }
        let base = winui::baseline_in(cell.top(), cell.height());
        let sorted = order == *o;
        let ink = if sorted { c.text } else { c.muted };
        let numeric = *o != Order::Name;
        if numeric {
            winui::text_right(&p, cell.right() - 8.0, base, label, ink);
        } else {
            winui::text(&p, cell.left() + 8.0, base, label, ink);
        }
        if sorted {
            // The sort's arrow, by the title.
            let w = winui::text_width(&p, label);
            let ax = if numeric {
                cell.right() - 8.0 - w - 10.0
            } else {
                cell.left() + 8.0 + w + 6.0
            };
            // Down while the biggest, newest or last name is first.
            let down = if *o == Order::Name {
                descending
            } else {
                !descending
            };
            arrow(&p, ax, cell.center().y, down);
        }
        if resp.clicked() {
            ev.sort = Some(*o);
        }
    }

    // The rows.
    let list = Rect::from_min_max(pos2(rc.left(), header.bottom()), rc.max);
    // i18n: Search: what a screen reader calls the list of results
    rows.name = crate::i18n::t("Results");
    let re = winui::row_list(
        ui,
        "search-results",
        winui::rect(list),
        hits.len(),
        ROW_H,
        rows,
        |ui, clip, i, row, look| {
            let h = &hits[i];
            let base = row.top() + 16.0;
            let dim = |col| if look.selected { look.ink } else { col };
            look.name = format!("{}, {}", h.name, crate::model::size(h.size));
            crate::fileicons::paint_at(
                ui,
                clip,
                icon_name(h),
                pos2(row.left() + 6.0, row.top() + 4.0),
                16.0,
            );
            // A source's result says where it came from, at the end of its name's place.
            let mut name_room = name_end - 8.0;
            if let Some(src) = &h.source {
                let tag = crate::i18n::isolate(src);
                winui::text_right(clip, name_end - 8.0, base, &tag, dim(c.muted));
                // In English coordinates (the drawn rect is the screen's, mirrored in RTL).
                name_room = name_end - 8.0 - winui::text_width(clip, &tag) - 10.0;
            }
            winui::text_fit(
                clip,
                row.left() + 6.0 + crate::fileicons::INDENT,
                base,
                &crate::i18n::isolate(&h.name),
                look.ink,
                name_room,
            );
            for (o, a, b) in &edges {
                let text = match o {
                    Order::Size => crate::model::size(h.size),
                    Order::Seeds => h
                        .seeds
                        .map(|s| crate::i18n::integer(s.into()))
                        .unwrap_or_else(|| "\u{2014}".to_owned()),
                    Order::Added => words::ago(h.added, now),
                    _ => continue,
                };
                let _ = a;
                winui::text_right(clip, b - 8.0, base, &text, dim(c.muted));
            }
        },
    );
    ev.picked = re.picked;
    ev.open = re.double_clicked.or(re.entered);
    ev.context = re.context;
    ev
}

/// The sort's little triangle at English (`x`, `y`): pointing up or down.
fn arrow(p: &egui::Painter, x: f32, y: f32, down: bool) {
    let c = crate::theme::colors();
    let sx = winui::mx(x);
    let (a, b) = if down { (-2.0, 2.0) } else { (2.0, -2.0) };
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(sx - 4.0, y + a),
            pos2(sx + 4.0, y + a),
            pos2(sx, y + b * 1.5),
        ],
        c.muted,
        egui::Stroke::NONE,
    ));
}

/// The order and direction after a click on column `o`: a new column takes its natural way
/// (names A to Z, the biggest, newest and best seeded first); the same one again turns it.
pub fn sorted_by(current: (Order, bool), o: Order) -> (Order, bool) {
    if current.0 == o {
        (o, !current.1)
    } else {
        (o, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_turns_the_order() {
        let start = (Order::Relevance, false);
        assert_eq!(sorted_by(start, Order::Size), (Order::Size, false));
        assert_eq!(
            sorted_by((Order::Size, false), Order::Size),
            (Order::Size, true)
        );
        assert_eq!(
            sorted_by((Order::Size, true), Order::Name),
            (Order::Name, false)
        );
    }
}
