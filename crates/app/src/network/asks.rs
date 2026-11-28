//! The network's questions and notes: before a download whose size would take a cap past its
//! limit starts, when a download the person started must wait (a metered connection, cheap
//! hours), and when a cap is reached.

use egui::vec2;

use super::plan::Cap;
use crate::dialogs::{Outcome, grow_extra, grow_to, question, window};
use crate::winui::{self, ButtonKind, r};

/// "Download anyway?" before a download would pass a cap, or when one the person started must
/// wait. `Done(true)`: download it anyway; `Done(false)` or closed: it waits.
pub struct CapAsk {
    pub id: u64,
    title: &'static str,
    text: String,
}

impl CapAsk {
    /// Download `id` (`name`, `size` bytes still to come, when known) waits, for `reason`.
    pub fn waiting(id: u64, name: &str, size: Option<u64>, reason: super::Reason) -> Self {
        let title = match reason {
            // i18n: title of the window saying a download waits because the connection is metered
            super::Reason::Metered => crate::i18n::mark("Metered connection"),
            // i18n: title of the window saying a download waits for the data plan's cheap hours
            super::Reason::Cheap(_) => crate::i18n::mark("Cheap hours"),
            super::Reason::Cap(_) | super::Reason::WouldPass(_) => crate::i18n::mark("Data cap"),
        };
        let name = match size {
            Some(s) => format!("{} ({})", crate::i18n::isolate(name), super::size(s)),
            None => crate::i18n::isolate(name),
        };
        CapAsk {
            id,
            title,
            // The name on a line of its own (a paragraph's own break), the reason under it.
            text: format!("{name}\n\n{}", super::reason_long(reason)),
        }
    }

    /// Download `id` (`name`, `size` bytes still to come) would take `cap` to `after` of `limit`.
    pub fn new(id: u64, name: &str, size: u64, cap: Cap, after: u64, limit: u64) -> Self {
        let sizes = [
            ("name", crate::i18n::isolate(name)),
            ("size", super::size(size)),
            ("after", super::size(after)),
            ("limit", super::size(limit)),
        ];
        let sizes: Vec<(&str, &str)> = sizes.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let text = crate::i18n::fmt(
            match cap {
                // i18n: asked before a download starts; {name} the file, {size} what is left of it, {after} the month's traffic with it, {limit} the data plan's monthly cap
                Cap::Month => crate::i18n::t(
                    "{name} ({size}) would take this month to {after}, past its {limit} cap.",
                ),
                // i18n: asked before a download starts; {name} the file, {size} what is left of it, {after} today's traffic with it, {limit} the data plan's daily cap
                Cap::Day => crate::i18n::t(
                    "{name} ({size}) would take today to {after}, past its {limit} cap.",
                ),
            },
            &sizes,
        );
        CapAsk {
            id,
            // i18n: title of the data plan's windows (Scheduler → Data plan)
            title: crate::i18n::mark("Data cap"),
            text,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        let key = "cap-ask";
        let extra = grow_extra(ctx, key);
        question(
            ctx,
            key,
            self.title,
            [420.0, 92.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    &self.text,
                    winui::LIGHT_TEXT(),
                    o.x + 406.0,
                    13.0,
                );
                grow_to(ui.ctx(), key, lines, 2);
                let o = o + vec2(0.0, extra);
                let [anyway_at, wait_at] = winui::buttons_to_right(
                    &p,
                    406.0,
                    8.0,
                    &[("Download anyway", 110.0), ("Wait", 80.0)],
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let anyway = winui::button_light(
                    ui,
                    r(o, anyway_at.0, 58.0, anyway_at.1, 23.0),
                    "Download anyway",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                let wait = winui::button_light(
                    ui,
                    r(o, wait_at.0, 58.0, wait_at.1, 23.0),
                    // i18n: button in the window saying a download waits (Data cap, Metered connection, Cheap hours): it waits
                    "Wait",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if anyway {
                    Outcome::Done(true)
                } else if wait || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Done(false)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A cap is reached: downloads wait until the day or the month starts again.
pub struct CapNotice {
    text: String,
}

impl CapNotice {
    /// `cap` reached at `limit` bytes; downloads go on `when` (a date, as the interface writes
    /// one).
    pub fn new(cap: Cap, limit: u64, when: &str) -> Self {
        let text = match cap {
            Cap::Month => crate::i18n::fmt(
                // i18n: the data plan's monthly cap is reached; {limit} the cap, {date} the day the month starts again
                crate::i18n::t("This month's {limit} cap is reached. Downloads wait until {date}."),
                &[("limit", &super::size(limit)), ("date", when)],
            ),
            Cap::Day => crate::i18n::fmt(
                // i18n: the data plan's daily cap is reached; {limit} the cap
                crate::i18n::t("Today's {limit} cap is reached. Downloads wait until tomorrow."),
                &[("limit", &super::size(limit))],
            ),
        };
        CapNotice { text }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let key = "cap-notice";
        let extra = grow_extra(ctx, key);
        window(
            ctx,
            key,
            "Data cap",
            [400.0, 86.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    &self.text,
                    winui::LIGHT_TEXT(),
                    o.x + 386.0,
                    13.0,
                );
                grow_to(ui.ctx(), key, lines, 2);
                let o = o + vec2(0.0, extra);
                let ok = winui::button_light(
                    ui,
                    r(o, 313.0, 52.0, 73.0, 23.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if ok || winui::enter_pressed(ui) || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
