//! The Phones view's grid and the parts every section draws with: a heading with its count, a
//! row (its file icon, its name over its state, the phone, the size and the time in columns of
//! their own, its buttons in one column at the far end, the same for every section), an empty
//! section's card, and the buttons themselves. Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use egui::{Painter, Rect, Sense, Ui, pos2, vec2};

use crate::chrome::{IconKey, ShellIcons};
use crate::winui::{self, ButtonKind};

use super::Act;

/// The margin around the view's content.
pub(super) const PAD: f32 = 20.0;
/// A file's row: two lines beside a 32 px icon.
pub(super) const ROW_H: f32 = 50.0;
/// A heading's height (its text and the room under it).
pub(super) const HEAD_H: f32 = 34.0;
/// The room between two sections.
pub(super) const SECTION_GAP: f32 = 18.0;
/// The buttons' height.
pub(super) const BTN_H: f32 = 23.0;
/// Between two buttons.
const BTN_GAP: f32 = 6.0;
/// The file icon's side, and the room from it to the name.
const ICON: f32 = 32.0;
const ICON_GAP: f32 = 12.0;
/// Between two columns.
const COL_GAP: f32 = 16.0;
/// The name's column never gets narrower than this: the phone's column goes first, then the
/// time's.
const NAME_MIN: f32 = 170.0;
const NAME_MIN_WITH_PHONE: f32 = 230.0;
/// The Forget button: a square with a cross, after the others.
const FORGET_W: f32 = 25.0;

/// A row's button: what it says (English, translated where it is drawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Btn {
    Open,
    Show,
    SendBack,
    Cancel,
    SendAgain,
    Take,
    Refuse,
}

impl Btn {
    pub(super) fn label(self) -> &'static str {
        match self {
            // i18n: the Phones view: button: open the file
            Btn::Open => crate::i18n::mark("Open"),
            // i18n: the Phones view: button: show the file selected in its folder
            Btn::Show => crate::i18n::mark("Show in folder"),
            // i18n: the Phones view: button: send this file back to the phone it came from (or to another, after it changed)
            Btn::SendBack => crate::i18n::mark("Send back"),
            // i18n: the Phones view: button: stop receiving or sending this file
            Btn::Cancel => crate::i18n::mark("Cancel"),
            // i18n: the Phones view: button: send this again (it failed on the phone, or ran out)
            Btn::SendAgain => crate::i18n::mark("Send again"),
            // i18n: the question before taking a file from a phone: button: take the file
            Btn::Take => crate::i18n::mark("Take it"),
            // i18n: the question before taking a file from a phone: button: refuse the file (the phone is told)
            Btn::Refuse => crate::i18n::mark("Refuse"),
        }
    }
}

/// Every set of buttons a row may have, the widest giving the buttons' column its width; every
/// row keeps the Forget square's place at the column's end (only what the phones sent has it), so
/// every section's buttons end at the same place.
const GROUPS: [&[Btn]; 4] = [
    &[Btn::Open, Btn::Show, Btn::SendBack],
    &[Btn::SendAgain, Btn::Cancel],
    &[Btn::Take, Btn::Refuse],
    &[Btn::Cancel],
];

/// A button's width for its translated label: never under 72 px, so the column looks even.
fn btn_w(p: &Painter, b: Btn) -> f32 {
    winui::button_width(p, b.label(), 72.0)
}

fn group_w(p: &Painter, g: &[Btn]) -> f32 {
    g.iter().map(|&b| btn_w(p, b)).sum::<f32>() + BTN_GAP * g.len().saturating_sub(1) as f32
}

/// Where each column is, in English x, for a view from `left` to `right`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cols {
    /// The content's edges.
    pub left: f32,
    pub right: f32,
    /// The name's column (its two lines) after the icon.
    pub name: f32,
    pub name_end: f32,
    /// The phone's column, when there is room for it (else the phone is said under the name).
    pub phone: Option<f32>,
    /// The size's column ends here (right-aligned).
    pub size_end: f32,
    /// The time's column, when there is room for it.
    pub time: Option<f32>,
    /// The buttons' column begins here and ends at `right`.
    pub actions: f32,
}

impl Cols {
    /// The columns for this view's width, in this language: the buttons' column as wide as its
    /// widest row of buttons, the time's as wide as a time is written here.
    pub(super) fn new(p: &Painter, left: f32, right: f32, time_sample: &str) -> Cols {
        let widest = GROUPS
            .iter()
            .map(|g| group_w(p, g) + BTN_GAP + FORGET_W)
            .fold(0.0, f32::max);
        let actions = right - widest;
        let name = left + ICON + ICON_GAP;
        let time_w = (winui::text_width(p, time_sample) + 4.0).clamp(90.0, 190.0);
        let size_w = 76.0;
        let phone_w = 128.0;
        let mut end = actions - COL_GAP;
        // Room for the time and the phone while the name keeps its least width.
        let with_time = end - time_w - COL_GAP - size_w - COL_GAP - name >= NAME_MIN;
        let time = with_time.then(|| {
            end -= time_w + COL_GAP;
            end + COL_GAP
        });
        let size_end = end;
        end -= size_w + COL_GAP;
        let with_phone = end - phone_w - COL_GAP - name >= NAME_MIN_WITH_PHONE;
        let phone = with_phone.then(|| {
            end -= phone_w + COL_GAP;
            end + COL_GAP
        });
        Cols {
            left,
            right,
            name,
            name_end: end,
            phone,
            size_end,
            time,
            actions,
        }
    }

    /// The phone's column's end (the size's column begins after it).
    fn phone_end(&self) -> f32 {
        self.size_end - 76.0 - COL_GAP
    }
}

/// What a row shows beside its name.
pub(super) struct Facts<'a> {
    pub icon: IconKey,
    pub name: &'a str,
    /// Its state under the name, in this ink.
    pub state: &'a str,
    pub state_ink: egui::Color32,
    pub phone: &'a str,
    /// Its size ("" when it has none, a link).
    pub size: String,
    /// When ("" when not known).
    pub time: String,
    /// Greyed: a file gone from the disk.
    pub gone: bool,
}

/// The view as it is being drawn: its painter (clipped to it), its columns, the place reached
/// (`y`, English, already scrolled), and what its buttons asked for.
pub(super) struct Page<'u> {
    pub ui: &'u mut Ui,
    pub p: Painter,
    pub area: Rect,
    pub cols: Cols,
    pub y: f32,
    pub acts: Vec<Act>,
    pub icons: ShellIcons,
}

impl Page<'_> {
    /// Whether anything of English rows `top`..`top + h` is in view.
    pub(super) fn shown(&self, top: f32, h: f32) -> bool {
        top + h > self.area.top() && top < self.area.bottom()
    }

    /// Whether all of them are (a button must be wholly in view to be drawn: buttons aren't
    /// clipped to the view).
    pub(super) fn whole(&self, top: f32, h: f32) -> bool {
        top >= self.area.top() && top + h <= self.area.bottom()
    }

    /// A section's heading: its name, and how many it lists (none: no count).
    pub(super) fn heading(&mut self, title: &str, count: Option<usize>) {
        let c = crate::theme::colors();
        let baseline = self.y + 20.0;
        if self.shown(self.y, HEAD_H) {
            let bold = winui::tahoma_bold();
            let room = self.cols.right - self.cols.left - 60.0;
            let shown = winui::ellipsize(&self.p, &bold, title, room);
            winui::text_font(
                &self.p,
                bold.clone(),
                self.cols.left,
                baseline,
                &shown,
                c.text,
            );
            if let Some(n) = count.filter(|&n| n > 0) {
                let tw = winui::text_width_font(&self.p, bold, &shown);
                winui::text(
                    &self.p,
                    self.cols.left + tw + 8.0,
                    baseline,
                    &crate::i18n::integer(n as u64),
                    c.muted,
                );
            }
            // A hairline under it, the width of the content.
            let line = Rect::from_min_max(
                pos2(self.cols.left, self.y + HEAD_H - 4.0),
                pos2(self.cols.right, self.y + HEAD_H - 3.0),
            );
            self.p.rect_filled(winui::rect(line), 0.0, c.grid);
        }
        self.y += HEAD_H;
    }

    /// An empty section: a quiet card with its icon, what is empty (`title`), how to fill it
    /// (`hint`), and a button that does (`button`, English, translated where it is drawn; "":
    /// none; given before the texts, so the catalog's note for it is its own): true when it was
    /// clicked.
    pub(super) fn empty_card(
        &mut self,
        icon: IconKey,
        button: &str,
        title: &str,
        hint: &str,
        salt: &str,
    ) -> bool {
        let c = crate::theme::colors();
        let h = 58.0;
        let top = self.y + 4.0;
        let mut clicked = false;
        if self.shown(top, h) {
            let card =
                Rect::from_min_max(pos2(self.cols.left, top), pos2(self.cols.right, top + h));
            self.p.rect_stroke(
                winui::rect(card),
                6.0,
                egui::Stroke::new(1.0, c.list_frame),
                egui::StrokeKind::Inside,
            );
            self.icons.paint_in(
                self.ui,
                &self.p,
                icon,
                pos2(self.cols.left + 16.0, top + 21.0),
            );
            let x = self.cols.left + 44.0;
            let mut end = self.cols.right - 16.0;
            if !button.is_empty() {
                let w = winui::button_fit_width(&self.p, button, 90.0, 260.0);
                let at =
                    Rect::from_min_size(pos2(end - w, top + (h - BTN_H) / 2.0), vec2(w, BTN_H));
                if self.whole(at.top(), BTN_H) {
                    clicked = winui::button_light(
                        self.ui,
                        winui::rect(at),
                        button,
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked();
                }
                end -= w + 12.0;
            }
            let bold = winui::tahoma_bold();
            let shown = winui::ellipsize(&self.p, &bold, title, end - x);
            winui::text_font(&self.p, bold, x, top + 25.0, &shown, c.text);
            let (rc, cut) = winui::text_fit(&self.p, x, top + 43.0, hint, c.muted, end);
            if cut {
                winui::full_on_hover(self.ui, rc, ("phones-empty", salt), hint);
            }
        }
        self.y = top + h + 4.0;
        clicked
    }

    /// A row's frame: its hover fill, and (`open`) a double click on it opening the file. True
    /// when it was double-clicked.
    pub(super) fn frame(
        &mut self,
        top: f32,
        h: f32,
        salt: impl std::hash::Hash + std::fmt::Debug,
        open: bool,
    ) -> bool {
        let c = crate::theme::colors();
        let rc = Rect::from_min_max(
            pos2(self.cols.left - 8.0, top),
            pos2(self.cols.right + 8.0, top + h),
        );
        let screen = winui::rect(rc).intersect(winui::rect(self.area));
        if screen.height() <= 0.0 {
            return false;
        }
        let id = egui::Id::unique(("phones-row", salt));
        let sense = if open { Sense::click() } else { Sense::hover() };
        let resp = self.ui.interact(screen, id, sense);
        if resp.hovered() {
            self.p.rect_filled(winui::rect(rc), 5.0, c.subtle_hot);
        }
        open && resp.double_clicked()
    }

    /// A hairline between rows, under the names (not under the icons).
    pub(super) fn divider(&self, at: f32) {
        if !self.shown(at, 1.0) {
            return;
        }
        let c = crate::theme::colors();
        let line = Rect::from_min_max(pos2(self.cols.name, at), pos2(self.cols.right, at + 1.0));
        self.p.rect_filled(winui::rect(line), 0.0, c.grid);
    }

    /// A row's icon, name, state and columns at English `top` (a row [`ROW_H`] tall).
    pub(super) fn facts(
        &mut self,
        top: f32,
        f: &Facts,
        salt: impl std::hash::Hash + std::fmt::Debug,
    ) {
        if !self.shown(top, ROW_H) {
            return;
        }
        let c = crate::theme::colors();
        let cols = self.cols;
        self.icons.paint_in(
            self.ui,
            &self.p,
            f.icon.clone(),
            pos2(cols.left, top + (ROW_H - ICON) / 2.0),
        );
        let ink = if f.gone { c.muted } else { c.text };
        let (rc, cut) = winui::text_fit(&self.p, cols.name, top + 21.0, f.name, ink, cols.name_end);
        if cut {
            winui::full_on_hover(self.ui, rc, ("phones-name", &salt), f.name);
        }
        // The phone under the name when it has no column of its own (and the state doesn't
        // name it already).
        let state = if cols.phone.is_none() && !f.phone.is_empty() && !f.state.contains(f.phone) {
            format!("{} \u{b7} {}", f.phone, f.state)
        } else {
            f.state.to_owned()
        };
        let (rc, cut) = winui::text_fit(
            &self.p,
            cols.name,
            top + 38.0,
            &state,
            f.state_ink,
            cols.name_end,
        );
        if cut {
            winui::full_on_hover(self.ui, rc, ("phones-state", &salt), &state);
        }
        let mid = top + 30.0;
        if let Some(x) = cols.phone {
            let (rc, cut) = winui::text_fit(&self.p, x, mid, f.phone, c.muted, cols.phone_end());
            if cut {
                winui::full_on_hover(self.ui, rc, ("phones-phone", &salt), f.phone);
            }
        }
        if !f.size.is_empty() {
            winui::text_right_within(
                &self.p,
                cols.size_end,
                mid,
                &f.size,
                c.muted,
                cols.size_end - 76.0,
            );
        }
        if let (Some(x), false) = (cols.time, f.time.is_empty()) {
            winui::text_fit(&self.p, x, mid, &f.time, c.muted, cols.actions - COL_GAP);
        }
    }

    /// A row's progress bar under its state (None: how far isn't known yet, a bar running).
    pub(super) fn bar(&self, top: f32, fraction: Option<f32>) {
        let at = top + ROW_H - 7.0;
        if !self.shown(at, 3.0) {
            return;
        }
        let w = (self.cols.name_end - self.cols.name).clamp(0.0, 420.0);
        let rc = Rect::from_min_size(pos2(self.cols.name, at), vec2(w, 3.0));
        match fraction {
            Some(_) => winui::progress_bar(&self.p, rc, fraction, 0.0),
            None => crate::loading::busy_bar(self.ui, &self.p, rc),
        }
    }

    /// A row's buttons, ending before the Forget square's place at the buttons' column's end,
    /// vertically centred in a row `h` tall: the one clicked.
    pub(super) fn buttons(&mut self, top: f32, h: f32, row: &[(Btn, ButtonKind)]) -> Option<Btn> {
        let y = top + (h - BTN_H) / 2.0;
        if !self.whole(y, BTN_H) {
            return None;
        }
        let mut x = self.cols.right - FORGET_W - BTN_GAP;
        let mut hit = None;
        for &(b, kind) in row.iter().rev() {
            let w = btn_w(&self.p, b);
            x -= w;
            let rc = Rect::from_min_size(pos2(x, y), vec2(w, BTN_H));
            if winui::button_light(self.ui, winui::rect(rc), b.label(), kind, false).clicked() {
                hit = Some(b);
            }
            x -= BTN_GAP;
        }
        hit
    }

    /// The Forget square at the buttons' column's end: true when clicked.
    pub(super) fn forget(
        &mut self,
        top: f32,
        h: f32,
        salt: impl std::hash::Hash + std::fmt::Debug,
    ) -> bool {
        let y = top + (h - BTN_H) / 2.0;
        if !self.whole(y, BTN_H) {
            return false;
        }
        let rc = Rect::from_min_size(pos2(self.cols.right - FORGET_W, y), vec2(FORGET_W, BTN_H));
        let screen = winui::rect(rc);
        let id = format!("phones-forget-{}", egui::Id::unique(salt).value());
        let resp = winui::icon_button_light(
            self.ui, screen, &id, true,
            // i18n: the Phones view: tooltip of the small × button: forget this file in the list of what the phones sent (the file stays on the disk)
            "Forget",
        );
        let c = crate::theme::colors();
        let s = egui::Stroke::new(1.3, c.text);
        let m = screen.center();
        let d = 4.0;
        self.p.line_segment([m + vec2(-d, -d), m + vec2(d, d)], s);
        self.p.line_segment([m + vec2(-d, d), m + vec2(d, -d)], s);
        resp.clicked()
    }
}

/// The icon of a file by its name (a link sent: the web's).
pub(super) fn icon_of(name: &str, link: bool) -> IconKey {
    if link {
        return IconKey::ExtLarge("url".into());
    }
    match name.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => IconKey::ExtLarge(ext.to_ascii_lowercase()),
        _ => IconKey::ExtLarge(String::new()),
    }
}
