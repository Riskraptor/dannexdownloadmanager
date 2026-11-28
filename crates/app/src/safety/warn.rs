//! The warning before a downloaded program opens: its name, the one reason that matters, where
//! it came from, and two buttons, "Don't open" (the default: Enter and Escape) and "Open anyway".

use egui::{Pos2, Rect, Ui, pos2, vec2};

use super::{Held, Tone, warning_text};
use crate::dialogs::{Outcome, grow_extra, grow_to, question};
use crate::winui::{self, ButtonKind, r};

pub struct WarnDialog {
    pub held: Held,
    name: String,
    /// The site it came from ("downloads.example"); none for a torrent's.
    from: Option<String>,
}

impl WarnDialog {
    pub fn new(held: Held, from: Option<String>) -> Self {
        let name = held
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        WarnDialog { held, name, from }
    }

    /// `Done` on Open anyway; `Closed` on Don't open (or the close box).
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        const ID: &str = "safety-warning";
        const W: f32 = 430.0;
        let extra = grow_extra(ctx, ID);
        question(
            ctx,
            ID,
            // i18n: window title: the warning before a downloaded program opens (flagged by VirusTotal, a program in disguise, or from an unusual source)
            "Safety warning",
            [W, 132.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| self.body(ui, o, W, extra),
        )
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2, w: f32, extra: f32) -> Outcome<()> {
        let p = ui.painter().clone();
        let tone = if self.held.warning.is_danger() {
            Tone::Danger
        } else {
            Tone::Caution
        };
        shield(&p, r(o, 16.0, 16.0, 30.0, 36.0), tone.color());
        let x = 62.0;
        let title = crate::i18n::fmt(
            // i18n: the warning before a downloaded program opens: its first line; {file} the file's name
            crate::i18n::t("Open {file}?"),
            &[("file", &crate::i18n::isolate(&self.name))],
        );
        winui::fit(
            ui,
            &p,
            o.x + x,
            o.y + 27.0,
            &title,
            winui::LIGHT_TEXT(),
            o.x + w - 14.0,
            "safety-warning-title",
        );
        let reason = warning_text(&self.held.warning);
        let lines = winui::paragraph(
            &p,
            o.x + x,
            o.y + 47.0,
            &reason,
            tone.color(),
            o.x + w - 14.0,
            13.0,
        );
        grow_to(ui.ctx(), "safety-warning", lines, 1);
        if let Some(site) = &self.from {
            winui::fit(
                ui,
                &p,
                o.x + x,
                o.y + 66.0 + extra,
                &crate::i18n::fmt(
                    // i18n: the warning before a downloaded program opens: the site it was downloaded from; {site} its name ("downloads.example")
                    crate::i18n::t("From {site}"),
                    &[("site", &crate::i18n::ltr(site))],
                ),
                winui::MUTED(),
                o.x + w - 14.0,
                "safety-warning-site",
            );
        }
        // Don't open last (the cancel's place), the default; Open anyway before it.
        let dont_w = winui::button_fit_width(&p, "Don't open", 84.0, 160.0);
        let open_w = winui::button_fit_width(&p, "Open anyway", 84.0, 180.0);
        let y = 96.0 + extra;
        let dont_x = w - 12.0 - dont_w;
        let open_x = dont_x - 8.0 - open_w;
        let open = winui::button_light(
            ui,
            r(o, open_x, y, open_w, 23.0),
            // i18n: button of the warning before a downloaded program opens: open it all the same
            "Open anyway",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let dont = winui::button_light(
            ui,
            r(o, dont_x, y, dont_w, 23.0),
            // i18n: button of the warning before a downloaded program opens: leave it unopened (the safe choice, the default)
            "Don't open",
            ButtonKind::Default,
            false,
        )
        .clicked();
        if open {
            Outcome::Done(())
        } else if dont || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }
}

/// A shield in `color` with an exclamation mark cut out of it, filling `rc`.
fn shield(p: &egui::Painter, rc: Rect, color: egui::Color32) {
    let (x0, y0, w, h) = (rc.left(), rc.top(), rc.width(), rc.height());
    let at = |fx: f32, fy: f32| pos2(x0 + w * fx, y0 + h * fy);
    let points = vec![
        at(0.5, 0.0),
        at(0.78, 0.09),
        at(1.0, 0.13),
        at(1.0, 0.46),
        at(0.94, 0.66),
        at(0.80, 0.83),
        at(0.5, 1.0),
        at(0.20, 0.83),
        at(0.06, 0.66),
        at(0.0, 0.46),
        at(0.0, 0.13),
        at(0.22, 0.09),
    ];
    p.add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
    let ink = winui::LIGHT_BG();
    let bar = Rect::from_min_size(
        at(0.5, 0.22) - vec2(w * 0.07, 0.0),
        vec2(w * 0.14, h * 0.38),
    );
    p.rect_filled(bar, w * 0.07, ink);
    p.circle_filled(at(0.5, 0.74), w * 0.085, ink);
}
