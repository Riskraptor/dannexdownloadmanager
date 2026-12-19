//! Tasks → Export → DDM settings and Tasks → Import → DDM settings: the file read beside the
//! window, and the settings taken over put to use at once (crate::settingsfile, settingsdlg.rs).

use std::io::Read as _;

use super::*;
use crate::settingsdlg::{Ask, Export, Review};
use crate::settingsfile::{self, Change, File};

/// A settings file as read beside the window, with what it would change.
pub(super) struct SettingsRead {
    name: String,
    live: Box<Settings>,
    read: Result<(File, Vec<Change>), String>,
}

/// The file at `path` and its changes to `live`.
fn read(path: &std::path::Path, live: Box<Settings>) -> SettingsRead {
    let text = || -> Result<String, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(settingsfile::MOST_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|e| {
                crate::i18n::fmt(
                    crate::i18n::t("The file could not be read: {error}"),
                    &[("error", &e.to_string())],
                )
            })?;
        if bytes.len() as u64 > settingsfile::MOST_BYTES {
            return Err(settingsfile::Unread::Other.text().to_owned());
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    let read = text().and_then(|text| {
        let file = settingsfile::read(&text).map_err(|e| e.text().to_owned())?;
        let changes = settingsfile::changes(&live, &file);
        Ok((file, changes))
    });
    SettingsRead {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        live,
        read,
    }
}

impl App {
    /// Tasks → Export → DDM settings.
    pub(super) fn export_settings(&mut self, ctx: &egui::Context) {
        if self.desk.settings_out.is_some() {
            dialogs::raise(ctx, dialogs::dialog_viewport("settings-export"));
        } else {
            self.desk.settings_out = Some(Export::default());
        }
    }

    /// Tasks → Import → DDM settings: the file chosen comes to [`App::read_settings`].
    pub(super) fn import_settings(&mut self, ctx: &egui::Context) {
        if self.desk.settings_in.is_some() {
            dialogs::raise(ctx, dialogs::dialog_viewport("settings-import"));
            return;
        }
        let title = crate::i18n::t("Import DDM settings").to_owned();
        // i18n: the kind of file Tasks → Import → DDM settings lists
        let kind = crate::i18n::t("DDM settings").to_owned();
        let all = crate::i18n::t("All files").to_owned();
        winui::start_pick(&self.ui_ctx, "app-settings-import", move || {
            // Off-screen test runs have no file dialog to answer.
            if let Some(path) =
                std::env::var_os("MDM_TEST_IMPORT_FROM").filter(|_| crate::offscreen())
            {
                return Some(PathBuf::from(path));
            }
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter(kind, &["json"])
                .add_filter(all, &["*"])
                .pick_file()
        });
    }

    pub(super) fn read_settings(&mut self, path: PathBuf) {
        let live = Box::new(self.settings.clone());
        self.ask_beside(move || Beside::Settings(read(&path, live)));
    }

    /// The file read: its changes shown, or why there are none.
    pub(super) fn settings_read(&mut self, answer: SettingsRead) {
        let title = crate::i18n::mark("Import DDM settings");
        match answer.read {
            Err(e) => self.notice = Some((title, e)),
            Ok((file, changes)) if changes.is_empty() && file.locked.is_none() => {
                // i18n: Tasks → Import → DDM settings: the file has nothing that isn't so already
                let same = crate::i18n::t("This file's settings are the ones DDM has already.");
                self.notice = Some((title, same.to_owned()));
            }
            Ok((file, changes)) => {
                let review = Review::new(answer.name, file, changes, answer.live);
                self.desk.settings_in = Some(review);
            }
        }
    }

    /// The two windows, answered.
    pub(super) fn settings_file_answers(&mut self, ctx: &egui::Context) {
        if let Some(e) = &mut self.desk.settings_out
            && !e.show(ctx, &self.settings)
        {
            self.desk.settings_out = None;
        }
        let Some(mut review) = self.desk.settings_in.take() else {
            return;
        };
        match review.show(ctx) {
            Some(Ask::Close) => {}
            Some(Ask::Put { from, to }) => {
                let before = self.settings.clone();
                let new = Settings::merge_changes(&before, &from, &to);
                self.put_settings(new, ctx);
                // Undone: the window has nothing more to say.
                if !review.is_done() {
                    review.replaces(&before);
                    review.took(&self.settings);
                    self.desk.settings_in = Some(review);
                }
                ctx.request_repaint();
            }
            None => self.desk.settings_in = Some(review),
        }
    }

    /// The settings become `new`, all of them at once: Options' (`apply_options`), and those of
    /// the View menu and the other windows, which each act when they are changed there.
    fn put_settings(&mut self, new: Settings, ctx: &egui::Context) {
        let before = self.settings.clone();
        let after = new.after.clone();
        // Finished torrents start or stop being shared as the new settings say.
        self.change_sharing(|app| app.apply_options(new));
        self.settings.after = after;
        if self.settings.language != before.language {
            self.settings.language_asked = true;
            crate::i18n::set_lang(self.settings.language.as_deref());
            crate::theme::language_fonts(ctx);
            if let Some(tray) = &self.tray {
                tray.relabel();
            }
        }
        let s = &self.settings;
        if s.theme != before.theme || s.theme_looks != before.theme_looks {
            let id = s.theme.clone();
            crate::theme::set_accent(crate::look::accent_of(&s.theme_looks, &id));
            crate::theme::select(&id, ctx);
            crate::theme::apply_theme(ctx);
            crate::theme::apply_mode(ctx);
            self.caption_set = false;
        }
        self.theme_checked = None;
        if self.settings.interface_size != before.interface_size {
            crate::scale::set(ctx, self.settings.interface_size);
        }
        #[cfg(windows)]
        if self.settings.smooth_text != before.smooth_text {
            crate::theme::set_smooth_text(ctx, self.settings.smooth_text);
        }
        let size = self.settings.drop_target_size.min(2);
        self.settings.drop_target_size = size;
        if let Some(d) = &mut self.drop_target
            && size != before.drop_target_size
        {
            d.set_size(ctx, size);
        }
        tracing::info!("settings taken from a file");
        self.dirty = true;
    }

    /// Off-screen pictures: what a made-up file would change (`/show settings-import:...`).
    pub(super) fn show_settings_import(&mut self, state: &str) {
        let there = Settings {
            max_connections: 16,
            progress_view: crate::progress::ProgressView::Minimized,
            language: Some("de".into()),
            theme: "adwaita".into(),
            density: crate::look::Density::Comfortable,
            excluded_sites: "downloads.example.com mirror.example.org".into(),
            temp_dir: if cfg!(windows) {
                r"Q:\Temporary".into()
            } else {
                "/mnt/elsewhere/tmp".into()
            },
            proxy_mode: 3,
            proxy_host: "proxy.example.com".into(),
            proxy_port: "8080".into(),
            extract_auto: !self.settings.extract_auto,
            speed_limit_kb: 2048,
            site_logins: vec![("files.example.com".into(), "guest".into(), "sample".into())],
            ..self.settings.clone()
        };
        let password = (state == "locked").then_some("a sample password");
        let Some(text) = settingsfile::export(&there, password) else {
            return;
        };
        let Ok(file) = settingsfile::read(&text) else {
            return;
        };
        let live = Box::new(self.settings.clone());
        let changes = settingsfile::changes(&live, &file);
        let mut review = Review::new(settingsfile::FILE_NAME.into(), file, changes, live);
        if state == "done" {
            review.took(&there);
        }
        self.desk.settings_in = Some(review);
    }
}
