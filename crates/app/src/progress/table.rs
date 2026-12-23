//! The progress window's tables (a torrent's tabs, the Torrent files window): headers, column
//! lines, rows made only when shown (a torrent may have tens of thousands of files), scrolled by
//! the wheel and a scroll bar. A table of files ticks each row and cuts a path in its middle, so
//! the file's own name stays in sight; every cut cell is whole on hover.

use super::*;
use crate::torrents::FileUse;

/// A progress window's table rows (px).
pub(super) const TABLE_ROW: f32 = 17.0;

/// The progress window's table: its left edge and width (English px from the window's origin).
pub(crate) const PROGRESS_TABLE: Frame = Frame { x: 17.0, w: 513.0 };

/// Where a table is across its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub x: f32,
    pub w: f32,
}

impl Frame {
    /// The far edge, English px from the window's origin.
    pub(crate) fn right(&self) -> f32 {
        self.x + self.w
    }
}

/// Where a progress window's table is (px down) and its wheel's glide.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TableScroll {
    pub(super) px: f32,
    pub(super) glide: winui::WheelGlide,
}

/// The Files tab's columns in a table of `frame`: the file (what is left), its size and how much
/// is done, at the far end. Header x and column lines, English px from the window's origin.
pub(crate) fn file_columns(frame: Frame) -> ([(f32, &'static str); 3], [f32; 2]) {
    let r = frame.right();
    (
        [
            (frame.x + 8.0, crate::i18n::mark("File")),
            (r - 195.0, crate::i18n::mark("Size")),
            (r - 100.0, crate::i18n::mark("Done")),
        ],
        [r - 200.0, r - 105.0],
    )
}

/// A table's rows when they are a torrent's files, each after its type's icon and a box to tick.
pub(crate) struct FileRows<'a> {
    pub ticked: &'a dyn Fn(usize) -> bool,
    /// Downloaded before the others: an arrow before its progress.
    pub first: &'a dyn Fn(usize) -> bool,
}

/// The Files tab's table of a torrent's files: the progress window's (`shown`: 6 rows, `frame`
/// [`PROGRESS_TABLE`]) and the Torrent files window's (torrentfiles.rs, taller and wider). `n`
/// rows, each made by `row` only when shown (its file's path, size, done). What was asked of
/// which row: by its box, or by its right-click menu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn files_table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    frame: Frame,
    id: &str,
    n: usize,
    row: &dyn Fn(usize) -> Vec<String>,
    files: &FileRows,
    shown: usize,
) -> Option<(usize, FileUse)> {
    let (heads, seps) = file_columns(frame);
    let files = Some(files);
    table_in(ui, p, o, frame, id, &heads, &seps, n, row, files, shown)
}

/// The height of a [`table_in`] of `shown` rows' body (the progress window's 6: 100 px).
pub(crate) fn table_body_height(shown: usize) -> f32 {
    17.0 * shown as f32 - 2.0
}

/// A table of `rows` in the progress window ([`PROGRESS_TABLE`], 6 rows): headers at x, column
/// lines at `seps`, rows of text cut to their column (whole on hover).
pub(super) fn table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    rows: &[Vec<String>],
) {
    let row = |k: usize| rows[k].clone();
    table_in(
        ui,
        p,
        o,
        PROGRESS_TABLE,
        id,
        heads,
        seps,
        rows.len(),
        &row,
        None,
        6,
    );
}

/// A table in the connections table's frame, `frame` across its window, showing `shown` rows of
/// `n` (it grows down from the same top): headers at x, column lines at `seps`, each row's cells
/// made by `row` only when it is shown, cut to their column (whole on hover), scrolled by the
/// wheel. `files`: the first column holds files, cut in their middle. What was asked of which
/// file.
#[allow(clippy::too_many_arguments)]
pub(crate) fn table_in(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    frame: Frame,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    n: usize,
    row: &dyn Fn(usize) -> Vec<String>,
    files: Option<&FileRows>,
    shown: usize,
) -> Option<(usize, FileUse)> {
    let mut asked = None;
    let (x0, right) = (frame.x, frame.right());
    let body_h = table_body_height(shown);
    let outer = r(o, x0, 273.0, frame.w, body_h + 28.0);
    winui::solid(p, outer, winui::FIELD_EDGE());
    let (bg, head, line) = (
        winui::FIELD(),
        winui::LIST_HEADER(),
        crate::theme::colors().header_sep,
    );
    fill(
        p,
        o.x + x0 + 1.0,
        o.y + 274.0,
        o.x + right - 2.0,
        o.y + 299.0 + body_h,
        bg,
    );
    fill(
        p,
        o.x + x0 + 2.0,
        o.y + 275.0,
        o.x + right - 3.0,
        o.y + 298.0,
        head,
    );
    for x in seps {
        fill(p, o.x + x, o.y + 275.0, o.x + x, o.y + 298.0, line);
    }
    for (x, h) in heads {
        text(p, o.x + x, o.y + 290.0, crate::i18n::t(h), winui::TEXT());
    }
    let visible = shown;
    // Per window: each progress window scrolls its own tables.
    let key = egui::Id::unique(("torrent-table", id, ui.ctx().viewport_id()));
    let body = r(o, x0 + 2.0, 299.0, frame.w - 5.0, body_h);
    let (first, offset) = table_scroll(ui, key, body, n, visible);
    let clip = p.with_clip_rect(body);
    let right_of = |c: usize| seps.get(c).map_or(o.x + right - 10.0, |x| o.x + x - 4.0);
    for k in first..(first + visible + 2).min(n) {
        let cells = row(k);
        let top = o.y + 299.0 + TABLE_ROW * (k - first) as f32 - offset;
        // Only rows wholly shown take a click (not one cut off at an edge while it glides).
        let whole = top >= body.top() - 0.01
            && top + TABLE_ROW <= body.top() + TABLE_ROW * visible as f32 + 0.01;
        // Its menu, under the box and the texts (which leave it the right button).
        if files.is_some() && whole {
            let at = egui::Rect::from_min_size(
                egui::pos2(o.x + x0 + 2.0, top),
                egui::vec2(body.width() - 17.0, TABLE_ROW),
            );
            let resp = ui.interact(winui::rect(at), key.with(("row", k)), winui::pointer_only());
            if resp.secondary_clicked()
                && let Some(at) = resp.interact_pointer_pos()
            {
                ui.ctx().data_mut(|d| d.insert_temp(key, (k, at)));
            }
        }
        for (c, cell) in cells.iter().enumerate() {
            let mut x = heads.get(c).map_or(o.x + x0 + 8.0, |h| o.x + h.0);
            // A torrent's file (#39): its box, its type's icon, its path.
            if c == 0
                && let Some(files) = files
            {
                let mut on = (files.ticked)(k);
                let at = egui::pos2(x - 4.0, top + 2.0);
                if whole && winui::row_check(ui, &clip, at, &mut on, cell, (id, k)) {
                    asked = Some((k, FileUse::of(on, false)));
                }
                x += 17.0;
                crate::fileicons::paint_at(
                    ui,
                    &clip,
                    crate::fileicons::Kind::File(cell),
                    egui::pos2(x - 4.0, top),
                    16.0,
                );
                x += crate::fileicons::INDENT - 4.0;
                // A path cut in its middle: its folder's start and the file's own name stay in
                // sight (an episode's number, the extension), whole on hover.
                let shown = winui::ellipsize_middle(
                    &clip,
                    &winui::tahoma(),
                    cell,
                    (right_of(c) - x).max(0.0),
                );
                // In its own direction, whatever the interface's, as in the list.
                let drawn = crate::i18n::isolate(&shown);
                let rect = text(&clip, x, top + 12.0, &drawn, winui::TEXT());
                if shown != *cell {
                    winui::full_on_hover(ui, rect.intersect(body), (id, k, c), cell);
                }
                continue;
            }
            if c == 2 && files.is_some_and(|f| (f.first)(k)) {
                winui::first_mark(&clip, egui::pos2(x, top + 5.0));
                let mark = egui::Rect::from_min_size(
                    egui::pos2(x - 2.0, top),
                    egui::vec2(12.0, TABLE_ROW),
                );
                winui::full_on_hover(
                    ui,
                    winui::rect(mark).intersect(body),
                    (id, k, "first"),
                    // i18n: the hint of the small arrow beside a torrent file's progress
                    crate::i18n::t("Downloaded before the others"),
                );
                x += 12.0;
            }
            let (rect, cut) =
                winui::text_fit(&clip, x, top + 12.0, cell, winui::TEXT(), right_of(c));
            if files.is_some() {
                if cut {
                    winui::full_on_hover(ui, rect.intersect(body), (id, k, c), cell);
                }
                continue;
            }
            // Cells hold info hashes, folders, trackers, peers: copyable (whole on hover).
            winui::copyable(ui, rect.intersect(body), (id, k, c), cell, cut);
        }
    }
    // The shared scroll bar (it was a thumb drawn alone, that couldn't be dragged).
    table_scroll_bar(
        ui,
        key,
        r(o, right - 19.0, 275.0, 17.0, body_h + 24.0),
        n,
        visible,
    );
    if let Some(files) = files {
        asked = file_menu(ui, key, n, row, files).or(asked);
    }
    asked
}

/// The right-click menu of a file's row, open since `table_in` put the row and the place under
/// `key`: what was chosen for which row.
fn file_menu(
    ui: &egui::Ui,
    key: egui::Id,
    n: usize,
    row: &dyn Fn(usize) -> Vec<String>,
    files: &FileRows,
) -> Option<(usize, FileUse)> {
    use crate::chrome::{MenuEntry, MenuKind, PopupResult, popup};
    let ctx = ui.ctx().clone();
    let (k, at) = ctx.data(|d| d.get_temp::<(usize, Pos2)>(key))?;
    let close = || ctx.data_mut(|d| d.remove::<(usize, Pos2)>(key));
    if k >= n {
        close();
        return None;
    }
    let now = FileUse::of((files.ticked)(k), (files.first)(k));
    let item = |label, to: FileUse| MenuEntry::Radio(label, Some(to), true, now == to);
    let entries = [
        // i18n: right-click menu of a torrent's file: download it before the torrent's other files
        item("Download &first", FileUse::First),
        // i18n: right-click menu of a torrent's file: download it, in its turn
        item("&Download", FileUse::Download),
        // i18n: right-click menu of a torrent's file: leave it out
        item("Do&n't download", FileUse::Skip),
        MenuEntry::Sep,
        MenuEntry::Item("&Copy", None, true, false),
    ];
    let id = format!("file-{key:?}");
    match popup(&ctx, MenuKind::Context, &id, at, &entries, &|_| None) {
        PopupResult::Open | PopupResult::Neighbor(_) => None,
        PopupResult::Dismissed => {
            close();
            None
        }
        PopupResult::Chosen(to) => {
            close();
            if to.is_none()
                && let Some(path) = row(k).into_iter().next()
            {
                crate::copy_text(&ctx, path);
            }
            to.filter(|to| *to != now).map(|to| (k, to))
        }
    }
}

/// This frame's place of a table of `n` rows, `visible` of them shown in `body`, kept under
/// `key`: as the download list, the wheel glides it a pixel at a time to where its notches take
/// it (a touchpad's travel at once), where it jumped whole rows. Gives its first row drawn and
/// how far that row is above the table's top (px, to the screen pixel so the text stays sharp).
pub(super) fn table_scroll(
    ui: &egui::Ui,
    key: egui::Id,
    body: egui::Rect,
    n: usize,
    visible: usize,
) -> (usize, f32) {
    let mut st = ui
        .ctx()
        .data(|d| d.get_temp::<TableScroll>(key))
        .unwrap_or_default();
    let max = n.saturating_sub(visible) as f32 * TABLE_ROW;
    let (wheel, direct) = if ui.rect_contains_pointer(body) {
        winui::wheel_travel(ui, TABLE_ROW, visible as f32)
    } else {
        (0.0, 0.0)
    };
    st.px += direct * TABLE_ROW;
    st.glide.step(ui.ctx(), &mut st.px, wheel * TABLE_ROW, max);
    st.px = st.px.clamp(0.0, max);
    ui.ctx().data_mut(|d| d.insert_temp(key, st));
    let first = (st.px / TABLE_ROW + 1e-4).floor() as usize;
    let ppp = ui.ctx().pixels_per_point();
    let offset = ((st.px - first as f32 * TABLE_ROW) * ppp).round().max(0.0) / ppp;
    (first, offset)
}

/// The first row a table under `id` in this window shows now (a click's row, counted from it).
pub(crate) fn table_first_row(ctx: &egui::Context, id: &str) -> usize {
    let key = egui::Id::unique(("torrent-table", id, ctx.viewport_id()));
    let st = ctx
        .data(|d| d.get_temp::<TableScroll>(key))
        .unwrap_or_default();
    (st.px / TABLE_ROW + 1e-4).floor() as usize
}

/// The scroll bar of a [`table_scroll`] table, when its rows overflow: by whole rows.
pub(super) fn table_scroll_bar(
    ui: &mut egui::Ui,
    key: egui::Id,
    track: egui::Rect,
    n: usize,
    visible: usize,
) {
    if n <= visible {
        return;
    }
    let mut st = ui
        .ctx()
        .data(|d| d.get_temp::<TableScroll>(key))
        .unwrap_or_default();
    let mut pos = st.px / TABLE_ROW;
    if crate::scrollbar::bar(
        ui,
        key.with("bar"),
        track,
        true,
        n as f32,
        visible as f32,
        1.0,
        &mut pos,
    ) {
        let max = n.saturating_sub(visible) as f32 * TABLE_ROW;
        st.px = (pos.round() * TABLE_ROW).clamp(0.0, max);
        st.glide.stop(st.px);
        ui.ctx().data_mut(|d| d.insert_temp(key, st));
        ui.ctx().request_repaint();
    }
}
