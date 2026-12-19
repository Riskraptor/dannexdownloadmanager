//! The column headers, with IDM's behaviour: drag a border to resize (a double-click fits the
//! column), drag a header to move its column, click to sort, right-click to choose columns; and
//! beyond IDM, a funnel that opens the column's filter box. Each header is drawn with what it
//! shows besides its title (`header_parts`); a moved column's ghost follows the pointer.

use super::*;

/// What a header cell `width` wide draws besides its title (`title_w` wide): its filter funnel
/// and its sort arrow, each where there is room. The funnel shows while the pointer is over the
/// header (`hovered`) and always on a filtered column or one whose filter box is open
/// (`filtered`); the arrow on the sorted column. The title has the room first: what gives way
/// when it lacks some is a funnel only hovered, then the arrow, then a filtered column's funnel
/// (its header stays tinted); only then is the title cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderParts {
    pub funnel: bool,
    pub arrow: bool,
}

/// Room a funnel or the sort arrow takes in a header, and a header's padding (6 before the
/// title, 4 after the last part).
pub(super) const PART_W: f32 = 14.0;
pub(super) const HEADER_PAD: f32 = 10.0;

pub fn header_parts(
    width: f32,
    title_w: f32,
    sorted: bool,
    filtered: bool,
    hovered: bool,
) -> HeaderParts {
    let room = width - HEADER_PAD;
    let need = |p: HeaderParts| {
        title_w + if p.funnel { PART_W } else { 0.0 } + if p.arrow { PART_W } else { 0.0 }
    };
    let mut p = HeaderParts {
        funnel: filtered || hovered,
        arrow: sorted,
    };
    if need(p) > room && p.funnel && !filtered {
        p.funnel = false;
    }
    if need(p) > room && p.arrow {
        p.arrow = false;
    }
    if need(p) > room && p.funnel {
        p.funnel = false;
    }
    p
}
/// How far from a separator a press grabs it for resizing.
const GRIP: f32 = 4.0;
/// Pointer travel before a header press becomes a column drag.
const DRAG_START: f32 = 5.0;

#[derive(Clone, Copy)]
pub(super) enum HeaderDrag {
    /// Resizing column `col` (data slot) from `width` at pointer `x0`.
    Resize {
        col: usize,
        width: f32,
        x0: f32,
    },
    /// A press on column `col` at `x0`; becomes a move once it travels.
    Press {
        col: usize,
        x0: f32,
    },
    Move {
        col: usize,
        grab: f32,
    },
}

/// The column headers at one frame: their row's response to the pointer.
pub(super) struct Header {
    resp: egui::Response,
}

impl Header {
    /// The headers' row, at the top of the client area.
    fn rect(frame: &Frame) -> Rect {
        Rect::from_min_max(
            pos2(frame.cl, frame.ct),
            pos2(frame.rr + 1.0, frame.ct + header_h()),
        )
    }

    /// What header `c` (from `x0` to `x1`) shows besides its title (`header_parts`): the funnel
    /// only under the pointer or on a filtered column, the sort arrow on the sorted one, each
    /// where the title leaves room.
    fn parts(
        &self,
        st: &ListState,
        frame: &Frame,
        p: &egui::Painter,
        c: usize,
        x0: f32,
        x1: f32,
    ) -> HeaderParts {
        let hover_x = self.resp.hover_pos().map(english).map(|h| h.x);
        let hovered = hover_x.is_some_and(|h| h >= x0 && h <= x1) && st.drag.is_none();
        let title = crate::i18n::tc("column", TITLES[c]);
        let filtered = st.filters[c].is_some() || st.filter_open.is_some_and(|(fc, _)| fc == c);
        header_parts(
            x1 - x0 + 1.0,
            winui::text_width_font(p, frame.font.clone(), title),
            st.sort.is_some_and(|(sc, _)| sc == c),
            filtered,
            hovered,
        )
    }

    /// The pointer on the headers (`p`: the list's painter, to measure titles): a border
    /// dragged resizes its column, a double-click on one fits it, a header dragged moves its
    /// column, a click sorts by it (on its funnel, opens its filter box), a right-click asks for
    /// the column chooser; "Filter this column..." opens its box.
    pub(super) fn interact(
        ui: &mut Ui,
        st: &mut ListState,
        frame: &Frame,
        p: &egui::Painter,
        source: &dyn Rows,
        out: &mut ListResponse,
    ) -> Header {
        let Frame {
            outer,
            cl,
            ct,
            pointer,
            ..
        } = *frame;
        let h = Header {
            resp: ui.interact(
                screen(Self::rect(frame)),
                egui::Id::unique("list-header"),
                winui::pointer_drag(),
            ),
        };
        let hresp = &h.resp;
        let cols = frame.spans(st);
        let near_sep = |x: f32| {
            cols.iter()
                .find(|(_, _, x1)| (x - (x1 + 0.5)).abs() <= GRIP)
                .map(|s| s.0)
        };
        if let Some(pp) = hresp.hover_pos().map(english)
            && near_sep(pp.x).is_some()
        {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        // Resize or move is decided where the button went down: a drag is only recognised after the
        // pointer has travelled a few pixels, by then off a border's grip (user report 2026-10-29:
        // dragging a border moved the column instead of resizing it).
        if hresp.drag_started()
            && let Some(pp) = ui
                .input(|i| i.pointer.press_origin())
                .map(english)
                .or(pointer)
        {
            st.drag = match near_sep(pp.x) {
                Some(col) => Some(HeaderDrag::Resize {
                    col,
                    width: st.widths[col],
                    x0: pp.x,
                }),
                None => cols
                    .iter()
                    .find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
                    .map(|(col, _, _)| HeaderDrag::Press {
                        col: *col,
                        x0: pp.x,
                    }),
            };
        }
        if let (Some(drag), Some(pp)) = (st.drag, pointer) {
            match drag {
                HeaderDrag::Resize { col, width, x0 } => {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                    st.widths[col] = (width + pp.x - x0).round().max(min_width(col));
                }
                HeaderDrag::Press { col, x0 } if (pp.x - x0).abs() >= DRAG_START => {
                    let start = cols.iter().find(|s| s.0 == col).map_or(x0, |s| s.1);
                    st.drag = Some(HeaderDrag::Move {
                        col,
                        grab: x0 - start,
                    });
                }
                _ => {}
            }
        }
        // A double-click on a border fits the column to the widest of its title and cells (as in
        // Explorer).
        if hresp.double_clicked()
            && let Some(col) = pointer.and_then(|pp| near_sep(pp.x))
        {
            let cells = if col == 0 {
                &frame.name_font
            } else {
                &frame.cell_font
            };
            st.widths[col] = fit_width(p, &frame.font, cells, col, source);
            st.drag = None;
        }
        if hresp.drag_stopped() {
            if let (Some(HeaderDrag::Move { col, .. }), Some(pp)) = (st.drag, pointer) {
                move_column(st, &cols, col, pp.x);
            }
            st.drag = None;
        }
        // A click on a header's funnel (where it shows) opens its filter box instead of sorting.
        let funnel_hit = |st: &ListState, pp: Pos2| {
            cols.iter()
                .filter(|(c, x0, x1)| h.parts(st, frame, p, *c, *x0, *x1).funnel)
                .map(|(c, x0, x1)| {
                    (
                        *c,
                        funnel_rect(*x0, *x1, ct, h.parts(st, frame, p, *c, *x0, *x1).arrow),
                    )
                })
                .find(|(_, fr)| fr.contains(pp))
                .map(|(c, fr)| (c, fr.left_bottom()))
        };
        let funnel_click = hresp
            .clicked()
            .then_some(pointer)
            .flatten()
            .and_then(|pp| funnel_hit(st, pp));
        if let Some((col, at)) = funnel_click {
            st.filter_open = match st.filter_open {
                Some((c, _)) if c == col => None,
                _ => Some((
                    col,
                    pos2(at.x.min(outer.right() - FILTER_W), ct + header_h()),
                )),
            };
            st.filter_hscroll = st.hscroll;
        }
        if hresp.clicked()
            && funnel_click.is_none()
            && let Some(pp) = pointer
            && near_sep(pp.x).is_none()
            && let Some((col, ..)) = cols.iter().find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
        {
            // Ascending → descending → unsorted (order of addition).
            st.sort = match st.sort {
                Some((c, true)) if c == *col => Some((c, false)),
                Some((c, false)) if c == *col => None,
                _ => Some((*col, true)),
            };
            out.sort_changed = true;
        }
        if hresp.secondary_clicked() {
            out.header_context = ui.ctx().pointer_interact_pos();
            out.header_col = pointer.and_then(|pp| {
                cols.iter()
                    .find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
                    .map(|c| c.0)
            });
        }
        // "Filter this column..." (the header's menu, the keyboard's way): its box under its header,
        // as its funnel opens it.
        if let Some(col) = st.filter_for.take()
            && let Some((_, x0, x1)) = cols.iter().find(|c| c.0 == col).copied()
        {
            let fr = funnel_rect(x0, x1, ct, st.sort.is_some_and(|(c, _)| c == col));
            let at = fr.left().max(cl).min(outer.right() - FILTER_W);
            st.filter_open = Some((col, pos2(at, ct + header_h())));
            st.filter_hscroll = st.hscroll;
        }
        h
    }

    /// The headers drawn over the columns `cols` (`list_p`: the list's painter): the column
    /// under the pointer tinted (pressed while the button is held on it), the sorted one
    /// highlighted with its arrow, a filtered one tinted, the funnel where it shows, each title
    /// cut with "..." where narrow and whole under the pointer.
    pub(super) fn paint(
        &self,
        st: &ListState,
        frame: &Frame,
        list_p: &egui::Painter,
        cols: &[(usize, f32, f32)],
    ) {
        let Frame { cl, ct, rr, .. } = *frame;
        let font = &frame.font;
        let hresp = &self.resp;
        let p = list_p.with_clip_rect(screen(Self::rect(frame)));
        fill(&p, cl, ct, rr, ct + header_h() - 1.0, HEADER_BG());
        for (c, x0, x1) in cols {
            let hovered = hresp
                .hover_pos()
                .map(english)
                .is_some_and(|h| h.x >= *x0 && h.x <= *x1 && st.drag.is_none());
            // The column under the pointer, and pressed while the mouse button is held on it (as
            // Windows' headers); the shared tint (winui::subtle_fill).
            let state = match (hovered, hresp.is_pointer_button_down_on()) {
                (false, _) => winui::State::Normal,
                (true, false) => winui::State::Hot,
                (true, true) => winui::State::Pressed,
            };
            let tint = winui::subtle_fill(state, crate::theme::colors());
            let parts = self.parts(st, frame, list_p, *c, *x0, *x1);
            let sorted = st.sort.filter(|(sc, _)| sc == c);
            let filtered = st.filters[*c].is_some();
            // The sorted column's header is highlighted (and a filtered one's tinted, so a filtered
            // list is plain to see), under the pointer's tint.
            if sorted.is_some() {
                fill(
                    &p,
                    *x0,
                    ct,
                    x1 - 1.0,
                    ct + header_h() - 1.0,
                    tint.unwrap_or(SORTED_BG()),
                );
            } else if let Some(t) = tint {
                fill(&p, *x0, ct, x1 - 1.0, ct + header_h() - 1.0, t);
            }
            if filtered {
                fill(
                    &p,
                    *x0,
                    ct,
                    x1 - 1.0,
                    ct + header_h() - 1.0,
                    FILTER_ON().gamma_multiply(0.16),
                );
            }
            // The sort arrow at the cell's right edge (▲ ascending, ▼ descending), vertically
            // centred, where the title leaves it room.
            if let Some((_, asc)) = sorted
                && parts.arrow
            {
                let cx = x1 - 9.0;
                let mid = ct + (header_h() / 2.0).floor() - 2.0;
                for i in 0..4 {
                    let y = mid + if asc { i as f32 } else { 3.0 - i as f32 };
                    let half = i as f32;
                    fill(&p, cx - half, y, cx + half, y, SORT_ARROW());
                }
            }
            fill(&p, *x1, ct, *x1, ct + header_h() - 1.0, HEADER_SEP());
            // The funnel (beyond IDM, whose headers show only their titles): under the pointer, and
            // always on a filtered column (in the filter's colour) or one whose box is open; never
            // over the title (`header_parts`).
            let open = st.filter_open.is_some_and(|(fc, _)| fc == *c);
            if parts.funnel {
                let fr = funnel_rect(*x0, *x1, ct, parts.arrow);
                let color = if filtered {
                    FILTER_ON()
                } else if hovered || open {
                    SORT_ARROW()
                } else {
                    SORT_ARROW().gamma_multiply(0.45)
                };
                funnel(&p, fr, color);
            }
            let taken =
                if parts.funnel { PART_W } else { 0.0 } + if parts.arrow { PART_W } else { 0.0 };
            let full = crate::i18n::tc("column", TITLES[*c]);
            let label = winui::ellipsize(&p, font, full, x1 - x0 + 1.0 - HEADER_PAD - taken);
            // A cut title shows whole under the pointer; the one-letter Q says what it is.
            if hovered && st.drag.is_none() {
                let tip = if TITLES[*c] == "Q" {
                    // i18n: tooltip of the narrow "Q" column's title
                    Some(crate::i18n::tc("column", "Queue"))
                } else {
                    (label != full).then_some(full)
                };
                if let Some(tip) = tip {
                    hresp.clone().on_hover_text_at_pointer(tip);
                }
            }
            let clip = p.with_clip_rect(screen(Rect::from_x_y_ranges(
                *x0..=*x1,
                ct..=ct + header_h(),
            )));
            text_font(&clip, font.clone(), x0 + 6.0, ct + 15.0, &label, TEXT());
        }
    }
}

/// While a column is dragged: a translucent copy of its header follows the pointer, and a
/// 2 px mark shows where it will land.
pub(super) fn drag_ghost(ui: &Ui, st: &ListState, frame: &Frame, cols: &[(usize, f32, f32)]) {
    let ct = frame.ct;
    if let (Some(HeaderDrag::Move { col, grab }), Some(pp)) = (st.drag, frame.pointer) {
        let w = st.widths[col];
        let ghost = Rect::from_min_size(pos2(pp.x - grab, ct), egui::vec2(w, header_h()));
        let top = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("col-ghost"),
        ));
        top.rect_filled(screen(ghost), 0.0, crate::theme::colors().drag_ghost);
        text_font(
            &top,
            frame.font.clone(),
            ghost.left() + 6.0,
            ct + 15.0,
            crate::i18n::tc("column", TITLES[col]),
            TEXT(),
        );
        let mark = drop_x(cols, pp.x);
        fill(
            &top,
            mark - 1.0,
            ct,
            mark,
            ct + header_h() - 1.0,
            winui::accent(),
        );
    }
}

/// The width that shows column `col`'s title and every cell whole (its icon, its padding).
pub(super) fn fit_width(
    p: &egui::Painter,
    font: &egui::FontId,
    cell_font: &egui::FontId,
    col: usize,
    rows: &dyn Rows,
) -> f32 {
    let measure = |f: &egui::FontId, s: &str| winui::text_width_font(p, f.clone(), s);
    // The title, with room for the sort arrow and the filter funnel.
    let title = measure(font, crate::i18n::tc("column", TITLES[col])) + 6.0 + 24.0;
    let lead = if col == 0 { 22.0 } else { 6.0 };
    // The cells in their own font (View → Font): every row's, made for this once.
    let cells = (0..rows.len())
        .map(|i| {
            let r = rows.row(i);
            lead + measure(cell_font, &cell_text(col, crate::i18n::t(&r.cells[col]))) + 8.0
        })
        .fold(0.0, f32::max);
    match col {
        // The queue icon and the source chip have their own sizes.
        1 | SOURCE | STATE => DEFAULT_WIDTHS[col],
        _ => title.max(cells).ceil().max(min_width(col)),
    }
}

/// Where a column's funnel sits in its header: at the right, left of the sort chevron.
fn funnel_rect(x0: f32, x1: f32, ct: f32, arrow: bool) -> Rect {
    let right = x1 - if arrow { 18.0 } else { 4.0 };
    let left = (right - 12.0).max(x0 + 2.0);
    Rect::from_min_max(pos2(left, ct + 6.0), pos2(right, ct + header_h() - 6.0))
}

/// A small funnel: a triangle over a stem, in English rect `rc`.
fn funnel(p: &egui::Painter, rc: Rect, color: Color32) {
    let rc = winui::rect(rc);
    let (cx, top) = (rc.center().x, rc.top() + 1.0);
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(cx - 5.0, top),
            pos2(cx + 5.0, top),
            pos2(cx + 1.0, top + 5.0),
            pos2(cx - 1.0, top + 5.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
    winui::fill(p, cx - 1.0, top + 5.0, cx, top + 10.0, color);
}

/// The x of the column boundary nearest to `x` (where a dragged column would be inserted).
fn drop_x(cols: &[(usize, f32, f32)], x: f32) -> f32 {
    let mut best = cols.first().map_or(x, |c| c.1);
    for (_, x0, x1) in cols {
        for edge in [*x0, x1 + 1.0] {
            if (edge - x).abs() < (best - x).abs() {
                best = edge;
            }
        }
    }
    best
}

/// Move column `col` to the boundary nearest `x` (within the visible columns' order).
pub(super) fn move_column(st: &mut ListState, cols: &[(usize, f32, f32)], col: usize, x: f32) {
    let edge = drop_x(cols, x);
    // Insertion index among visible columns: number of columns whose start is left of the edge.
    let mut target = cols.iter().filter(|(_, x0, _)| *x0 < edge).count();
    let from = cols.iter().position(|c| c.0 == col).unwrap_or(0);
    if target > from {
        target -= 1;
    }
    let mut shown: Vec<usize> = cols.iter().map(|c| c.0).collect();
    let moved = shown.remove(from);
    shown.insert(target.min(shown.len()), moved);
    // Hidden columns keep their places beside the visible column before them (they move with
    // it), those before the first visible one stay first: each shows again where it was.
    let mut leading = Vec::new();
    let mut after: Vec<(usize, Vec<usize>)> = Vec::new();
    for &c in &st.order {
        if st.is_shown(c) {
            after.push((c, Vec::new()));
        } else if let Some((_, tail)) = after.last_mut() {
            tail.push(c);
        } else {
            leading.push(c);
        }
    }
    let mut order = leading;
    for v in shown {
        order.push(v);
        if let Some((_, tail)) = after.iter().find(|(c, _)| *c == v) {
            order.extend(tail);
        }
    }
    if order.len() == st.order.len() {
        st.order = order;
    }
}
