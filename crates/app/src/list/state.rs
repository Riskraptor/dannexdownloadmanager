//! `ListState`: what the list keeps from frame to frame (its columns, its scroll, the keys, its
//! filters, View → Font and Density), and the columns shown or hidden.

use super::*;

pub struct ListState {
    /// Display order: data slots, left to right.
    pub order: Vec<usize>,
    pub widths: [f32; COLS],
    /// Shown, for a column the person chose for ([`ListState::auto`] off).
    pub visible: [bool; COLS],
    /// The column follows the view (the torrent columns, [`DEFAULT_AUTO`]): shown in the
    /// Torrents category's view only, until the person shows or hides it.
    pub auto: [bool; COLS],
    /// The Torrents category's view is shown (set by the main window before it draws the list).
    pub torrent_view: bool,
    /// Sorted column (data slot) and ascending?
    pub sort: Option<(usize, bool)>,
    /// Vertical scroll in px: whole rows from the keys, Find and the scroll bar (as a Win32
    /// list view scrolls), anywhere between them while the wheel glides it (`glide`).
    pub scroll: f32,
    /// The wheel's glide towards where its notches take the list.
    pub(super) glide: winui::WheelGlide,
    /// Horizontal scroll in px.
    pub hscroll: f32,
    pub(super) drag: Option<HeaderDrag>,
    /// The list has the keys: the selection in its colour (grey while it hasn't).
    pub(super) focused: bool,
    /// Bring this row into view on the next frame (Find).
    pub scroll_to: Option<usize>,
    /// Column filters, by data slot (kept for the session).
    pub filters: Vec<Option<Filter>>,
    /// The open filter box: column and its top-left.
    pub(super) filter_open: Option<(usize, Pos2)>,
    /// Open this column's filter box at the next frame (the header's right-click menu: "Filter
    /// this column...", the keyboard's way to it).
    pub(super) filter_for: Option<usize>,
    /// Fit every shown column to its title and cells at the next frame (the header's
    /// right-click menu: "Fit columns to content").
    pub(super) fit_all: bool,
    /// The sideways scroll when it opened (it closes when the list moves).
    pub(super) filter_hscroll: f32,
    /// A selection box being dragged: where it started (x in content, y in rows' space) and
    /// whether Ctrl adds it to the selection.
    pub(super) marquee: Option<(Pos2, bool)>,
    /// A press on a row that may become a drag of the selected ones: where it was.
    pub(super) row_press: Option<Pos2>,
    /// Where on the screen the rows were drawn last.
    pub rows_at: Rect,
    /// Type-ahead: the letters typed so far and when the last one came (seconds).
    pub(super) typed: String,
    /// A menu is open: its keys (and letters) are its own, not the list's.
    pub menu_open: bool,
    pub(super) typed_at: f64,
    /// View → Font: the rows' text size, and the File Name column in bold (the settings', set
    /// by the main window before it draws the list).
    pub font: FontSize,
    pub bold_names: bool,
    /// View → Density: the rows taller, their text and icons in their middle.
    pub density: crate::look::Density,
    /// The row height the list was last drawn with (0 before it was).
    pub(super) drawn_row_h: f32,
    /// Where the scroll benchmark last put the list ([`ListState::bench_scroll`]).
    pub(super) bench_at: f32,
}

impl Default for ListState {
    fn default() -> Self {
        ListState {
            order: DEFAULT_ORDER.to_vec(),
            widths: DEFAULT_WIDTHS,
            visible: DEFAULT_VISIBLE,
            auto: DEFAULT_AUTO,
            torrent_view: false,
            sort: None,
            scroll: 0.0,
            glide: winui::WheelGlide::default(),
            hscroll: 0.0,
            drag: None,
            // The list has the keys from the start (as Explorer's does), not after a click.
            focused: true,
            scroll_to: None,
            filters: vec![None; COLS],
            filter_open: None,
            filter_for: None,
            fit_all: false,
            filter_hscroll: 0.0,
            marquee: None,
            row_press: None,
            rows_at: Rect::NOTHING,
            typed: String::new(),
            menu_open: false,
            typed_at: 0.0,
            font: FontSize::Normal,
            density: Default::default(),
            bold_names: false,
            drawn_row_h: 0.0,
            bench_at: 0.0,
        }
    }
}

impl ListState {
    /// Does the list have the keys? (A click elsewhere, or Tab to the Categories tree,
    /// takes them.)
    pub fn has_keys(&self) -> bool {
        self.focused
    }

    /// Give the list the keys, or take them (the tree has them).
    pub fn set_keys(&mut self, on: bool) {
        self.focused = on;
    }

    /// The scroll benchmark's step (framestats.rs, developers): `rows` further down a list of
    /// `n`, from the top again past its end; 0 starts at the top.
    pub fn bench_scroll(&mut self, rows: f32, n: usize) {
        let row_h = self.row_h();
        // The list stops at its end (show clamps it): stopped there, it starts over.
        let stuck = self.scroll < self.bench_at;
        self.scroll = if rows == 0.0 || stuck || n == 0 {
            0.0
        } else {
            self.scroll + rows * row_h
        };
        self.bench_at = self.scroll;
    }

    /// Columns as they first were: order, widths, every one shown.
    pub fn reset_columns(&mut self) {
        let fresh = ListState::default();
        self.order = fresh.order;
        self.widths = fresh.widths;
        self.visible = fresh.visible;
        self.auto = fresh.auto;
        self.hscroll = 0.0;
        self.drag = None;
    }

    /// The columns as View → Choose columns leaves them: `order` names every data slot once
    /// (a hidden column keeps its place in it, where it shows again), `visible` which show, File
    /// Name always; `reset_widths` after its Reset (the header's Reset columns does as much).
    /// An order that doesn't name every column once changes nothing.
    pub fn set_columns(&mut self, order: &[usize], visible: [bool; COLS], reset_widths: bool) {
        let mut seen = order.to_vec();
        seen.sort_unstable();
        if seen != (0..COLS).collect::<Vec<_>>() {
            return;
        }
        self.order = order.to_vec();
        // Only what changed becomes the person's choice: a torrent column left as it shows
        // keeps following the view.
        for (c, on) in visible.into_iter().enumerate() {
            if on != self.is_shown(c) {
                self.set_visible(c, on);
            }
        }
        if reset_widths {
            self.widths = DEFAULT_WIDTHS;
            self.hscroll = 0.0;
        }
    }

    /// Fit every shown column to its title and its cells, at the next frame (the header's
    /// "Fit columns to content"; a double-click on a divider fits one).
    pub fn fit_columns(&mut self) {
        self.fit_all = true;
    }

    /// Open column `col`'s filter box under its header at the next frame (the header's
    /// "Filter this column...", from the keyboard too); a hidden column has none.
    pub fn open_filter(&mut self, col: usize) {
        if col < COLS && self.is_shown(col) {
            self.filter_for = Some(col);
        }
    }

    /// Whether a column filter hides rows now (a shown column's: a hidden one has none).
    pub fn filtered(&self) -> bool {
        self.filters
            .iter()
            .enumerate()
            .any(|(c, f)| f.is_some() && self.is_shown(c))
    }

    /// Whether column `col` shows now: the person's choice, or for one that follows the view
    /// ([`ListState::auto`]) whether the Torrents view is shown. File Name always.
    pub fn is_shown(&self, col: usize) -> bool {
        col == 0
            || if self.auto.get(col).copied().unwrap_or(false) {
                self.torrent_view
            } else {
                self.visible.get(col).copied().unwrap_or(false)
            }
    }

    /// Show or hide column `col` (File Name always shows). The others keep their widths and
    /// close up, the room left at the right of the last one, as IDM's list does. A column that
    /// goes takes its sort and its filter with it: the rows would be ordered or missing by
    /// something no longer on the screen (the filter's box closes too); shown again, it starts
    /// unsorted and unfiltered.
    pub fn set_visible(&mut self, col: usize, on: bool) {
        if col >= COLS {
            return;
        }
        let on = on || col == 0;
        self.visible[col] = on;
        self.auto[col] = false;
        if !on {
            if self.sort.is_some_and(|(c, _)| c == col) {
                self.sort = None;
            }
            self.filters[col] = None;
            if self.filter_open.is_some_and(|(c, _)| c == col) {
                self.filter_open = None;
            }
            if matches!(
                self.drag,
                Some(HeaderDrag::Resize { col: c, .. } | HeaderDrag::Press { col: c, .. } | HeaderDrag::Move { col: c, .. }) if c == col
            ) {
                self.drag = None;
            }
        }
    }

    /// A row's height: the theme's (17 in the classic look), taller for a larger View → Font and
    /// a comfortable View → Density.
    pub fn row_h(&self) -> f32 {
        crate::theme::metrics().list_row + self.font.row_grow() + self.density.row_grow()
    }

    /// How far the rows' text and icons move down for View → Density (to the taller row's
    /// middle).
    pub(super) fn density_shift(&self) -> f32 {
        (self.density.row_grow() / 2.0).floor()
    }

    /// The rows' text (the dialogs' Tahoma at the theme's size, as large as View → Font says);
    /// `name`: the File Name column's, bold when View → Font says so and a bold face is there
    /// (else [`ListState::overstrike`] makes it bold).
    pub(super) fn row_font(&self, name: bool) -> egui::FontId {
        let size = crate::theme::metrics().font_dialog + self.font.grow();
        let family = if name && self.bold_names && winui::bold_face() {
            "tahoma-bold"
        } else {
            "tahoma"
        };
        egui::FontId::new(size, egui::FontFamily::Name(family.into()))
    }

    /// Whether a column's text is made bold by drawing it twice, a pixel apart (as Windows does
    /// for a font without a bold face): a bold file name where no bold Tahoma is installed
    /// (Linux, macOS).
    pub(super) fn overstrike(&self, col: usize) -> bool {
        col == 0 && self.bold_names && !winui::bold_face()
    }

    /// Visible columns in display order.
    pub(super) fn shown(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|c| self.is_shown(*c))
            .collect()
    }
}
