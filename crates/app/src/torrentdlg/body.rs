//! The window's controls: the torrent's box, its status line, Select all / none and Quick
//! select, where its files go, and the buttons.

use super::quick::*;
use super::*;

impl TorrentDialog {
    pub(super) fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        rt: &tokio::runtime::Handle,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let busy = self.lookup.is_some();
        let kind = |on: bool, default: bool| match (on, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };

        // The source: a magnet link, or a .torrent file chosen with "...".
        // i18n: noun: label before the torrent file or magnet link
        let source_label = crate::i18n::t("Torrent");
        let folder_label = crate::i18n::t("Save to");
        // The fields start after the longer label (German "Speichern unter").
        let fx = winui::label_column(&p, 11.0, &[source_label, folder_label], 70.0);
        text(&p, o.x + 11.0, o.y + 23.0, source_label, winui::TEXT());
        let edit = winui::edit(
            ui,
            r(o, fx, 9.0, 480.0 - fx, 21.0),
            &mut self.source,
            !busy,
            false,
        );
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }
        let browse = winui::button(
            ui,
            r(o, 486.0, 9.0, 22.0, 21.0),
            "...",
            kind(!busy, false),
            false,
            None,
        )
        .clicked();
        if browse && !busy {
            // i18n: the kind of file the Open dialog lists
            let kind = crate::i18n::t("Torrent files").to_owned();
            let title = crate::i18n::t("Open torrent file").to_owned();
            winui::start_pick(ui.ctx(), "torrent-file", move || {
                rfd::FileDialog::new()
                    .add_filter(kind, &["torrent"])
                    .set_title(title)
                    .pick_file()
            });
        }
        if let Some(f) = winui::picked(ui.ctx(), "torrent-file") {
            self.source = f.display().to_string();
            self.look_up(rt, ui.ctx());
        }
        let can_look = !busy && !self.source.trim().is_empty();
        // While it looks up, the button stops it (a magnet with no peers took up to 3 minutes).
        let look = winui::button(
            ui,
            r(o, 514.0, 9.0, 75.0, 21.0),
            // i18n: button: stop looking the torrent up
            if busy {
                crate::i18n::mark("Stop")
            } else {
                crate::i18n::mark("Look up")
            },
            kind(can_look || busy, self.meta.is_none()),
            false,
            None,
        )
        .clicked()
            || (edit.has_focus()
                && can_look
                && winui::enter_pressed(ui)
                && winui::take_key(ui, egui::Key::Enter));
        if look && busy {
            if let Some(t) = self.lookup_task.take() {
                t.abort();
            }
            self.lookup = None;
            self.started = None;
        } else if look && can_look {
            self.look_up(rt, ui.ctx());
        }

        // Status: looking up (with a spinner and the seconds) / name and size / what went wrong.
        let line = o.y + 50.0;
        if busy {
            spinner(ui, pos2(o.x + 18.0, line - 4.0), 6.0);
            let secs = self.started.map_or(0, |s| s.elapsed().as_secs());
            let msg = if self.from_magnet {
                crate::i18n::fmt(
                    // i18n: still going on; {n} = the seconds it has taken so far ("s" = seconds)
                    crate::i18n::t("Getting the file list from peers...  {n} s"),
                    &[("n", &crate::i18n::integer(secs))],
                )
            } else {
                crate::i18n::t("Reading the torrent...").to_owned()
            };
            text(&p, o.x + 31.0, line, &msg, winui::TEXT());
        } else if let Some(e) = &self.error {
            let (rect, cut) = winui::text_fit(&p, o.x + 11.0, line, e, winui::ERROR(), o.x + 589.0);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-error", e);
            }
        } else if let Some(m) = &self.meta {
            let shown = m.files.iter().filter(|f| !f.padding).count();
            let summary = crate::i18n::fmt(
                // i18n: the torrent's name, then {files} = "3 files" and {size} = its total size
                crate::i18n::t("{name}  ({files}, {size})"),
                &[
                    ("name", &m.name),
                    (
                        "files",
                        &crate::i18n::tn(shown as u64, "{n} file", "{n} files"),
                    ),
                    ("size", &crate::dialogs::dialog_size(m.total())),
                ],
            );
            let kind = if shown > 1 {
                crate::fileicons::Kind::Folder
            } else {
                crate::fileicons::Kind::File(&m.name)
            };
            crate::fileicons::paint_at(ui, &p, kind, egui::pos2(o.x + 11.0, line - 12.0), 16.0);
            let x = o.x + 11.0 + crate::fileicons::INDENT;
            let (rect, cut) = winui::text_fit(&p, x, line, &summary, winui::TEXT(), o.x + 589.0);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-name", &summary);
            }
        }

        self.file_list(ui, r(o, 11.0, 58.0, 578.0, 262.0));

        // Select all / none and Quick select, each as wide as its label in this language (#192),
        // and what is chosen.
        let has = self.meta.is_some();
        let quick_label = quick_label();
        let [all_at, none_at, quick_at] = winui::buttons_from_left(
            &p,
            11.0,
            6.0,
            &[
                ("Select all", 90.0),
                ("Select none", 90.0),
                (&quick_label, 110.0),
            ],
            170.0,
        )[..] else {
            unreachable!("three buttons")
        };
        if winui::button(
            ui,
            r(o, all_at.0, 328.0, all_at.1, 21.0),
            "Select all",
            kind(has, false),
            false,
            None,
        )
        .clicked()
            && let Some(m) = &self.meta
        {
            self.chosen = m.files.iter().map(|f| !f.padding).collect();
        }
        if winui::button(
            ui,
            r(o, none_at.0, 328.0, none_at.1, 21.0),
            "Select none",
            kind(has, false),
            false,
            None,
        )
        .clicked()
        {
            self.chosen.iter_mut().for_each(|c| *c = false);
        }
        let quick_rect = r(o, quick_at.0, 328.0, quick_at.1, 21.0);
        let pressed = winui::button(ui, quick_rect, &quick_label, kind(has, false), false, None);
        let quick = winui::opener_click(ui, pressed);
        menu_arrow(&p, quick_rect, has);
        if quick.clicked() && has {
            self.quick = !self.quick;
        }
        if self.quick
            && let Some(m) = &self.meta
        {
            let at = if winui::rtl() {
                quick_rect.right_bottom()
            } else {
                quick_rect.left_bottom()
            };
            let entries = quick_entries(&self.contents, false);
            match crate::chrome::popup(
                ui.ctx(),
                crate::chrome::MenuKind::Context,
                "torrent-quick-select",
                at,
                &entries,
                &|_| None,
            ) {
                crate::chrome::PopupResult::Chosen(pick) => {
                    self.chosen = media::pick(&m.files, &self.chosen, pick);
                    self.quick = false;
                }
                crate::chrome::PopupResult::Dismissed => self.quick = false,
                _ => {}
            }
        }
        let (count, bytes) = self.selection();
        if has {
            winui::text_right(
                &p,
                o.x + 589.0,
                o.y + 343.0,
                &crate::i18n::fmt(
                    // i18n: the files chosen: {files} = "3 files", {size} = their total size
                    crate::i18n::t("Selected: {files}, {size}"),
                    &[
                        (
                            "files",
                            &crate::i18n::tn(count as u64, "{n} file", "{n} files"),
                        ),
                        ("size", &crate::dialogs::dialog_size(bytes)),
                    ],
                ),
                winui::TEXT(),
            );
        }

        // Where.
        text(&p, o.x + 11.0, o.y + 375.0, folder_label, winui::TEXT());
        if winui::edit(
            ui,
            r(o, fx, 361.0, 561.0 - fx, 21.0),
            &mut self.folder,
            true,
            false,
        )
        .changed()
        {
            self.folder_edited = true;
        }
        if winui::button(
            ui,
            r(o, 567.0, 361.0, 22.0, 21.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "torrent-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "torrent-folder") {
            self.folder = d.display().to_string();
            self.folder_edited = true;
        }
        if let Some(m) = &self.meta {
            let goes = m.folder_in(&crate::dialogs::resolve_path(&self.folder));
            let s = crate::i18n::fmt(
                // i18n: {folder} = the folder the torrent's files are saved in
                crate::i18n::t("Files go to: {folder}"),
                &[("folder", &crate::i18n::ltr(&goes.display().to_string()))],
            );
            let (rect, cut) =
                winui::text_fit(&p, o.x + fx, o.y + 402.0, &s, winui::MUTED(), o.x + 589.0);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-goes", &s);
            }
        }

        // The bottom row, each button as wide as its label in this language (#192).
        let [watch_at, now_at, later_at, cancel_at] = winui::buttons_to_right(
            &p,
            589.0,
            6.0,
            &[
                ("Watch now", 91.0),
                ("Download Now", 105.0),
                ("Later", 91.0),
                ("Cancel", 91.0),
            ],
            160.0,
        )[..] else {
            unreachable!("four buttons")
        };
        // #39: its files' start first, to watch a video while it downloads (also later, from
        // its right-click menu). Its caption stops before the buttons.
        winui::checkbox_until(
            ui,
            pos2(o.x + 14.0, o.y + 432.0),
            &mut self.in_order,
            // i18n: Add torrent, a checkbox: download the files from their start, to watch a video while it downloads
            "Download in order",
            has,
            Some(o.x + watch_at.0),
        );
        let ready = has && count > 0 && !self.folder.trim().is_empty() && !busy;
        // Watch now (the Dannex Player): plays at once without saving it (crate::app::player::
        // watch), for a torrent with a video or sound file.
        let watchable = ready
            && self.meta.as_ref().is_some_and(|m| {
                m.files
                    .iter()
                    .any(|f| !f.padding && crate::app::player::playable(&f.path))
            });
        let pressed = winui::button(
            ui,
            r(o, watch_at.0, 428.0, watch_at.1, 21.0),
            // i18n: Add torrent's button: play the torrent at once in the Dannex Player without saving it (it goes when the player closes, unless kept)
            "Watch now",
            kind(watchable, false),
            false,
            None,
        )
        .clicked();
        // Chosen before the window opened (torrent search's Watch now): pressed once it can be;
        // forgotten when the files came and none plays (the person chooses then).
        let asked_before = self.watch_ready && watchable;
        if asked_before || (self.watch_ready && has && !busy && !watchable) {
            self.watch_ready = false;
        }
        if (pressed || asked_before) && watchable {
            crate::app::player::ask_watch_now(ui.ctx());
            self.start_now = Some(true);
            return Outcome::Done(());
        }
        let now = winui::button(
            ui,
            r(o, now_at.0, 428.0, now_at.1, 21.0),
            "Download Now",
            kind(ready, true),
            false,
            None,
        )
        .clicked()
            || (ready && winui::enter_pressed(ui));
        let later = winui::button(
            ui,
            r(o, later_at.0, 428.0, later_at.1, 21.0),
            // i18n: button: add it now, start downloading later
            "Later",
            kind(ready, false),
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, 428.0, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ready && (now || later) {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }

    pub(super) fn selection(&self) -> (usize, u64) {
        let Some(m) = &self.meta else { return (0, 0) };
        m.files
            .iter()
            .zip(&self.chosen)
            .filter(|(f, c)| **c && !f.padding)
            .fold((0, 0), |(n, b), (f, _)| (n + 1, b + f.size))
    }
}
