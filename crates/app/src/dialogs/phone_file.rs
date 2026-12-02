//! A file a paired phone sent: the notice that says so ("Pixel sent you photo.jpg"), with Open,
//! Show in folder and Change folder..., above the other windows without taking the keyboard
//! from the one typed in, until it is answered or closed.

use super::*;

/// What the notice was answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneFileAnswer {
    Open,
    ShowInFolder,
    ChangeFolder,
}

/// The notice for download `id` (client 400 × 112).
pub struct PhoneFile {
    pub id: u64,
    pub device: String,
    pub name: String,
    seen: bool,
}

impl PhoneFile {
    pub fn new(id: u64, device: &str, name: &str) -> PhoneFile {
        PhoneFile {
            id,
            device: device.to_owned(),
            name: name.to_owned(),
            seen: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<PhoneFileAnswer> {
        let id = format!("phone-file-{}", self.id);
        self.seen |= notice_seen(ctx, &id);
        notice(
            ctx,
            &id,
            // i18n: window title: a file a paired phone sent this computer
            "File from a phone",
            [400.0, 112.0],
            false,
            winui::LIGHT_BG(),
            !self.seen,
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    // i18n: a paired phone sent this computer a file; {device} = the phone's name, {file} = the file's name
                    crate::i18n::t("{device} sent you {file}."),
                    &[
                        ("device", &crate::i18n::isolate(&self.device)),
                        ("file", &crate::i18n::isolate(&self.name)),
                    ],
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
                let [open_at, folder_at, change_at, close_at] = winui::button_row_from_left(
                    &p,
                    &[
                        ("Open", 14.0, 80.0),
                        ("Show in folder", 100.0, 100.0),
                        ("Change folder...", 206.0, 100.0),
                        ("Close", 314.0, 73.0),
                    ],
                    6.0,
                    387.0,
                    200.0,
                )[..] else {
                    unreachable!("four buttons")
                };
                let button = |ui: &mut Ui, (x, w): (f32, f32), label: &str, kind| {
                    winui::button_light(ui, r(o, x, 78.0, w, 21.0), label, kind, false).clicked()
                };
                // i18n: the notice of a file from a phone: button: open the file
                if button(ui, open_at, "Open", ButtonKind::Default) {
                    return Outcome::Done(PhoneFileAnswer::Open);
                }
                // i18n: the notice of a file from a phone: button: show the file selected in its folder
                if button(ui, folder_at, "Show in folder", ButtonKind::Normal) {
                    return Outcome::Done(PhoneFileAnswer::ShowInFolder);
                }
                // i18n: the notice of a file from a phone: button: move the file to another folder (chosen with the system's folder picker)
                if button(ui, change_at, "Change folder...", ButtonKind::Normal) {
                    return Outcome::Done(PhoneFileAnswer::ChangeFolder);
                }
                if button(ui, close_at, "Close", ButtonKind::Normal) || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                Outcome::Open
            },
        )
    }
}
