//! Refresh download address's notice: a card in the main window's bottom corner, over the list,
//! for each download that waits for a new address (the newest three, stacked), as the Dannex for
//! Android card is drawn (phone_card.rs): what to do (click the download link on the page that
//! just opened, or copy it), with Paste a link instead... and Cancel; then that the new address
//! was taken (for a moment), or that no new address came in time (until closed). It stays inside
//! DDM's window: never a window of its own over other programs.

use crate::refresh::Phase;
use crate::winui::r;
use egui::vec2;

use super::*;

/// The card's English size (taller by what a long translation's lines need: `grow_extra`).
const W: f32 = 408.0;
const H: f32 = 112.0;
/// The cards shown at most (the newest).
const SHOWN: usize = 3;

/// What a card's button asks.
enum Pressed {
    Paste(u64),
    Cancel(u64),
    Close(u64),
}

impl App {
    /// The cards over the list `outer` (English), in its bottom corner, above the Dannex for
    /// Android card when that shows.
    pub(super) fn paint_refresh_cards(&mut self, ui: &mut Ui, outer: egui::Rect) {
        let all = self.refreshing.waits.all();
        if all.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let mut bottom = outer.max.y - 14.0;
        if self.phone_card.is_some() {
            bottom = self.above_phone_card(&ctx, outer).max.y - 14.0;
        }
        let limit = crate::refresh::wait_limit();
        let minutes = limit.as_secs().div_ceil(60).max(1);
        let mut pressed = None;
        let shown: Vec<_> = all.iter().rev().take(SHOWN).cloned().collect();
        for w in shown {
            let key = format!("refresh-card-{}", w.id);
            let h = H + crate::dialogs::grow_extra(&ctx, &key);
            let o = pos2(outer.max.x - 14.0 - W, bottom - h);
            bottom -= h + 10.0;
            let card = r(o, 0.0, 0.0, W, h);
            // Its own layer of the window: the list under it takes no click or wheel through it.
            ui.interact(
                card,
                egui::Id::unique(("refresh-card-surface", w.id)),
                egui::Sense::click_and_drag(),
            );
            for (k, a) in [(6.0, 10u8), (3.0, 18), (1.0, 26)] {
                p.rect_filled(
                    card.expand(k).translate(vec2(0.0, k / 2.0)),
                    8.0 + k,
                    egui::Color32::from_black_alpha(a),
                );
            }
            p.rect_filled(card, 8.0, winui::BG());
            p.rect_stroke(
                card,
                8.0,
                egui::Stroke::new(1.0, winui::FIELD_EDGE()),
                egui::StrokeKind::Inside,
            );
            let file = crate::i18n::isolate(&w.file);
            let (headline, body) = texts(w.phase, &file, minutes);
            egui::Image::new(crate::logo::source(20.0 * ctx.pixels_per_point()))
                .paint_at(ui, r(o, 14.0, 12.0, 20.0, 20.0));
            let bold = winui::tahoma_title();
            let room = W - 14.0 - 42.0;
            let shown = winui::ellipsize(&p, &bold, &headline, room);
            let drawn = winui::text_font(&p, bold, o.x + 42.0, o.y + 27.0, &shown, winui::TEXT());
            if shown != headline {
                winui::full_on_hover(ui, drawn, format!("{key}-headline"), &headline);
            }
            let lines = winui::paragraph(
                &p,
                o.x + 14.0,
                o.y + 50.0,
                &body,
                winui::MUTED(),
                o.x + W - 14.0,
                15.0,
            );
            let text_bottom = 50.0 + 15.0 * (lines as f32 - 1.0) + 10.0;
            // i18n: button of Refresh download address's notice in the main window: opens a small window to paste the download's new link by hand
            let paste = crate::i18n::mark("Paste a link instead...");
            let buttons: Vec<(&str, f32)> = match w.phase {
                Phase::Looking => vec![("Cancel", 73.0)],
                Phase::Waiting { .. } => vec![(paste, 140.0), ("Cancel", 73.0)],
                Phase::GaveUp => vec![("Close", 73.0)],
                Phase::Taken { .. } => Vec::new(),
            };
            let top = text_bottom.max(H - 14.0 - 23.0);
            let at = winui::buttons_to_right(&p, W - 14.0, 8.0, &buttons, 200.0);
            for ((label, _), (x, bw)) in buttons.iter().zip(at) {
                let kind = if *label == paste {
                    winui::ButtonKind::Default
                } else {
                    winui::ButtonKind::Normal
                };
                if winui::button(ui, r(o, x, top, bw, 23.0), label, kind, false, None).clicked() {
                    pressed = Some(match (*label, w.phase) {
                        (l, _) if l == paste => Pressed::Paste(w.id),
                        (_, Phase::GaveUp) => Pressed::Close(w.id),
                        _ => Pressed::Cancel(w.id),
                    });
                }
            }
            let used = if buttons.is_empty() {
                text_bottom
            } else {
                top + 23.0 + 14.0
            };
            crate::dialogs::grow_px(&ctx, &key, used - H);
        }
        match pressed {
            Some(Pressed::Paste(id)) => self.refresh_paste(id),
            Some(Pressed::Cancel(id)) => self.refresh_cancel(id),
            Some(Pressed::Close(id)) => {
                self.refreshing.waits.end(id);
            }
            None => {}
        }
    }
}

/// A card's headline and text for a download (`file`, isolated) at `phase`; `minutes`: how long
/// a wait lasts.
fn texts(phase: Phase, file: &str, minutes: u64) -> (String, String) {
    let with_file = |text: &str| crate::i18n::fmt(text, &[("file", file)]);
    match phase {
        Phase::Looking => (
            crate::i18n::t("Looking for a new address...").to_owned(),
            // i18n: Refresh download address's notice in the main window while DDM looks by itself for a new link to the file on the web page the download came from ({file}: its name)
            with_file(crate::i18n::t(
                "DDM is looking for a new link to {file} on the page it came from.",
            )),
        ),
        Phase::Waiting { opened: true } => (
            crate::i18n::t("Waiting for a new address").to_owned(),
            // i18n: Refresh download address's notice in the main window: the web page the download came from just opened in the browser; the person clicks its download link (or copies it) and DDM takes that new link for the waiting download ({file}: its name) and resumes it
            with_file(crate::i18n::t(
                "Click the download link on the page that just opened (or copy it). DDM takes the new address for {file} and goes on.",
            )),
        ),
        Phase::Waiting { opened: false } => (
            crate::i18n::t("Waiting for a new address").to_owned(),
            // i18n: Refresh download address's notice in the main window when DDM has no web page to open for the download: the person clicks its download link in the browser again (or copies it) and DDM takes that new link ({file}: the download's name)
            with_file(crate::i18n::t(
                "Click the download link for {file} in your browser again (or copy it). DDM takes the new address and goes on.",
            )),
        ),
        Phase::Taken { again, .. } => (
            // i18n: headline of Refresh download address's notice in the main window once a new link was taken: the same words as the right-click menu's item
            crate::i18n::t("Refresh download address").to_owned(),
            if again {
                with_file(crate::i18n::t(
                    "New address taken: downloading {file} again from the start",
                ))
            } else {
                with_file(crate::i18n::t("New address taken: resuming {file}"))
            },
        ),
        Phase::GaveUp => (
            // i18n: headline of Refresh download address's notice in the main window once it stopped waiting for a new link (none came in time)
            crate::i18n::t("No new address came").to_owned(),
            crate::i18n::fmt(
                // i18n: Refresh download address's notice: it waited {minutes} minutes for a new link to {file} and stopped; Refresh download address (the right-click menu's item, same words) starts it again
                &crate::i18n::tn(
                    minutes,
                    "DDM waited {minutes} minute for a new address for {file} and stopped waiting. Choose Refresh download address to try again.",
                    "DDM waited {minutes} minutes for a new address for {file} and stopped waiting. Choose Refresh download address to try again.",
                ),
                &[("minutes", &crate::i18n::integer(minutes)), ("file", file)],
            ),
        ),
    }
}
