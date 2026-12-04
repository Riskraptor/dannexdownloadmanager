//! Two questions about files between the phones and this computer, so nothing is sent or taken
//! blindly. Before taking a file from a phone that is very large or would leave its drive nearly
//! full: "Pixel wants to send you movie.mkv (9.00 GB)", with why, Take it / Refuse (shown as a
//! notification is, without taking the keyboard). Before sending to a phone that can't take it
//! now: away ("Pixel is away since ...: it gets the file when it's back") with Send anyway /
//! Cancel, or the remote control off, with Turn on and send / Cancel.

use super::*;

/// The question about a file a phone wants to send (client 420 × 128).
pub struct PhoneAsk {
    pub ask: mdm_remote::asks::Ask,
    seen: bool,
}

impl PhoneAsk {
    pub fn new(ask: mdm_remote::asks::Ask) -> PhoneAsk {
        PhoneAsk { ask, seen: false }
    }

    /// `Done(true)`: take it; `Done(false)`: refuse it; `Closed`: not answered (asked again).
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        let id = format!("phone-ask-{}", self.ask.id);
        self.seen |= notice_seen(ctx, &id);
        let (first, why) = crate::phones::ask_text(&self.ask);
        notice(
            ctx,
            &id,
            // i18n: window title: DDM asks whether to take a file a paired phone wants to send (a very large one, or one that would nearly fill the drive)
            "Take this file?",
            [420.0, 128.0],
            false,
            winui::LIGHT_BG(),
            !self.seen,
            |ui, o| {
                let p = ui.painter().clone();
                let n = winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 20.0,
                    &first,
                    winui::LIGHT_TEXT(),
                    o.x + 406.0,
                    14.0,
                );
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 26.0 + 14.0 * n as f32,
                    &why,
                    winui::LIGHT_DISABLED(),
                    o.x + 406.0,
                    14.0,
                );
                let [take_at, refuse_at] = winui::button_row_from_left(
                    &p,
                    &[("Take it", 254.0, 80.0), ("Refuse", 340.0, 66.0)],
                    6.0,
                    407.0,
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                // i18n: the question before taking a file from a phone: button: take the file
                if winui::button_light(
                    ui,
                    r(o, take_at.0, 96.0, take_at.1, 21.0),
                    "Take it",
                    ButtonKind::Default,
                    false,
                )
                .clicked()
                {
                    return Outcome::Done(true);
                }
                // i18n: the question before taking a file from a phone: button: refuse the file (the phone is told)
                if winui::button_light(
                    ui,
                    r(o, refuse_at.0, 96.0, refuse_at.1, 21.0),
                    "Refuse",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    return Outcome::Done(false);
                }
                if winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                Outcome::Open
            },
        )
    }
}

/// Why a send waits for an answer first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendWhy {
    /// The phone isn't reachable now; last seen then (Unix seconds).
    Away(i64),
    /// The remote control is off: no phone reaches DDM.
    Off,
}

/// The question before sending files to a phone that can't take them now (client 420 × 128).
pub struct PhoneSendAsk {
    pub device_id: String,
    pub device: String,
    /// The files (and folders) to send, and the downloads they are (their logs say so).
    pub paths: Vec<PathBuf>,
    pub ids: Vec<u64>,
    pub why: SendWhy,
}

impl PhoneSendAsk {
    /// `Done(())`: send (Send anyway, or Turn on and send); `Closed`: not sent.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let device = crate::i18n::isolate(&self.device);
        let (line, more, go) = match self.why {
            SendWhy::Away(seen) => (
                crate::i18n::fmt(
                    // i18n: before sending to a phone that isn't reachable; {device} = its name, {time} = when it was last seen
                    crate::i18n::t("{device} is away since {time}."),
                    &[("device", &device), ("time", &crate::phones::seen_text(seen))],
                ),
                // i18n: before sending to a phone that isn't reachable: what happens if sent anyway
                crate::i18n::t(
                    "It gets the file when it's back (DDM open on it, on any network): DDM keeps it for a week.",
                )
                .to_owned(),
                // i18n: before sending to a phone that isn't reachable: button: send it all the same (it waits for the phone)
                "Send anyway",
            ),
            SendWhy::Off => (
                // i18n: before sending to a phone while the remote control is off
                crate::i18n::t("Phones can't reach DDM while the remote control is off.").to_owned(),
                crate::i18n::fmt(
                    // i18n: before sending to a phone while the remote control is off: what the button does; {device} = the phone's name
                    crate::i18n::t("Turn it on to send to {device}."),
                    &[("device", &device)],
                ),
                // i18n: before sending to a phone while the remote control is off: button: turn the remote control on, then send
                "Turn on and send",
            ),
        };
        question(
            ctx,
            "phone-send-ask",
            // i18n: window title: before sending a file to a phone that can't take it now
            "Send to phone",
            [420.0, 128.0],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let n = winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 20.0,
                    &line,
                    winui::LIGHT_TEXT(),
                    o.x + 406.0,
                    14.0,
                );
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 26.0 + 14.0 * n as f32,
                    &more,
                    winui::LIGHT_DISABLED(),
                    o.x + 406.0,
                    14.0,
                );
                let [go_at, cancel_at] = winui::button_row_from_left(
                    &p,
                    &[(go, 214.0, 120.0), ("Cancel", 340.0, 66.0)],
                    6.0,
                    407.0,
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                if winui::button_light(
                    ui,
                    r(o, go_at.0, 96.0, go_at.1, 21.0),
                    go,
                    ButtonKind::Default,
                    false,
                )
                .clicked()
                    || winui::enter_pressed(ui)
                {
                    return Outcome::Done(());
                }
                if winui::button_light(
                    ui,
                    r(o, cancel_at.0, 96.0, cancel_at.1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                    || winui::escape_pressed(ui)
                {
                    return Outcome::Closed;
                }
                Outcome::Open
            },
        )
    }
}
