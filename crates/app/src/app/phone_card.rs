//! Dannex for Android: a card in the main window's bottom corner, over the list, with a QR code
//! that the phone's camera opens at the app's page (its APK and how to install it), and Pair a
//! phone... beside it. It stays inside DDM's window: never a window of its own over other
//! programs. Shown once (`settings.phone_card_shown`), a few seconds after a start when nothing
//! else asks first (the language, the browser extension's offer, What's new) and no phone is
//! paired yet; again whenever Help → Dannex for Android... asks for it.

use crate::winui::r;
use egui::vec2;

use super::*;

/// The card's English size (taller by what a long translation's lines need: `grow_extra`).
const W: f32 = 408.0;
const H: f32 = 158.0;
/// The QR code's side, and the room it leaves before the text.
const QR: f32 = 124.0;
const TEXT_X: f32 = 14.0 + QR + 16.0;
/// How long the card takes to rise into place.
const RISE: Duration = Duration::from_millis(220);
/// How long after the start the card waits (the window settles, the first downloads start).
const AFTER_START: Duration = Duration::from_secs(4);

/// The phone app's page on the website: what it does, its APK, how to install it.
pub(super) fn android_page() -> String {
    format!("{}/android.html", crate::help::SITE)
}

/// The card's grow key (its extra height for a long translation, from the frame before).
const GROW: &str = "phone-card";

impl App {
    /// Shows the card once, when its moment comes: the main window shown, the start's own
    /// questions answered, no phone paired (one already paired knows the app).
    pub(super) fn weigh_phone_card(&mut self) {
        if self.settings.phone_card_shown
            || self.phone_card.is_some()
            || !self.whats_new_weighed
            || self.whats_new.is_some()
            || !self.extension_weighed
            || self.extension.is_some()
            || self.lang_picker.is_some()
            || self.hidden
            || self.started.elapsed() < AFTER_START
            || crate::offscreen()
        {
            return;
        }
        self.settings.phone_card_shown = true;
        self.dirty = true;
        let paired = self
            .remote
            .as_ref()
            .is_some_and(|r| !r.devices().is_empty());
        tracing::info!(
            "dannex for android card: {}",
            if paired {
                "a phone is paired, not shown"
            } else {
                "shown"
            }
        );
        if !paired {
            self.phone_card = Some(Instant::now());
        }
    }

    /// `body` without the card's band at the bottom while it shows: what is centred in the list
    /// (its empty state: "No downloads yet") stays above the card, never under it.
    pub(super) fn above_phone_card(&self, ctx: &egui::Context, body: egui::Rect) -> egui::Rect {
        if self.phone_card.is_none() {
            return body;
        }
        let band = H + crate::dialogs::grow_extra(ctx, GROW) + 28.0;
        let mut above = body;
        above.max.y = (body.max.y - band).max(body.min.y + 120.0);
        above
    }

    /// The card over the list `outer` (English), in its bottom corner (the start side's other
    /// end: bottom right, bottom left right to left). Pair a phone... goes to `chosen`.
    pub(super) fn paint_phone_card(
        &mut self,
        ui: &mut Ui,
        outer: egui::Rect,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        let Some(since) = self.phone_card else {
            return;
        };
        let ctx = ui.ctx().clone();
        let extra = crate::dialogs::grow_extra(&ctx, GROW);
        let h = H + extra;
        // Rising into place, eased; then still.
        let t = (since.elapsed().as_secs_f32() / RISE.as_secs_f32()).min(1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        let lift = (1.0 - (1.0 - t) * (1.0 - t)) * 14.0;
        let o = pos2(
            outer.max.x - 14.0 - W,
            outer.max.y - h - 14.0 + (14.0 - lift),
        );
        let p = ui.painter().clone();
        let card = r(o, 0.0, 0.0, W, h);
        // Its own layer of the window: the list under it takes no click or wheel through it.
        ui.interact(
            card,
            egui::Id::unique("phone-card-surface"),
            egui::Sense::click_and_drag(),
        );
        let fade = |c: egui::Color32| c.gamma_multiply(0.35 + 0.65 * t);
        // A soft shadow, then the card: the dialogs' background, the lists' outline.
        for (k, a) in [(6.0, 10u8), (3.0, 18), (1.0, 26)] {
            p.rect_filled(
                card.expand(k).translate(vec2(0.0, k / 2.0)),
                8.0 + k,
                egui::Color32::from_black_alpha(a),
            );
        }
        p.rect_filled(card, 8.0, fade(winui::BG()));
        p.rect_stroke(
            card,
            8.0,
            egui::Stroke::new(1.0, fade(winui::FIELD_EDGE())),
            egui::StrokeKind::Inside,
        );
        // The QR code, black on white whatever the theme (cameras read it so), at the start side.
        let qr = r(o, 14.0, (h - QR) / 2.0, QR, QR);
        p.rect_filled(qr, 6.0, egui::Color32::WHITE);
        crate::remote::paint_qr(&p, qr.shrink(2.0), &android_page());
        // The Comet and the headline on one line.
        egui::Image::new(crate::logo::source(20.0 * ctx.pixels_per_point()))
            .paint_at(ui, r(o, TEXT_X, 16.0, 20.0, 20.0));
        let right = W - 14.0;
        let bold = winui::tahoma_title();
        // i18n: headline of the card in the main window's corner that offers DDM's phone app (shown once); keep the name Dannex as it is
        let headline = crate::i18n::t("Dannex for Android");
        let shown = winui::ellipsize(&p, &bold, headline, right - TEXT_X - 28.0);
        let drawn = winui::text_font(
            &p,
            bold,
            o.x + TEXT_X + 28.0,
            o.y + 31.0,
            &shown,
            winui::TEXT(),
        );
        if shown != headline {
            winui::full_on_hover(ui, drawn, "phone-card-headline", headline);
        }
        // What it is for, under the headline, wrapping in a long language.
        let lines = winui::paragraph(
            &p,
            o.x + TEXT_X,
            o.y + 54.0,
            // i18n: the card offering DDM's phone app (main window's corner, shown once): what scanning its QR code does and what the app is for
            crate::i18n::t(
                "Scan the code with your phone's camera to install the app. Add downloads from your phone, send files both ways, and watch, at home or away.",
            ),
            winui::MUTED(),
            o.x + right,
            15.0,
        );
        let text_bottom = 54.0 + 15.0 * (lines as f32 - 1.0) + 8.0;
        // The buttons under the text, at the far end: Pair a phone... (Options → Remote's
        // pairing) and Not now.
        // i18n: button on the card offering DDM's phone app: opens Options → Remote with the pairing code for a phone
        let pair = "Pair a phone...";
        // i18n: button on the card offering DDM's phone app: closes it (Help → Dannex for Android... shows it again)
        let later = "Not now";
        let placed = winui::buttons_to_right(&p, right, 8.0, &[(pair, 96.0), (later, 73.0)], 170.0);
        let top = text_bottom.max(H - 14.0 - 23.0);
        let paired = winui::button(
            ui,
            r(o, placed[0].0, top, placed[0].1, 23.0),
            pair,
            winui::ButtonKind::Default,
            false,
            None,
        )
        .clicked();
        let closed = winui::button(
            ui,
            r(o, placed[1].0, top, placed[1].1, 23.0),
            later,
            winui::ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        // A long translation's text and buttons need more height: the card grows next frame.
        crate::dialogs::grow_px(&ctx, GROW, top + 23.0 + 14.0 - H);
        if paired {
            self.phone_card = None;
            *chosen = Some((Cmd::PairPhone, None));
        } else if closed {
            self.phone_card = None;
        }
    }
}

#[cfg(test)]
mod tests {
    /// The QR code opens the website's page for the phone app, on the site the program names.
    #[test]
    fn the_code_opens_the_android_page() {
        let page = super::android_page();
        assert!(page.starts_with("https://"), "{page}");
        assert!(page.ends_with("/android.html"), "{page}");
        assert!(qrcodegen::QrCode::encode_text(&page, qrcodegen::QrCodeEcc::Medium).is_ok());
    }
}
