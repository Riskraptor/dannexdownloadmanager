//! A paired phone asks for torrent search to be turned on (its Search tab, while the search is
//! off here): the notice that says so ("Pixel asks to turn on torrent search"), with Turn on
//! and Not now. The phone can't turn it on itself: the person at the computer chooses. Above
//! the other windows without taking the keyboard from the one typed in, until answered.

use super::*;

/// The notice for a request from `device` (client 400 × 112).
pub struct SearchAsk {
    pub device: String,
}

impl SearchAsk {
    pub fn new(device: &str) -> SearchAsk {
        SearchAsk {
            device: device.to_owned(),
        }
    }

    /// Done(true): Turn on; Done(false) or Closed: not now.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        notice(
            ctx,
            "search-ask-on",
            // i18n: window title: a paired phone asks this computer to turn torrent search on
            "Torrent search",
            [400.0, 112.0],
            false,
            winui::LIGHT_BG(),
            true,
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    // i18n: a paired phone asks this computer to turn torrent search on; {device} = the phone's name
                    crate::i18n::t(
                        "{device} asks to turn on torrent search. DDM then looks at the DHT for torrents in the background, within the share set in Search's settings.",
                    ),
                    &[("device", &crate::i18n::isolate(&self.device))],
                );
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 18.0,
                    &line,
                    winui::LIGHT_TEXT(),
                    o.x + 386.0,
                    14.0,
                );
                let [on_at, later_at] = winui::button_row_from_left(
                    &p,
                    &[("Turn on", 220.0, 80.0), ("Not now", 306.0, 80.0)],
                    6.0,
                    387.0,
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let button = |ui: &mut Ui, (x, w): (f32, f32), label: &str, kind| {
                    winui::button_light(ui, r(o, x, 78.0, w, 21.0), label, kind, false).clicked()
                };
                // i18n: the notice of a phone asking for torrent search: button: turns it on
                if button(ui, on_at, "Turn on", ButtonKind::Default) {
                    return Outcome::Done(true);
                }
                // i18n: the notice of a phone asking for torrent search: button: leaves it off
                if button(ui, later_at, "Not now", ButtonKind::Normal) || winui::escape_pressed(ui)
                {
                    return Outcome::Done(false);
                }
                Outcome::Open
            },
        )
    }
}
