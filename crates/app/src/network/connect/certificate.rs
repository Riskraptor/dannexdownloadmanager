//! A server's certificate that nobody this computer knows vouches for, shown to the person: who
//! signed it, until when, its fingerprint; and allowed for that server if they say so.

use egui::vec2;
use mdm_engine::CertFault;
use mdm_engine::tls::shown::{Shown, written};

use crate::dialogs::{Outcome, grow_extra, grow_px, question};
use crate::i18n::{fmt, isolate, ltr, t};
use crate::winui::{self, ButtonKind, r};

const W: f32 = 460.0;
const KEY: &str = "cert-ask";

/// "Allow this certificate?" `Done(true)`: it is allowed for `host`, and download `id` goes on.
pub struct CertAsk {
    pub id: u64,
    pub host: String,
    fault: CertFault,
    shown: Shown,
    /// Another one was allowed for this server.
    pub changed: bool,
}

impl CertAsk {
    pub fn new(id: u64, host: String, fault: CertFault, shown: Shown) -> Self {
        CertAsk {
            id,
            host,
            fault,
            shown,
            changed: false,
        }
    }

    pub fn fingerprint(&self) -> String {
        written(&self.shown.fingerprint)
    }

    /// Its label and value on each line.
    fn rows(&self) -> Vec<(&'static str, String)> {
        let of = |name: &str| match name {
            // i18n: a certificate's window, beside "Issued to" or "Issued by": the certificate doesn't say
            "" => t("(not said)").to_owned(),
            name => isolate(name),
        };
        let issuer = match self.shown.by_itself() {
            // i18n: a certificate's window, beside "Issued by": the server signed its certificate itself
            true => t("itself").to_owned(),
            false => of(&self.shown.issuer),
        };
        let until = self.shown.until.map_or(String::new(), |t| {
            let t: chrono::DateTime<chrono::Local> = t.into();
            crate::regional::short_date(t.date_naive())
        });
        let print = self.fingerprint();
        let (first, second) = print.split_at_checked(48).unwrap_or((&print, ""));
        vec![
            // i18n: a certificate's window: label before the name it was given to
            (t("Issued to:"), of(&self.shown.owner)),
            // i18n: a certificate's window: label before the name of who signed it
            (t("Issued by:"), issuer),
            // i18n: a certificate's window: label before the last day it is valid
            (t("Valid until:"), until),
            ("SHA-256:", ltr(first)),
            ("", ltr(second)),
        ]
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        let extra = grow_extra(ctx, KEY);
        question(
            ctx,
            KEY,
            // i18n: title of the window that shows a server's certificate and asks whether DDM may take it
            "Allow this certificate?",
            [W, 210.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::LIGHT_TEXT();
                let mut y = 24.0;
                let mut say = |y: &mut f32, text: &str, ink| {
                    let (x, right) = (o.x + 16.0, o.x + W - 16.0);
                    let lines = winui::paragraph(&p, x, o.y + *y, text, ink, right, 14.0);
                    *y += 14.0 * lines.max(1) as f32 + 8.0;
                };
                let fault = crate::errors::certificate(&self.host, &self.fault);
                say(&mut y, &format!("{fault}."), ink);
                if self.changed {
                    say(
                        &mut y,
                        // i18n: a certificate's window, in red: the user allowed another certificate of this server before
                        t(
                            "This isn't the certificate you allowed before. It may have been renewed, or somebody may be in between: compare the fingerprint.",
                        ),
                        crate::theme::colors().error_strong,
                    );
                }
                let rows = self.rows();
                let wide = rows.iter().map(|(l, _)| winui::text_width(&p, l).ceil());
                let x = 28.0 + wide.fold(60.0, f32::max);
                for (i, (label, value)) in rows.iter().enumerate() {
                    winui::text(&p, o.x + 16.0, o.y + y, label, ink);
                    winui::fit(
                        ui,
                        &p,
                        o.x + x,
                        o.y + y,
                        value,
                        ink,
                        o.x + W - 16.0,
                        ("cert-row", i),
                    );
                    y += 16.0;
                }
                y += 8.0;
                say(
                    &mut y,
                    &fmt(
                        // i18n: a certificate's window; {server} = the server's name; keep "Options → Connection" as those are named in your language
                        t(
                            "Allow it only if the server is yours, or if its owner gave you this fingerprint. DDM then takes this very certificate from {server} and no other, and asks again when it changes. Options → Connection forgets it.",
                        ),
                        &[("server", &ltr(&self.host))],
                    ),
                    ink,
                );
                // The buttons sit at 175 in a window of 210: the text ends 8 px above them.
                grow_px(ui.ctx(), KEY, y - 175.0);
                let o = o + vec2(0.0, extra);
                // i18n: button: the server's certificate is taken from now on
                let allow_label = "Allow it";
                let [allow_at, cancel_at] = winui::buttons_to_right(
                    &p,
                    W - 16.0,
                    8.0,
                    &[(allow_label, 90.0), ("Cancel", 80.0)],
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let allow = winui::button_light(
                    ui,
                    r(o, allow_at.0, 175.0, allow_at.1, 23.0),
                    allow_label,
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, cancel_at.0, 175.0, cancel_at.1, 23.0),
                    "Cancel",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if allow {
                    return Outcome::Done(true);
                }
                if cancel || winui::enter_pressed(ui) || winui::escape_pressed(ui) {
                    return Outcome::Done(false);
                }
                Outcome::Open
            },
        )
    }
}
