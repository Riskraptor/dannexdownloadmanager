//! File Properties' two rows for a finished download: its SHA-256 (with Copy) and what is known
//! of its safety (with Check on VirusTotal, which opens the hash's page in the browser: nothing
//! is uploaded, no key needed).

use egui::{Pos2, Ui};

use super::{progress, queued, short_hash, summary, vt_page, want};
use crate::model::Item;
use crate::winui::{self, ButtonKind, r};

/// The rows' height, their separator under them included.
pub const ROWS_H: f32 = 56.0;

/// The rows' labels (File Properties sizes its labels' column by the widest).
pub const LABELS: [&str; 2] = [
    // i18n: File Properties: label before the finished file's SHA-256 hash (a fingerprint of its content); the name of the hash stays as it is
    "SHA-256:",
    // i18n: File Properties: label before what is known of the file's safety (VirusTotal's verdict, a program in disguise…)
    "Safety:",
];

/// Draw them from `top` (the separator above them is the caller's), values from `col`.
pub fn rows(ui: &mut Ui, o: Pos2, top: f32, col: f32, item: &Item) {
    let asking = super::vt::asking(item.id);
    let p = ui.painter().clone();
    let ink = winui::LIGHT_TEXT();
    let folder = item.safety.as_ref().is_some_and(|f| f.folder);
    let sha = item
        .safety
        .as_ref()
        .and_then(|f| f.sha256.clone())
        .filter(|_| !folder);
    // A finished file without a hash (finished before DDM hashed them, or its hash was cut
    // short and the file changed): hashed now, asked once while the window is open.
    let asked = egui::Id::unique(("safety-want", item.id));
    if sha.is_none()
        && !folder
        && !ui
            .ctx()
            .data(|d| d.get_temp::<bool>(asked).unwrap_or(false))
    {
        ui.ctx().data_mut(|d| d.insert_temp(asked, true));
        want(item.id);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }

    // SHA-256 and Copy.
    let copied_key = egui::Id::unique(("safety-copied", item.id));
    let copied = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(copied_key))
        .is_some_and(|t| ui.input(|i| i.time) - t < 1.5);
    let copy_label = if copied {
        // i18n: File Properties: the Copy button's label for a moment after the hash was copied
        crate::i18n::mark("Copied")
    } else {
        // i18n: File Properties: button that copies the file's SHA-256 hash
        crate::i18n::mark("Copy")
    };
    let copy_w = winui::button_fit_width(&p, copy_label, 73.0, 120.0);
    let copy_x = 466.0 - copy_w;
    winui::text(
        &p,
        o.x + 11.0,
        o.y + top + 18.0,
        crate::i18n::t(LABELS[0]),
        ink,
    );
    match (&sha, progress(item.id)) {
        (Some(h), _) => {
            let room = copy_x - 8.0 - col;
            let shown = if winui::text_width(&p, h) <= room {
                h.clone()
            } else {
                // Its start and end, as long as the room allows.
                let mut keep = 16;
                while keep > 4 && winui::text_width(&p, &short_hash(h, keep)) > room {
                    keep -= 1;
                }
                short_hash(h, keep)
            };
            let rect = winui::text(&p, o.x + col, o.y + top + 18.0, &shown, ink);
            winui::copyable(ui, rect, ("safety-sha", item.id), h, shown != *h);
        }
        (None, Some((done, total))) => {
            let pct = done
                .saturating_mul(100)
                .checked_div(total)
                .map_or(100, |p| p.min(99));
            winui::text(
                &p,
                o.x + col,
                o.y + top + 18.0,
                &crate::i18n::fmt(
                    // i18n: File Properties → SHA-256 while it is being computed; {percent} how far ("42%")
                    crate::i18n::t("Computing... {percent}"),
                    &[("percent", &crate::i18n::percent(pct as f64 / 100.0, 0))],
                ),
                winui::MUTED(),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        (None, None) => {
            // A folder has no one hash (its programs are checked one by one); a file gone from
            // its place has none to compute.
            let waiting = !folder && queued(item.id);
            let what = if waiting {
                // i18n: File Properties → SHA-256 before it is computed (it starts at once)
                crate::i18n::t("Computing...")
            } else {
                "—"
            };
            winui::text(&p, o.x + col, o.y + top + 18.0, what, winui::MUTED());
            if waiting {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
    }
    let copy = winui::button_light(
        ui,
        r(o, copy_x, top + 4.0, copy_w, 21.0),
        copy_label,
        if sha.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        },
        false,
    )
    .clicked();
    if copy && let Some(h) = &sha {
        crate::copy_text(ui.ctx(), h.clone());
        let now = ui.input(|i| i.time);
        ui.ctx().data_mut(|d| d.insert_temp(copied_key, now));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1600));
    }

    // Safety and Check on VirusTotal.
    let vt_w = winui::button_fit_width(&p, "Check on VirusTotal", 73.0, 200.0);
    let vt_x = 466.0 - vt_w;
    winui::text(
        &p,
        o.x + 11.0,
        o.y + top + 44.0,
        crate::i18n::t(LABELS[1]),
        ink,
    );
    let (tone, line) = summary(item, asking);
    let dot = tone.color();
    // A dot in the line's colour before it, as a status light.
    let dot_at = winui::rect(egui::Rect::from_min_size(
        o + egui::vec2(col, top + 35.0),
        egui::vec2(8.0, 8.0),
    ))
    .center();
    p.circle_filled(dot_at, 4.0, dot);
    let text_ink = match tone {
        super::Tone::Plain => ink,
        t => t.color(),
    };
    winui::fit(
        ui,
        &p,
        o.x + col + 14.0,
        o.y + top + 44.0,
        &line,
        text_ink,
        o.x + vt_x - 8.0,
        ("safety-line", item.id),
    );
    let check = winui::button_light(
        ui,
        r(o, vt_x, top + 30.0, vt_w, 21.0),
        // i18n: File Properties: button that opens the file's page on VirusTotal's site by its SHA-256 (nothing is uploaded); VirusTotal is a name
        "Check on VirusTotal",
        if sha.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        },
        false,
    )
    .clicked();
    if check
        && let Some(h) = &sha
        && !crate::offscreen()
    {
        crate::launch::open(vt_page(h));
    }
    winui::etched_h(&p, o.x + 11.0, o.y + top + ROWS_H, 456.0);
}
