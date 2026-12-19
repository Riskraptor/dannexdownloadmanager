//! Files coming from a paired phone, as a download's progress window shows one: opened as the
//! first bytes are announced, above the other windows without taking the keyboard from the one
//! typed in, it names each moment ("Waiting for Pixel to start", "Receiving from Pixel" with how
//! far, how fast, how long left and how the bytes come, "No bytes from Pixel for 40 sec" with why
//! that is likely and what to do, "Checking...", "Saved in Video"), with Hide and Cancel while it
//! comes, and Open, Show in folder and Change folder... once it is saved. Files sent together
//! (several at once, a folder) share one window: "3 of 12 files".

use mdm_remote::receiving::{Stage, UploadView};

use super::*;

/// What the window was answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneFileAnswer {
    Open,
    ShowInFolder,
    ChangeFolder,
    /// Stop receiving what is still coming of it.
    Cancel,
}

/// The window of one file from a phone, or of the files sent with it (client 440 × 180).
pub struct PhoneFile {
    /// What it follows: the batch's id, or the one upload's.
    pub key: String,
    pub device: String,
}

/// The files of a group, as one: how many are saved of how many, the bytes of them all, and the
/// file shown (the one coming now, else the last).
pub struct Group<'a> {
    pub shown: &'a UploadView,
    pub saved: usize,
    pub files: usize,
    pub have: u64,
    pub size: u64,
    /// Every file of it is saved.
    pub done: bool,
}

/// The group of `views` (one file's, or a batch's, newest first).
pub fn group<'a>(views: &[&'a UploadView]) -> Option<Group<'a>> {
    let first = *views.first()?;
    let saved = views.iter().filter(|v| v.stage == Stage::Saved).count();
    let files = views
        .iter()
        .filter_map(|v| v.batch_files)
        .max()
        .map_or(views.len(), |n| (n as usize).max(views.len()));
    let shown = views
        .iter()
        .find(|v| v.stage != Stage::Saved)
        .copied()
        .unwrap_or(first);
    Some(Group {
        shown,
        saved,
        files,
        have: views.iter().map(|v| v.have).sum(),
        size: views.iter().map(|v| v.size).sum(),
        done: saved >= files,
    })
}

impl PhoneFile {
    pub fn new(key: &str, device: &str) -> PhoneFile {
        PhoneFile {
            key: key.to_owned(),
            device: device.to_owned(),
        }
    }

    /// Shows the group `views` (its files now, newest first); `Closed` when hidden or closed.
    pub fn show(&mut self, ctx: &egui::Context, views: &[&UploadView]) -> Outcome<PhoneFileAnswer> {
        let Some(g) = group(views) else {
            return Outcome::Closed;
        };
        let id = format!("phone-file-{}", self.key);
        notice(
            ctx,
            &id,
            // i18n: window title: a file (or files) a paired phone sends this computer
            "File from a phone",
            [440.0, 180.0],
            false,
            winui::LIGHT_BG(),
            // On top until closed, as IDM's (dialogs::notice).
            true,
            |ui, o| {
                let p = ui.painter().clone();
                let v = g.shown;
                // The file, and for files sent together, which of how many.
                let name = match &v.folder {
                    Some(f) => format!("{}/{}", f, v.name),
                    None => v.name.clone(),
                };
                let first = if g.files > 1 {
                    crate::i18n::fmt(
                        // i18n: the window of files sent together from a phone; {done} = how many are saved, {files} = how many in all, {file} = the one shown
                        crate::i18n::t("{done} of {files} files \u{2014} {file}"),
                        &[
                            ("done", &g.saved.to_string()),
                            ("files", &g.files.to_string()),
                            ("file", &crate::i18n::isolate(&name)),
                        ],
                    )
                } else {
                    crate::i18n::isolate(&name)
                };
                let (rect, cut) = winui::label_into(
                    &p,
                    o.x + 14.0,
                    o.y + 20.0,
                    &first,
                    winui::LIGHT_TEXT(),
                    o.x + 432.0,
                    o.x + 14.0,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "phone-file-name", &first);
                }
                let head = if g.done && g.files > 1 {
                    crate::i18n::fmt(
                        // i18n: every file sent together from a phone is saved; {device} = the phone's name, {folder} = the folder they are in
                        crate::i18n::t("{device} sent you these files. Saved in {folder}"),
                        &[
                            ("device", &crate::i18n::isolate(&self.device)),
                            (
                                "folder",
                                &crate::i18n::isolate(&crate::phones::folder_name(&v.dest)),
                            ),
                        ],
                    )
                } else {
                    crate::phones::headline(v)
                };
                let ink = match v.stage {
                    Stage::Stalled(_) | Stage::Mismatch => crate::theme::colors().error_strong,
                    _ => winui::LIGHT_TEXT(),
                };
                let (rect, cut) = winui::label_into(
                    &p,
                    o.x + 14.0,
                    o.y + 40.0,
                    &head,
                    ink,
                    o.x + 432.0,
                    o.x + 14.0,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "phone-file-head", &head);
                }
                // How far: the group's bytes (a waiting file runs its bar along).
                let fraction = match v.stage {
                    Stage::Waiting | Stage::Asking if g.have == 0 => None,
                    _ if g.size == 0 => Some(1.0),
                    _ => Some(g.have as f32 / g.size as f32),
                };
                let bar = r(o, 14.0, 50.0, 412.0, 6.0);
                match fraction {
                    Some(_) => winui::progress_bar(&p, bar, fraction, 0.0),
                    None => crate::loading::busy_bar(ui, &p, bar),
                }
                let details = crate::phones::details(v);
                let (rect, cut) = winui::label_into(
                    &p,
                    o.x + 14.0,
                    o.y + 74.0,
                    &details,
                    winui::LIGHT_DISABLED(),
                    o.x + 432.0,
                    o.x + 14.0,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "phone-file-details", &details);
                }
                if let Some(why) = crate::phones::stalled_why(v) {
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 94.0,
                        &why,
                        winui::LIGHT_TEXT(),
                        o.x + 426.0,
                        14.0,
                    );
                }
                let button = |ui: &mut Ui, (x, w): (f32, f32), label: &str, kind| {
                    winui::button_light(ui, r(o, x, 148.0, w, 21.0), label, kind, false).clicked()
                };
                if g.done {
                    if g.files > 1 {
                        let [folder_at, close_at] = winui::button_row_from_left(
                            &p,
                            &[("Show in folder", 14.0, 100.0), ("Close", 354.0, 73.0)],
                            6.0,
                            427.0,
                            200.0,
                        )[..] else {
                            unreachable!("two buttons")
                        };
                        // i18n: the window of a file from a phone: button: show the file selected in its folder
                        if button(ui, folder_at, "Show in folder", ButtonKind::Default) {
                            return Outcome::Done(PhoneFileAnswer::ShowInFolder);
                        }
                        if button(ui, close_at, "Close", ButtonKind::Normal)
                            || winui::escape_pressed(ui)
                        {
                            return Outcome::Closed;
                        }
                        return Outcome::Open;
                    }
                    let [open_at, folder_at, change_at, close_at] = winui::button_row_from_left(
                        &p,
                        &[
                            ("Open", 14.0, 80.0),
                            ("Show in folder", 100.0, 100.0),
                            ("Change folder...", 206.0, 100.0),
                            ("Close", 354.0, 73.0),
                        ],
                        6.0,
                        427.0,
                        200.0,
                    )[..] else {
                        unreachable!("four buttons")
                    };
                    // i18n: the window of a file from a phone: button: open the file
                    if button(ui, open_at, "Open", ButtonKind::Default) {
                        return Outcome::Done(PhoneFileAnswer::Open);
                    }
                    // i18n: the window of a file from a phone: button: show the file selected in its folder
                    if button(ui, folder_at, "Show in folder", ButtonKind::Normal) {
                        return Outcome::Done(PhoneFileAnswer::ShowInFolder);
                    }
                    // i18n: the window of a file from a phone: button: move the file to another folder (chosen with the system's folder picker)
                    if button(ui, change_at, "Change folder...", ButtonKind::Normal) {
                        return Outcome::Done(PhoneFileAnswer::ChangeFolder);
                    }
                    if button(ui, close_at, "Close", ButtonKind::Normal)
                        || winui::escape_pressed(ui)
                    {
                        return Outcome::Closed;
                    }
                    return Outcome::Open;
                }
                // Still coming: hide the window (it goes on, in the Phones view), or stop it.
                let [hide_at, cancel_at] = winui::button_row_from_left(
                    &p,
                    &[("Hide", 274.0, 73.0), ("Cancel", 354.0, 73.0)],
                    6.0,
                    427.0,
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                // i18n: the window of a file coming from a phone: button: hide the window (the file keeps coming; the Phones view shows it)
                if button(ui, hide_at, "Hide", ButtonKind::Default) || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                // i18n: the window of a file coming from a phone: button: stop receiving it (what came is deleted)
                if button(ui, cancel_at, "Cancel", ButtonKind::Normal) {
                    return Outcome::Done(PhoneFileAnswer::Cancel);
                }
                Outcome::Open
            },
        )
    }
}
