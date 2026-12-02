//! Another computer's DDM asks to pair with this one (LAN Boost) while no Pair with DDM window is
//! open here: the prompt, with the code both screens show, and Pair, Codes differ, Not now.
//! Shown above the other windows without taking the keyboard from the one typed in (as a
//! notification), until it is answered or the request ends; then what came of it, when the
//! person had answered.

use super::*;

/// The prompt (client 380 × 178).
#[derive(Default)]
pub struct PairAsk {
    /// Clicked (or activated) once: a window like any other from then on.
    seen: bool,
    /// Pair or Codes differ was clicked: what comes of it is said.
    answered: bool,
    /// The name of the computer that asked (kept once the request ends).
    name: String,
}

impl PairAsk {
    /// Shows the request `lan` has; `Closed` once it is over (answered and said, or gone).
    pub fn show(&mut self, ctx: &egui::Context, lan: &mdm_lan::Lan) -> Outcome<()> {
        let id = "lan-pair-ask";
        self.seen |= notice_seen(ctx, id);
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let request = lan.request();
        let view = lan.pairing();
        if let Some(r) = &request {
            self.name = r.name.clone();
        }
        // The request ended before the person answered it (the other side gave up, it ran out):
        // nothing to say.
        if request.is_none() && !self.answered {
            return Outcome::Closed;
        }
        notice(
            ctx,
            id,
            // i18n: window title: another computer's DDM asks to pair with this one (LAN Boost); keep DDM as it is
            "Pair with DDM",
            [380.0, 178.0],
            false,
            winui::LIGHT_BG(),
            !self.seen,
            |ui, o| {
                let p = ui.painter().clone();
                let who = crate::i18n::isolate(&self.name);
                let line = |y: f32, s: &str, ink: egui::Color32| {
                    winui::paragraph(&p, o.x + 14.0, o.y + y, s, ink, o.x + 366.0, 14.0);
                };
                let close = |ui: &mut Ui, label: &str| {
                    winui::button_light(
                        ui,
                        r(o, 294.0, 146.0, 73.0, 21.0),
                        label,
                        ButtonKind::Default,
                        false,
                    )
                    .clicked()
                        || winui::escape_pressed(ui)
                        || winui::enter_pressed(ui)
                };
                let Some(req) = &request else {
                    // Answered here, and over: paired, or why not.
                    let (text, ink) = match &view {
                        mdm_lan::PairView::Paired(_) => (
                            crate::i18n::fmt(
                                // i18n: the pairing prompt, done: the two DDMs are paired; {device} = the other computer's name
                                crate::i18n::t("{device} is paired."),
                                &[("device", &who)],
                            ),
                            winui::LIGHT_TEXT(),
                        ),
                        mdm_lan::PairView::Failed(mdm_lan::pair::Failure::Mismatch) => (
                            // i18n: the pairing prompt: Codes differ was clicked; the computers weren't paired
                            crate::i18n::t("The codes differ: not paired.").to_owned(),
                            crate::theme::colors().error_strong,
                        ),
                        _ => (
                            // i18n: the pairing prompt: the other computer cancelled, or its code ran out
                            crate::i18n::t("The other computer cancelled.").to_owned(),
                            crate::theme::colors().error_strong,
                        ),
                    };
                    line(24.0, &text, ink);
                    return if close(ui, "Done") {
                        Outcome::Done(())
                    } else {
                        Outcome::Open
                    };
                };
                line(
                    16.0,
                    &crate::i18n::fmt(
                        // i18n: the pairing prompt: another computer's DDM asks to pair with this one, to share downloads (LAN Boost); {device} = its name; keep DDM and LAN Boost as they are
                        crate::i18n::t("{device} asks to pair with this DDM (LAN Boost)."),
                        &[("device", &who)],
                    ),
                    winui::LIGHT_TEXT(),
                );
                line(
                    38.0,
                    &crate::i18n::fmt(
                        // i18n: the pairing prompt: compare the code below with the one the other computer shows; {device} = its name
                        crate::i18n::t("Pair only if {device} shows this code too:"),
                        &[("device", &who)],
                    ),
                    winui::LIGHT_TEXT(),
                );
                let big = egui::FontId::new(30.0, winui::tahoma_bold().family);
                let shown = crate::i18n::ltr(&mdm_lan::pair::protocol::shown(&req.code));
                let w = winui::text_width_font(&p, big.clone(), &shown);
                winui::text_font(
                    &p,
                    big,
                    o.x + ((380.0 - w) / 2.0).floor(),
                    o.y + 94.0,
                    &shown,
                    winui::LIGHT_TEXT(),
                );
                if req.here {
                    line(
                        112.0,
                        &crate::i18n::fmt(
                            // i18n: the pairing prompt: Pair was clicked here; waiting for the other computer's click; {device} = its name
                            crate::i18n::t("Waiting for {device}..."),
                            &[("device", &who)],
                        ),
                        winui::LIGHT_DISABLED(),
                    );
                    return Outcome::Open;
                }
                if req.there {
                    line(
                        112.0,
                        &crate::i18n::fmt(
                            // i18n: the pairing prompt: the other computer clicked Pair already; {device} = its name
                            crate::i18n::t("{device} is ready."),
                            &[("device", &who)],
                        ),
                        winui::LIGHT_TEXT(),
                    );
                }
                let [pair_at, differ_at, later_at] = winui::button_row_from_left(
                    &p,
                    &[
                        ("Pair", 14.0, 100.0),
                        ("Codes differ", 122.0, 110.0),
                        ("Not now", 294.0, 73.0),
                    ],
                    8.0,
                    367.0,
                    200.0,
                )[..] else {
                    unreachable!("three buttons")
                };
                let button = |ui: &mut Ui, (x, w): (f32, f32), label: &str, kind| {
                    winui::button_light(ui, r(o, x, 146.0, w, 21.0), label, kind, false).clicked()
                };
                // i18n: the pairing prompt: button: the codes match, pair the two computers
                if button(ui, pair_at, "Pair", ButtonKind::Default) {
                    self.answered = true;
                    lan.approve();
                }
                // i18n: the pairing prompt: button: the other computer shows another code (stops this pairing)
                if button(ui, differ_at, "Codes differ", ButtonKind::Normal) {
                    self.answered = true;
                    lan.reject();
                }
                // i18n: the pairing prompt: button: don't pair now (the other computer isn't asked again for a while)
                if button(ui, later_at, "Not now", ButtonKind::Normal) || winui::escape_pressed(ui)
                {
                    lan.decline();
                    return Outcome::Closed;
                }
                Outcome::Open
            },
        )
    }
}
