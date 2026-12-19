//! The browsers' rows, drawn: a name, how the extension stands there, which copy, and the one
//! button that takes it further. Test browser integration and the offer's window share them.

use egui::{Color32, Pos2, Ui};

use super::status::{Next, Row};
use super::words::{Mark, said};
use crate::dialogs::{grow_extra, grow_px};
use crate::winui::{self, ButtonKind, r};

/// The room planned for the rows before they are measured (three browsers).
pub const PLANNED: f32 = 132.0;
const LINE: f32 = 14.0;
const PAD: f32 = 8.0;
const BUTTON: f32 = 25.0;

/// What the rows need beyond [`PLANNED`], as measured at the last frame (less than nothing for
/// fewer of them).
pub fn extra(ctx: &egui::Context, key: &str) -> f32 {
    // Kept as the whole height: `grow_px` keeps nothing below zero.
    match grow_extra(ctx, key) {
        h if h > 0.0 => h - PLANNED,
        _ => 0.0,
    }
}

/// A time, as the rows write it.
fn when(at: u64) -> String {
    crate::phones::seen_text(i64::try_from(at).unwrap_or(0))
}

/// The rows from English (`x`, `y`) to `right`, or their bones while the first look is on its
/// way (`rows` None). Returns the row whose button was pressed.
pub fn rows<'a>(
    ui: &mut Ui,
    key: &str,
    rows: Option<&'a [Row]>,
    from: Pos2,
    right: f32,
    surface: Color32,
) -> Option<&'a Row> {
    let p = ui.painter().clone();
    let id = egui::Id::unique(("browser-rows", key));
    let waiting = crate::loading::shown(ui, id, rows.is_none());
    let alpha = crate::loading::arrived(ui, id, rows.is_some());
    let Some(rows) = rows else {
        if let Some(a) = waiting {
            let bones = (0..3).flat_map(|k| {
                let y = from.y + k as f32 * PLANNED / 3.0 + PAD;
                [
                    (from.x + 20.0, y + 3.0, 150.0 - 20.0 * k as f32, 9.0),
                    (from.x + 20.0, y + 19.0, 230.0, 9.0),
                    (right - 130.0, y, 130.0, BUTTON),
                ]
            });
            let bones = bones.map(|(x, y, w, h)| r(Pos2::ZERO, x, y, w, h));
            crate::loading::bones(ui, &p, surface, a, bones);
        }
        return None;
    };
    ui.multiply_opacity(alpha);
    let p = if alpha < 1.0 { ui.painter().clone() } else { p };
    let said: Vec<_> = rows.iter().map(|r| said(r, when)).collect();
    // One width for every button: a column of them, as wide as the longest label here.
    let width = said
        .iter()
        .filter_map(|s| s.button)
        .map(|l| winui::button_fit_width(&p, l, 120.0, 200.0))
        .fold(0.0, f32::max);
    let text_end = if width > 0.0 {
        right - width - 12.0
    } else {
        right
    };
    let mut pressed = None;
    let mut y = from.y;
    for (k, (row, s)) in rows.iter().zip(&said).enumerate() {
        if k > 0 {
            winui::etched_h(&p, from.x, y, right - from.x);
        }
        let x = from.x + 20.0;
        let mut base = y + PAD + 11.0;
        let (mark, color) = match s.mark {
            Mark::Good => ("\u{2714}", winui::SUCCESS()),
            Mark::Quiet => ("\u{2714}", winui::MUTED()),
            Mark::Needs => ("!", winui::ERROR()),
            Mark::Absent => ("\u{2013}", winui::MUTED()),
        };
        winui::text(&p, from.x + 2.0, base, mark, color);
        let bold = winui::tahoma_bold();
        let name_w = winui::text_width_font(&p, bold.clone(), &s.name).min(text_end - x);
        let shown = winui::ellipsize(&p, &bold, &s.name, text_end - x);
        winui::text_font(&p, bold, x, base, &shown, winui::TEXT());
        // Beside the name while it fits there, else under it.
        let state_x = x + name_w + 12.0;
        if state_x + winui::text_width(&p, &s.state) <= text_end {
            winui::text(&p, state_x, base, &s.state, color);
        } else {
            base += LINE;
            let lines = winui::paragraph(&p, x, base, &s.state, color, text_end, LINE);
            base += LINE * lines.saturating_sub(1) as f32;
        }
        for line in &s.more {
            base += LINE + 1.0;
            let lines = winui::paragraph(&p, x, base, line, winui::MUTED(), text_end, LINE);
            base += LINE * lines.saturating_sub(1) as f32;
        }
        let h = (base + 5.0 + PAD - y).max(BUTTON + 2.0 * PAD);
        if let Some(label) = s.button {
            let rc = r(Pos2::ZERO, right - width, y + PAD, width, BUTTON);
            let kind = match row.next {
                // The one thing that makes the browser work stands out; the rest is quiet.
                Next::Add(_) | Next::TurnOn(_) | Next::Safari | Next::Guide => ButtonKind::Accent,
                _ => ButtonKind::Normal,
            };
            if winui::button(ui, rc, label, kind, false, None).clicked() {
                pressed = Some(row);
            }
        }
        y += h;
    }
    ui.set_opacity(1.0);
    grow_px(ui.ctx(), key, y - from.y);
    pressed
}

/// Does what `row`'s button says. True for Safari's, whose steps the window opens itself.
pub fn act(row: &Row) -> bool {
    use mdm_ipc::extension::{GUIDE_DOC, help_doc};
    match &row.next {
        Next::Nothing => {}
        Next::Safari => return true,
        Next::Guide => crate::help::open_page(GUIDE_DOC),
        Next::Help(section) => crate::help::open_page(&help_doc(section)),
        Next::Add(url) | Next::GetStores(url) | Next::TurnOn(url) | Next::Update(url) => {
            // Never a person's own browser from a test's run.
            if crate::offscreen() {
                return false;
            }
            match &row.program {
                #[cfg(windows)]
                Some(program) => crate::win32::open_in(program, url),
                #[cfg(unix)]
                Some(program) => crate::unix::open_in(program, url),
                None => crate::launch::open(url),
            }
        }
    }
    false
}
