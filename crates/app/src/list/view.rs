//! One frame of the list (`show`): its layout worked out first (`Frame`), then the header, the
//! rows, the filter box, the scroll bars and the pointer on the rows, in that order.

use super::*;

#[derive(Default)]
pub struct ListResponse {
    /// The rows' area (under the header, inside the scroll bars), English: where an empty
    /// list's message goes.
    pub body: Option<Rect>,
    /// How the selection changes (a click, a key, a selection box).
    pub pick: Option<Pick>,
    /// Double-click on this row.
    pub double_clicked: Option<usize>,
    /// Enter on the focused row: what a double-click does (On Double click: Open or Properties).
    pub enter: Option<usize>,
    /// Alt+Enter: the focused row's Properties.
    pub properties: Option<usize>,
    /// The selected rows are dragged from here on (the press was on one of them).
    pub drag_rows: bool,
    /// Right-click: the row (None = blank space) and where its menu opens.
    pub context: Option<(Option<usize>, Pos2)>,
    /// The header was right-clicked here (column chooser), and the column under the pointer.
    pub header_context: Option<Pos2>,
    pub header_col: Option<usize>,
    /// The sort column or direction changed.
    pub sort_changed: bool,
}

/// One frame's layout, in English pixels (the main window's): worked out before the header and
/// the rows are drawn, then read by each of them.
pub(super) struct Frame {
    /// The list's 1 px border rect.
    pub(super) outer: Rect,
    /// The client area inside the border and its inner ring (inclusive pixel bounds).
    pub(super) cl: f32,
    pub(super) ct: f32,
    pub(super) cr: f32,
    pub(super) cb: f32,
    /// Inclusive right edge of the header and rows, and bottom of the rows.
    pub(super) rr: f32,
    pub(super) rb: f32,
    pub(super) row_h: f32,
    /// How many rows there are; each one's texts are made only once it is drawn.
    pub(super) n: usize,
    /// The shown columns' width, and the rows' width in view.
    pub(super) content_w: f32,
    pub(super) row_w: f32,
    /// Which scroll bars show.
    pub(super) need_v: bool,
    pub(super) need_h: bool,
    /// The header's text; the rows' as large as View → Font says, the names bold if it says so.
    pub(super) font: egui::FontId,
    pub(super) cell_font: egui::FontId,
    pub(super) name_font: egui::FontId,
    /// The pointer, in English (where the column or row under it is found).
    pub(super) pointer: Option<Pos2>,
}

impl Frame {
    /// Column spans in display order: (slot, x, right) with the separator on the last pixel.
    pub(super) fn spans(&self, st: &ListState) -> Vec<(usize, f32, f32)> {
        let mut v = Vec::new();
        let mut x = self.cl - st.hscroll;
        for c in st.shown() {
            v.push((c, x, x + st.widths[c] - 1.0));
            x += st.widths[c];
        }
        v
    }

    /// The scroll bars: the vertical one beside the header too (client top to the corner), in
    /// rows; the horizontal one under the rows, in pixels; the corner where they meet.
    fn scroll_bars(&self, ui: &mut Ui, st: &mut ListState, body: &Body) {
        let Frame {
            cl,
            ct,
            cr,
            cb,
            rr,
            rb,
            row_h,
            n,
            content_w,
            row_w,
            need_v,
            need_h,
            ..
        } = *self;
        // Vertical: beside the header too (client top to the corner), in rows.
        if need_v {
            // At the trailing edge: the left in RTL.
            let track = screen(Rect::from_min_max(
                pos2(rr + 1.0, ct),
                pos2(cr + 1.0, rb + 1.0),
            ));
            let mut pos_rows = body.shown_scroll / row_h;
            if scrollbar::bar(
                ui,
                egui::Id::unique("list-vbar"),
                track,
                true,
                n as f32,
                body.page_rows,
                1.0,
                &mut pos_rows,
            ) {
                st.scroll = pos_rows.round() * row_h;
                ui.ctx().request_repaint();
            }
        }
        // Horizontal: under the rows, in pixels.
        if need_h {
            let track = screen(Rect::from_min_max(
                pos2(cl, rb + 1.0),
                pos2(rr + 1.0, cb + 1.0),
            ));
            let mut x = st.hscroll;
            if scrollbar::bar(
                ui,
                egui::Id::unique("list-hbar"),
                track,
                false,
                content_w,
                row_w,
                15.0,
                &mut x,
            ) {
                st.hscroll = x.round();
                ui.ctx().request_repaint();
            }
        }
        if need_v && need_h {
            scrollbar::corner(ui, rr + 1.0, rb + 1.0);
        }
    }
}

/// Paint the list inside `outer` (its 1 px #828790 border rect). `selected`: each row's
/// selection; `focus`: the focused row (the dotted outline, where keys move from).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    outer: Rect,
    st: &mut ListState,
    source: &dyn Rows,
    selected: &[bool],
    focus: Option<usize>,
    icons: &mut ShellIcons,
    // The Status cell's tip for row `i` (asked for the row under the pointer only).
    status_tip: &dyn Fn(usize) -> String,
) -> ListResponse {
    let mut out = ListResponse::default();
    // `outer` and everything below are English (the main window's layout): each part is made where
    // it is on screen (`screen`, `fill`, `text_font`), and the pointer is read in English to find
    // the column or row under it.
    // Focus follows the last press: inside the list focuses it, anywhere else unfocuses it.
    if ui.input(|i| i.pointer.any_pressed()) {
        st.focused = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| screen(outer).contains(p));
    }
    let p = ui.painter_at(screen(outer));
    let (l, t, r, b) = (
        outer.left(),
        outer.top(),
        outer.right() - 1.0,
        outer.bottom() - 1.0,
    );
    winui::solid(&p, screen(outer), FRAME());
    fill(&p, l + 1.0, t + 1.0, r - 1.0, b - 1.0, BG());
    let (cl, ct, cr, cb) = (l + 2.0, t + 2.0, r - 2.0, b - 2.0);
    // The header's text; the rows' as large as View → Font says, the names bold if it says so.
    let font = winui::tahoma();
    let row_h = st.row_h();
    // Rows of another height (View → Font, another theme) keep the same first row in view.
    if st.drawn_row_h > 0.0 && st.drawn_row_h != row_h {
        st.scroll = (st.scroll / st.drawn_row_h).round() * row_h;
    }
    st.drawn_row_h = row_h;
    let (cell_font, name_font) = (st.row_font(false), st.row_font(true));
    // "Fit columns to content": each shown column as wide as its title and cells need.
    if std::mem::take(&mut st.fit_all) {
        for c in st.shown() {
            let cells = if c == 0 { &name_font } else { &cell_font };
            st.widths[c] = fit_width(&p, &font, cells, c, source);
        }
    }

    // Scroll bars (notes/ui-spec/scrollbars.md), decided like Win32: each one shows when the
    // content overflows the room the other one leaves.
    let content_w: f32 = st.shown().iter().map(|c| st.widths[*c]).sum();
    let (client_w, client_h) = (cr - cl + 1.0, cb - ct + 1.0);
    // How many rows there are; each one's texts are made only once it is drawn (body.rs).
    let n = source.len();
    let rows_h = n as f32 * row_h;
    let menu_key = keyboard(ui, st, source, focus, client_h, &mut out);
    let (mut need_v, mut need_h) = (false, false);
    for _ in 0..2 {
        // An empty list has nothing to scroll to (its empty state is centred in the view).
        need_h = !source.is_empty()
            && content_w > client_w - if need_v { scrollbar::THICK } else { 0.0 };
        need_v = rows_h > client_h - header_h() - if need_h { scrollbar::THICK } else { 0.0 };
    }
    // Inclusive right edge of the header and rows, and bottom of the rows.
    let rr = cr - if need_v { scrollbar::THICK } else { 0.0 };
    let rb = cb - if need_h { scrollbar::THICK } else { 0.0 };
    let row_w = rr - cl + 1.0;
    st.hscroll = st.hscroll.clamp(0.0, (content_w - row_w).max(0.0)).round();
    let frame = Frame {
        outer,
        cl,
        ct,
        cr,
        cb,
        rr,
        rb,
        row_h,
        n,
        content_w,
        row_w,
        need_v,
        need_h,
        font,
        cell_font,
        name_font,
        pointer: ui.ctx().pointer_interact_pos().map(english),
    };

    // ---- header ----------------------------------------------------------------------------
    let header = Header::interact(ui, st, &frame, &p, source, &mut out);
    let cols = frame.spans(st);
    header.paint(st, &frame, &p, &cols);

    // ---- body ------------------------------------------------------------------------------
    let body = Body::new(ui, st, &frame, &p, &cols, focus, &mut out);
    st.rows_at = screen(body.rect);
    body.paint(
        ui, st, &frame, &cols, source, selected, focus, icons, status_tip,
    );
    filter_box(ui, st);
    body.grid_lines(&frame, &cols);
    drag_ghost(ui, st, &frame, &cols);

    // ---- scroll bars -----------------------------------------------------------------------
    frame.scroll_bars(ui, st, &body);

    // ---- row hit testing -------------------------------------------------------------------
    body.clicks(ui, &frame, selected, focus, menu_key, &mut out);
    body.marquee(ui, st, &frame, &mut out);
    body.drag(ui, st, &frame, selected, &mut out);
    out
}
