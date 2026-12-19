//! The rows' area: scrolled (the wheel's glide, the keys, Find, a screen reader), its rows made
//! only when drawn and exposed to screen readers, then painted cell by cell (the selection, the
//! focus outline, the file's icon, the Source chip, the grid).

use super::*;

/// The rows' area at one frame, once scrolled: where it is, its response to the pointer, and
/// which rows show where.
pub(super) struct Body {
    /// The rows' area (under the header, inside the scroll bars), English, and its top.
    pub(super) rect: Rect,
    pub(super) top: f32,
    pub(super) resp: egui::Response,
    /// The list's painter, clipped to the rows' area.
    pub(super) painter: egui::Painter,
    /// Fully visible rows; the list scrolls until the last one is fully shown.
    pub(super) page_rows: f32,
    pub(super) max_scroll: f32,
    /// The first row in view, how far its top is above the area's (whole screen pixels), and
    /// the scroll the rows are drawn at.
    pub(super) first: usize,
    pub(super) offset: f32,
    pub(super) shown_scroll: f32,
    /// The rows drawn (the last part-shown), and a page of whole rows.
    pub(super) visible: usize,
    pub(super) page: usize,
    /// A screen reader reads the list: the rows out of view are there for it too.
    pub(super) a11y: bool,
    /// Screen pixels per point.
    pub(super) ppp: f32,
    /// The right edge of the last shown column.
    pub(super) last_right: f32,
}

/// A row's node for screen readers.
fn row_id(idx: usize) -> egui::Id {
    egui::Id::unique(("download-row", idx))
}

impl Body {
    /// The rows' area under the header, scrolled for this frame before anything is drawn: by
    /// the wheel, by a row asked into view (Find, the keys, a screen reader), kept in range.
    pub(super) fn new(
        ui: &mut Ui,
        st: &mut ListState,
        frame: &Frame,
        p: &egui::Painter,
        cols: &[(usize, f32, f32)],
        focus: Option<usize>,
        out: &mut ListResponse,
    ) -> Body {
        let Frame {
            cl,
            ct,
            rr,
            rb,
            row_h,
            n,
            content_w,
            row_w,
            ..
        } = *frame;
        let body_top = ct + header_h();
        let body = Rect::from_min_max(pos2(cl, body_top), pos2(rr + 1.0, rb + 1.0));
        out.body = Some(body);
        let resp = ui.interact(
            screen(body),
            egui::Id::unique("download-list"),
            winui::pointer_drag(),
        );
        // For screen readers: the list, its rows below, and the row with the dotted outline
        // as the one they read (the list keeps its keys itself, not egui's focus).
        winui::expose(
            &resp,
            egui::Role::ListBox,
            crate::i18n::t("Downloads"),
            true,
            None,
        );
        if let Some(f) = focus {
            let row = egui::Id::unique(("download-row", f));
            ui.ctx()
                .accesskit_node_builder(resp.id, |n| n.set_active_descendant(row.accesskit_id()));
        }
        let bp = p.with_clip_rect(screen(body));
        // Fully visible rows; the list scrolls until the last one is fully shown.
        let page_rows = (body.height() / row_h).floor().max(1.0);
        let max_scroll = (n as f32 - page_rows).max(0.0) * row_h;
        // The wheel glides the list to where its notches take it, a pixel at a time over a few
        // frames (a touchpad's own small moves at once), where a Win32 list view jumps three rows
        // a notch; the keys, Find and the scroll bar still move it at once, by whole rows.
        let (glide, direct) = if resp.hovered() {
            st.hscroll -= ui.input(|i| i.smooth_scroll_delta.x);
            winui::wheel_travel(ui, row_h, page_rows)
        } else {
            (0.0, 0.0)
        };
        st.scroll += direct * row_h;
        st.glide
            .step(ui.ctx(), &mut st.scroll, glide * row_h, max_scroll);
        // Rows out of view are there for screen readers too (#111), as many as `reachable_rows`
        // gives around the view; one asked to scroll into view shows from this frame on.
        // The number of rows is the list's (UI Automation reads a row's "of M" from its list).
        let a11y = ui
            .ctx()
            .accesskit_node_builder(resp.id, |node| node.set_size_of_set(n))
            .is_some();
        let page = (body.height() / row_h).floor().max(1.0) as usize;
        let reach = winui::reachable_rows(n, (st.scroll / row_h).round() as usize, page);
        if a11y && let Some(idx) = winui::row_asked_for(ui, reach.clone(), row_id) {
            st.scroll_to = Some(idx);
        }
        if let Some(row) = st.scroll_to.take() {
            let top = row as f32 * row_h;
            if top < st.scroll {
                st.scroll = top;
            } else if top + row_h > st.scroll + page_rows * row_h {
                st.scroll = top + row_h - page_rows * row_h;
            }
            st.glide.stop(st.scroll);
        }
        st.scroll = st.scroll.clamp(0.0, max_scroll);
        st.hscroll = st.hscroll.clamp(0.0, (content_w - row_w).max(0.0)).round();
        // Drawn where the list is to the pixel (a glide part-way between rows): the rows where
        // they are at a whole row, less whole screen pixels, so the text stays as sharp.
        let ppp = ui.ctx().pixels_per_point();
        let first = (st.scroll / row_h + 1e-4).floor() as usize;
        let offset = ((st.scroll - first as f32 * row_h) * ppp).round().max(0.0) / ppp;
        let shown_scroll = first as f32 * row_h + offset;
        let visible = (body.height() / row_h).ceil() as usize + 1;
        let last_right = cols.last().map_or(cl, |s| s.2);
        Body {
            rect: body,
            top: body_top,
            resp,
            painter: bp,
            page_rows,
            max_scroll,
            first,
            offset,
            shown_scroll,
            visible,
            page,
            a11y,
            ppp,
            last_right,
        }
    }

    /// The rows in view drawn over the columns `cols`, each made now (with those a screen reader
    /// reaches, exposed to it): the selection, the focused row's dotted outline, the file's icon
    /// and the queue's, each cell's text cut to its column (whole under the pointer), the Source
    /// chip, the grid line under each row.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &self,
        ui: &mut Ui,
        st: &ListState,
        frame: &Frame,
        cols: &[(usize, f32, f32)],
        source: &dyn Rows,
        selected: &[bool],
        focus: Option<usize>,
        icons: &mut ShellIcons,
        status_tip: &dyn Fn(usize) -> String,
    ) {
        let Frame {
            cl, rr, row_h, n, ..
        } = *frame;
        let Body {
            rect: body,
            top: body_top,
            first,
            offset,
            visible,
            page,
            a11y,
            ppp,
            last_right,
            ..
        } = *self;
        let (resp, bp) = (&self.resp, &self.painter);
        let (cell_font, name_font) = (&frame.cell_font, &frame.name_font);
        // Where the rows put their text's baseline and their icons, below a row's top.
        let baseline = 12.0 + st.font.baseline_shift() + st.density_shift();
        let icon_y = st.font.icon_shift() + st.density_shift();
        let overstrike_names = st.overstrike(0);
        let mut cut_under_pointer = None;
        let keys_in_use = winui::keyboard_in_use(ui.ctx());
        // A screen reader's row: the name, then Status and Size, selected or not, its place among all
        // the rows, where it is (out of view: above or below the list).
        // The rows are the list's children (UI Automation reads "12 of 40" from the list, and finds
        // them under it): made as widgets of a Ui whose parent is the list, clipped to nothing so
        // they take no pointer from it.
        let mut rows_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(screen(body))
                .accessibility_parent(resp.id),
        );
        rows_ui.set_clip_rect(Rect::NOTHING);
        let expose_row = |idx: usize, row: &Row, picked: bool| {
            let top = body_top + (idx as f32 - first as f32) * row_h - offset;
            let bounds = screen(Rect::from_min_size(
                pos2(cl, top),
                egui::vec2(rr - cl, row_h),
            ));
            rows_ui.interact(bounds, row_id(idx), egui::Sense::hover());
            let spoken = [0usize, 3, 2]
                .iter()
                .map(|c| row.cells[*c].as_str())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            ui.ctx().accesskit_node_builder(row_id(idx), |node| {
                node.set_role(egui::Role::ListBoxOption);
                node.set_label(spoken);
                node.set_selected(picked);
                // AccessKit counts from 0 (UI Automation and AT-SPI say idx + 1).
                node.set_position_in_set(idx);
                node.set_size_of_set(n);
                node.add_action(egui::accesskit::Action::ScrollIntoView);
                node.set_bounds(egui::accesskit::Rect {
                    x0: (bounds.left() * ppp) as f64,
                    y0: (bounds.top() * ppp) as f64,
                    x1: (bounds.right() * ppp) as f64,
                    y1: (bounds.bottom() * ppp) as f64,
                });
            });
        };
        // In the list's order: those above the view, those in it (below, as they are drawn), then
        // those under it.
        let reach = if a11y {
            winui::reachable_rows(n, first, page)
        } else {
            0..0
        };
        // The rows this frame needs, made now: those in view, and those a screen reader reaches.
        let in_view = first..(first + visible).min(n);
        let needed = if reach.is_empty() {
            in_view
        } else {
            reach.start.min(in_view.start)..reach.end.max(in_view.end)
        };
        let made: Vec<Row> = needed.clone().map(|i| source.row(i)).collect();
        let rows = |idx: usize| idx.checked_sub(needed.start).and_then(|k| made.get(k));
        let expose_out_of_view = |range: std::ops::Range<usize>| {
            for idx in range {
                if let Some(row) = rows(idx) {
                    expose_row(idx, row, selected.get(idx).copied().unwrap_or(false));
                }
            }
        };
        expose_out_of_view(reach.start..reach.end.min(first));
        for k in 0..visible {
            let idx = first + k;
            // On a whole screen pixel, each row: rows 21.25 px apart at 125 % drew every fourth
            // grid line two pixels thick (winui::on_pixel).
            let top = winui::on_pixel(ppp, body_top + k as f32 * row_h - offset);
            if let Some(row) = rows(idx) {
                let picked = selected.get(idx).copied().unwrap_or(false);
                expose_row(idx, row, picked);
                let sel = picked && st.focused;
                // The focused row's dotted outline only once the keyboard is in use, as every
                // control's focus (winui::keyboard_in_use).
                let has_focus = focus == Some(idx) && st.focused && keys_in_use;
                if sel || has_focus {
                    // The row above its grid line; the focused row has a dotted outline (every other
                    // pixel), in the fill's inverse on a selected row. Both modes alike.
                    let (right, bottom) = (last_right - 1.0, top + row_h - 2.0);
                    if sel {
                        fill(bp, cl, top, right, bottom, SELECTED());
                    }
                    if has_focus {
                        let dot = if sel {
                            crate::theme::colors().selection_focus
                        } else {
                            TEXT()
                        };
                        dotted(bp, cl, top, right, bottom, dot);
                    }
                } else if picked {
                    // Unfocused (Find, Properties, a menu has the keys): still shown, in the inactive
                    // selection grey, as Explorer shows it, so what a command acts on stays visible.
                    let bottom = top + row_h - 2.0;
                    fill(
                        bp,
                        cl,
                        top,
                        last_right - 1.0,
                        bottom,
                        winui::SELECTED_INACTIVE(),
                    );
                }
                // A finished download whose file is gone is drawn fainter (readable still), but
                // for its Status, which says so.
                let mut faint = bp.clone();
                if row.dimmed {
                    faint.multiply_opacity(0.6);
                }
                for (c, x0, x1) in cols {
                    let bp = if *c == 3 { bp } else { &faint };
                    // The file-type icon sits in the File Name column, wherever it is.
                    let tx = if *c == 0 {
                        icons.paint_in(ui, bp, row.icon.clone(), pos2(x0 + 4.0, top + icon_y));
                        x0 + 22.0
                    } else {
                        x0 + 6.0
                    };
                    if *c == 1 && row.queued {
                        icons.paint_in(
                            ui,
                            bp,
                            IconKey::Silk("page_white_stack"),
                            pos2(x0 + 2.0, top + icon_y),
                        );
                    }
                    let cell = Rect::from_min_max(pos2(*x0, top), pos2(*x1 - 1.0, top + row_h));
                    if *c == STATE {
                        let clip = bp.with_clip_rect(screen(cell.intersect(body)));
                        let at = pos2(((x0 + x1) / 2.0).round(), top + (row_h / 2.0).floor());
                        let ink = sel.then(winui::SELECTION_TEXT);
                        mark::paint(&clip, at, row.status_group, row.dimmed, ink);
                        let pointer = resp.hover_pos().map(english);
                        if pointer.is_some_and(|h| cell.contains(h)) {
                            cut_under_pointer = Some(row.cells[3].clone());
                        }
                        continue;
                    }
                    if *c == SOURCE {
                        let cut = chip(
                            &bp.with_clip_rect(screen(cell.intersect(body))),
                            cell_font,
                            (*x0, *x1),
                            (top, row_h, baseline),
                            &row.cells[*c],
                        );
                        let hovered = resp
                            .hover_pos()
                            .map(english)
                            .is_some_and(|h| cell.contains(h));
                        if cut && hovered {
                            cut_under_pointer = Some(crate::i18n::t(&row.cells[*c]).to_owned());
                        }
                        continue;
                    }
                    let value = cell_text(*c, &row.cells[*c]);
                    let (cf, bold) = if *c == 0 {
                        (name_font, overstrike_names)
                    } else {
                        (cell_font, false)
                    };
                    // An overstruck name is a pixel wider.
                    let room = x1 - tx - 3.0 - if bold { 1.0 } else { 0.0 };
                    let s = winui::ellipsize(bp, cf, &value, room);
                    // A cut cell shows its whole text on hover (Windows' list label tip); the
                    // Status cell shows the download's recent events.
                    if resp
                        .hover_pos()
                        .map(english)
                        .is_some_and(|h| cell.contains(h))
                    {
                        let tip = if *c == 3 {
                            status_tip(idx)
                        } else {
                            String::new()
                        };
                        if !tip.is_empty() {
                            cut_under_pointer = Some(tip);
                        } else if s != value {
                            cut_under_pointer = Some(row.cells[*c].clone());
                        }
                    }
                    let clip = bp.with_clip_rect(screen(cell.intersect(body)));
                    // A failed download's Status and Description (the reason) in the error colour.
                    let failed = row.status_group == "Error" && (*c == 3 || *c == 7);
                    let ink = if sel {
                        winui::SELECTION_TEXT()
                    } else if failed {
                        winui::ERROR()
                    } else {
                        TEXT()
                    };
                    text_font(&clip, cf.clone(), tx, top + baseline, &s, ink);
                    if bold {
                        text_font(&clip, cf.clone(), tx + 1.0, top + baseline, &s, ink);
                    }
                }
            }
            // The grid line is the item's own last row (top + 16), so icons are not clipped; in
            // both modes (dark changes only colours).
            let gy = top + row_h - 1.0;
            // An empty list has no grid (the empty state stands alone).
            if n > 0 {
                fill(bp, cl, gy, rr, gy, GRID_H());
            }
        }
        expose_out_of_view(reach.start.max(first + visible)..reach.end);
        if let Some(full) = cut_under_pointer {
            // At the pointer: the list is one widget, and a tip placed by it showed under its
            // bottom edge, far from the row.
            resp.clone().on_hover_text_at_pointer(full);
        }
    }

    /// The columns' grid lines down the rows (none in an empty list).
    pub(super) fn grid_lines(&self, frame: &Frame, cols: &[(usize, f32, f32)]) {
        let bp = &self.painter;
        for (_, _, x1) in cols.iter().filter(|_| frame.n > 0) {
            // On the column's last pixel, where the header's divider is: one straight line.
            fill(bp, *x1, self.top, *x1, frame.rb, GRID_V_RIGHT());
        }
    }
}

/// A cell's text as drawn in column `col`: data keeps its own direction in the interface's — a
/// file name or a description as a first-strong isolate (an Arabic name reads right to left in
/// an English window, a Latin one left to right in an Arabic window), a date left to right. The
/// cut happens inside the isolate, so the "..." ends the name.
pub(super) fn cell_text(col: usize, s: &str) -> String {
    match col {
        0 | 7 => crate::i18n::isolate(s),
        // Dates, a peer count, a ratio, a length and a folder read left to right. Sizes and
        // speeds read as the interface does: their unit is a word of its language.
        6 | ADDED | PEERS | RATIO | LENGTH | SAVED_TO => crate::i18n::ltr(s),
        _ => s.to_owned(),
    }
}

/// A focus outline: every other pixel of the rectangle's edge (inclusive pixel bounds).
fn dotted(p: &egui::Painter, l: f32, t: f32, r: f32, b: f32, color: Color32) {
    let mut x = l;
    while x <= r {
        fill(p, x, t, x, t, color);
        fill(p, x, b, x, b, color);
        x += 2.0;
    }
    let mut y = t;
    while y <= b {
        fill(p, l, y, l, y, color);
        fill(p, r, y, r, y, color);
        y += 2.0;
    }
}

/// A Source chip: a rounded pill, green "Web" or purple "Torrent", white text, at the cell's
/// left of the cell `x0..x1`, in the row at `top`, `row_h` high, whose text sits on `baseline`
/// below its top. A label too long for the cell (a translation in a narrow column) is cut with
/// "..."; returns whether it was.
fn chip(
    p: &egui::Painter,
    font: &egui::FontId,
    (x0, x1): (f32, f32),
    (top, row_h, baseline): (f32, f32, f32),
    label: &str,
) -> bool {
    if label.is_empty() {
        return false;
    }
    let fill = if label == "Torrent" {
        crate::theme::colors().chip_torrent
    } else {
        crate::theme::colors().chip_web
    };
    // The cell holds the English key (filters match on it); the chip shows it translated.
    let full = crate::i18n::t(label);
    // Room: the pill starts 5 px in, pads its text 6 px each side, and ends 3 px before the cell.
    let label = &winui::ellipsize(p, font, full, (x1 - x0 - 5.0 - 12.0 - 3.0).max(0.0));
    let w = winui::text_width_font(p, font.clone(), label).round();
    let pill = Rect::from_min_size(pos2(x0 + 5.0, top + 2.0), egui::vec2(w + 12.0, row_h - 4.0));
    p.rect_filled(winui::rect(pill), (row_h - 4.0) / 2.0, fill);
    text_font(
        p,
        font.clone(),
        pill.left() + 6.0,
        top + baseline,
        label,
        crate::theme::colors().chip_text,
    );
    label != full
}
