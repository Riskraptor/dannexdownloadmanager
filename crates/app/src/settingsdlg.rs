//! The windows of DDM's settings as a file (crate::settingsfile): Tasks → Export → DDM settings
//! asks whether the passwords go too, and Tasks → Import → DDM settings lists what a file would
//! change, to tick before anything is taken over ([`Review`]).

mod review;

pub use self::review::{Ask, Review};

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use egui::{Ui, vec2};

use crate::dialogs::{Outcome, window};
use crate::settings::Settings;
use crate::settingsfile;
use crate::winui::{self, ButtonKind, ERROR, LIGHT_BG, LIGHT_TEXT, MUTED, r, text};

const W: f32 = 450.0;
const H: f32 = 238.0;
/// A password shorter than this is tried through in no time.
const SHORTEST: usize = 8;

/// An answer on its way from another thread.
struct Coming<T>(Receiver<T>);

impl<T: Send + 'static> Coming<T> {
    fn ask(ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) -> Coming<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        crate::launch::spawn("settings file", move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        Coming(rx)
    }

    /// The answer, once it is there; `gone` when none will come (no thread, a panic).
    fn get(&self, gone: impl FnOnce() -> T) -> Option<T> {
        match self.0.try_recv() {
            Ok(v) => Some(v),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(gone()),
        }
    }
}

/// Tasks → Export → DDM settings.
#[derive(Default)]
pub struct Export {
    secrets: bool,
    password: String,
    again: String,
    /// Being written there.
    writing: Option<(PathBuf, Coming<Result<(), String>>)>,
    saved: Option<PathBuf>,
    /// Why it wasn't saved, or what is still missing.
    wrong: Option<String>,
}

impl Export {
    /// False once it is done with.
    pub fn show(&mut self, ctx: &egui::Context, settings: &Settings) -> bool {
        let outcome = window(
            ctx,
            "settings-export",
            // i18n: title of the window saving DDM's settings to a file
            "Export DDM settings",
            [W, H],
            false,
            LIGHT_BG(),
            |ui, o| match &self.saved {
                Some(path) => saved(ui, o, path),
                None => self.body(ui, o, settings),
            },
        );
        matches!(outcome, Outcome::Open)
    }

    /// What the password boxes lack, when they are needed.
    fn lacks(&self) -> Option<String> {
        if !self.secrets {
            return None;
        }
        if self.password.chars().count() < SHORTEST {
            return Some(crate::i18n::tn(
                SHORTEST as u64,
                // i18n: Export DDM settings: the password typed is too short
                "The password needs at least {n} character.",
                "The password needs at least {n} characters.",
            ));
        }
        (self.password != self.again).then(|| {
            // i18n: Export DDM settings: the password typed the second time is another one
            crate::i18n::t("The two passwords aren't the same.").to_owned()
        })
    }

    fn body(&mut self, ui: &mut Ui, o: egui::Pos2, settings: &Settings) -> Outcome<()> {
        let p = ui.painter().clone();
        let right = o.x + W - 14.0;
        winui::paragraph(
            &p,
            o.x + 14.0,
            o.y + 26.0,
            // i18n: Export DDM settings: what the window does
            crate::i18n::t(
                "Saves DDM's settings to a file, to take to another computer or to keep. Your downloads aren't in it.",
            ),
            LIGHT_TEXT(),
            right,
            16.0,
        );
        let free = self.writing.is_none();
        let before = self.secrets;
        winui::checkbox_light(
            ui,
            o + vec2(14.0, 60.0),
            &mut self.secrets,
            // i18n: Export DDM settings: checkbox: passwords, sites' sign-ins and accounts' keys go into the file too, locked with a password
            "With my passwords, sign-ins and keys",
            free,
        );
        winui::paragraph(
            &p,
            o.x + 30.0,
            o.y + 88.0,
            // i18n: Export DDM settings: under the checkbox about passwords
            crate::i18n::t(
                "Locked in the file with a password you choose. Nobody can open them without it.",
            ),
            MUTED(),
            right,
            15.0,
        );
        let on = self.secrets && free;
        let labels = [
            crate::i18n::mark("Password:"),
            // i18n: Export DDM settings: label before the box where the password is typed a second time
            crate::i18n::mark("Once more:"),
        ];
        let field = winui::label_column(&p, o.x + 30.0, &labels, o.x + 130.0) - o.x;
        let ink = if on { LIGHT_TEXT() } else { MUTED() };
        let mut typed = false;
        for (i, label) in labels.iter().enumerate() {
            let y = 120.0 + 27.0 * i as f32;
            text(&p, o.x + 30.0, o.y + y + 15.0, crate::i18n::t(label), ink);
            let value = if i == 0 {
                &mut self.password
            } else {
                &mut self.again
            };
            let rc = r(o, field, y, W - 14.0 - field, 21.0);
            let box_ = winui::password_light(ui, rc, value, on);
            typed |= box_.changed();
            // Ticked: the password is what comes next.
            if i == 0 && on && !before {
                box_.request_focus();
            }
        }
        if typed || before != self.secrets {
            self.wrong = None;
        }
        if let Some(wrong) = &self.wrong {
            let (x, y) = (o.x + 14.0, o.y + 192.0);
            winui::fit(ui, &p, x, y, wrong, ERROR(), right, "settings-export-wrong");
        }

        // i18n: button in Export DDM settings: choose where, and save
        let save_label = crate::i18n::mark("Save as...");
        let top = H - 34.0;
        let [save_at, cancel_at] = winui::button_row(
            &p,
            &[
                (save_label, W - 14.0 - 90.0 - 10.0 - 90.0, 90.0),
                ("Cancel", W - 14.0 - 90.0, 90.0),
            ],
            10.0,
            14.0,
            200.0,
        )[..] else {
            unreachable!("two buttons")
        };
        let kind = if free {
            ButtonKind::Default
        } else {
            ButtonKind::Disabled
        };
        let at = |(x, w): (f32, f32)| r(o, x, top, w, 23.0);
        let save = winui::button_light(ui, at(save_at), save_label, kind, false).clicked()
            || winui::enter_pressed(ui);
        let cancel =
            winui::button_light(ui, at(cancel_at), "Cancel", ButtonKind::Normal, false).clicked();
        if save && free {
            self.wrong = self.lacks();
            if self.wrong.is_none() {
                choose(ui.ctx());
            }
        }
        if let Some(path) = winui::picked(ui.ctx(), KEY) {
            let (settings, to) = (settings.clone(), path.clone());
            let password = self.secrets.then(|| self.password.clone());
            let coming = Coming::ask(ui.ctx(), move || write(&settings, password.as_deref(), &to));
            self.writing = Some((path, coming));
        }
        if let Some((path, coming)) = &self.writing
            && let Some(done) = coming.get(|| Err(String::new()))
        {
            match done {
                Ok(()) => self.saved = Some(path.clone()),
                Err(e) => {
                    self.wrong = Some(crate::i18n::fmt(
                        // i18n: Export DDM settings: the file couldn't be written; {error} says why
                        crate::i18n::t("The settings could not be saved: {error}"),
                        &[("error", &e)],
                    ));
                }
            }
            self.writing = None;
        }
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    /// Off-screen pictures (`/show settings-export:...`): as if ticked, typed, or saved.
    pub fn sample(state: &str) -> Export {
        let mut e = Export::default();
        match state {
            "passwords" => {
                e.secrets = true;
                e.password = "a sample password".into();
                e.again = "a sample".into();
                e.wrong = e.lacks();
            }
            "saved" => {
                // Made up: a picture never shows whose computer it was taken on.
                let folder = if cfg!(windows) {
                    r"D:\Backup"
                } else {
                    "/media/backup"
                };
                e.saved = Some(std::path::Path::new(folder).join(settingsfile::FILE_NAME));
            }
            _ => {}
        }
        e
    }
}

const KEY: &str = "settings-export-file";

fn choose(ctx: &egui::Context) {
    let title = crate::i18n::t("Export DDM settings").to_owned();
    winui::start_pick(ctx, KEY, move || {
        // Off-screen test runs have no file dialog to answer.
        if let Some(path) = std::env::var_os("MDM_TEST_EXPORT_TO").filter(|_| crate::offscreen()) {
            return Some(PathBuf::from(path));
        }
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("JSON", &["json"])
            .set_file_name(settingsfile::FILE_NAME)
            .save_file()
    });
}

/// The settings written to `to`, whole or not at all.
fn write(settings: &Settings, password: Option<&str>, to: &Path) -> Result<(), String> {
    // Only when the system gives no random numbers to lock with.
    let text = settingsfile::export(settings, password)
        .ok_or_else(|| crate::i18n::t("unknown").to_owned())?;
    craft_atomic::atomic_write(to, text.as_bytes()).map_err(|e| e.to_string())
}

/// The window once the file is there.
fn saved(ui: &mut Ui, o: egui::Pos2, path: &Path) -> Outcome<()> {
    let p = ui.painter().clone();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let icon = crate::fileicons::Kind::File(&name);
    crate::fileicons::paint_at(ui, &p, icon, o + vec2(14.0, 18.0), 32.0);
    let (x, right) = (o.x + 58.0, o.x + W - 14.0);
    // i18n: Export DDM settings: the file was written; its name and folder follow
    let done = crate::i18n::t("The settings are saved in:");
    winui::fit(
        ui,
        &p,
        x,
        o.y + 30.0,
        done,
        LIGHT_TEXT(),
        right,
        "set-saved",
    );
    let shown = crate::i18n::ltr(&path.display().to_string());
    winui::fit(ui, &p, x, o.y + 48.0, &shown, MUTED(), right, "set-path");
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 86.0,
        // i18n: Export DDM settings, once saved: how the file is used on the other computer; "Tasks", "Import" and "DDM settings" are that menu's own words
        crate::i18n::t(
            "On the other computer, choose Tasks → Import → DDM settings. DDM then lists what would change, before anything does.",
        ),
        LIGHT_TEXT(),
        right,
        16.0,
    );
    let top = H - 34.0;
    let [folder_at, close_at] = winui::button_row(
        &p,
        &[
            ("Show in folder", W - 14.0 - 90.0 - 10.0 - 110.0, 110.0),
            ("Close", W - 14.0 - 90.0, 90.0),
        ],
        10.0,
        14.0,
        220.0,
    )[..] else {
        unreachable!("two buttons")
    };
    let at = |(x, w): (f32, f32)| r(o, x, top, w, 23.0);
    let folder = at(folder_at);
    if winui::button_light(ui, folder, "Show in folder", ButtonKind::Normal, false).clicked() {
        crate::dialogs::show_in_folder(path);
    }
    let close = at(close_at);
    let closed = winui::button_light(ui, close, "Close", ButtonKind::Default, false).clicked();
    if closed || winui::enter_pressed(ui) || winui::escape_pressed(ui) {
        return Outcome::Closed;
    }
    Outcome::Open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_asked_twice() {
        let mut e = Export::default();
        assert_eq!(e.lacks(), None);
        e.secrets = true;
        assert!(e.lacks().is_some());
        e.password = "long enough".into();
        assert!(e.lacks().is_some());
        e.again = "long enough".into();
        assert_eq!(e.lacks(), None);
        // Letters are counted, not bytes.
        e.password = "ąęł".into();
        e.again = e.password.clone();
        assert!(e.lacks().is_some());
    }

    #[test]
    fn written_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("kept.json");
        write(&Settings::default(), None, &to).unwrap();
        let text = std::fs::read_to_string(&to).unwrap();
        assert!(settingsfile::read(&text).is_ok());
        assert!(write(&Settings::default(), None, &dir.path().join("no/kept.json")).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
