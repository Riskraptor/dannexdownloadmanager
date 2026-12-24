//! The window's controls: the torrent's box, its status line, the selected file's whole path,
//! Select all / none and Quick select, what is ticked and whether it fits on the drive, where its
//! files go, and the buttons.

use super::quick::*;
use super::*;

/// The system's chooser of .torrent files, one or several (`winui::picked_for`, a list of paths).
pub(crate) fn pick_torrents(ctx: &egui::Context, key: &str) {
    // i18n: the kind of file the Open dialog lists
    let kind = crate::i18n::t("Torrent files").to_owned();
    let title = crate::i18n::t("Open torrent file").to_owned();
    winui::start_pick_for::<Vec<PathBuf>>(ctx, key, move || {
        rfd::FileDialog::new()
            .add_filter(kind, &["torrent"])
            .set_title(title)
            .pick_files()
    });
}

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
            r(o, fx, 9.0, RIGHT - 109.0 - fx, 21.0),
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
            r(o, RIGHT - 103.0, 9.0, 22.0, 21.0),
            "...",
            kind(!busy, false),
            false,
            None,
        )
        .clicked();
        if browse && !busy {
            pick_torrents(ui.ctx(), "torrent-file");
        }
        if let Some(files) = winui::picked_for(ui.ctx(), "torrent-file") {
            self.chosen_files(files, rt, ui.ctx());
        }
        let can_look = !busy && !self.source.trim().is_empty();
        // While it looks up, the button stops it (a magnet with no peers took up to 3 minutes).
        let look = winui::button(
            ui,
            r(o, RIGHT - 75.0, 9.0, 75.0, 21.0),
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
            crate::loading::spinner(ui, pos2(winui::mx(o.x + 18.0), line - 4.0), 6.0);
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
            let (rect, cut) = winui::text_fit(&p, o.x + 11.0, line, e, winui::ERROR(), o.x + RIGHT);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-error", e);
            }
        } else if let Some(m) = &self.meta {
            let shown = m.files.iter().filter(|f| !f.padding).count();
            let summary = crate::i18n::fmt(
                // i18n: the torrent's name, then {files} = "3 files" and {size} = its total size
                crate::i18n::t("{name}  ({files}, {size})"),
                &[
                    ("name", &self.name.title),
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
            let end = o.x + self.summary_end();
            let (rect, cut) = winui::text_fit(&p, x, line, &summary, winui::TEXT(), end);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-name", &summary);
            }
        }

        self.find_box(ui, o);
        self.file_list(ui, r(o, 11.0, LIST_Y, W - 22.0, LIST_H));
        self.selected_path(ui, &p, o);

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
            r(o, all_at.0, PICK_Y, all_at.1, 21.0),
            "Select all",
            kind(has, false),
            false,
            None,
        )
        .clicked()
        {
            self.tick_found(true);
        }
        if winui::button(
            ui,
            r(o, none_at.0, PICK_Y, none_at.1, 21.0),
            "Select none",
            kind(has, false),
            false,
            None,
        )
        .clicked()
        {
            self.tick_found(false);
        }
        let quick_rect = r(o, quick_at.0, PICK_Y, quick_at.1, 21.0);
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
        let fit = self.fits(ui, rt);
        if has {
            let selected = crate::i18n::fmt(
                // i18n: the files chosen: {files} = "3 files", {size} = their total size
                crate::i18n::t("Selected: {files}, {size}"),
                &[
                    (
                        "files",
                        &crate::i18n::tn(count as u64, "{n} file", "{n} files"),
                    ),
                    ("size", &crate::dialogs::dialog_size(bytes)),
                ],
            );
            let (line, color) = match &fit {
                space::Fit::Fits(free) => (
                    crate::i18n::fmt(
                        // i18n: Add torrent: what is ticked, then the free space on the drive it goes to; {selected} = "Selected: 3 files, 4.20 GB", {free} = a size
                        crate::i18n::t("{selected}  ·  {free} free"),
                        &[
                            ("selected", &selected),
                            ("free", &crate::dialogs::dialog_size(*free)),
                        ],
                    ),
                    winui::TEXT(),
                ),
                space::Fit::Refused(why) | space::Fit::Locked(why) => {
                    (crate::regional::list(&[&selected, why]), winui::ERROR())
                }
                space::Fit::Unknown => (selected, winui::TEXT()),
            };
            // From the right margin, never over Quick select.
            let near = o.x + quick_at.0 + quick_at.1 + 12.0;
            let (rect, cut) =
                winui::text_right_within(&p, o.x + RIGHT, o.y + PICK_Y + 15.0, &line, color, near);
            if cut {
                winui::full_on_hover(ui, rect, "torrent-selected", &line);
            }
        }

        // Where.
        text(
            &p,
            o.x + 11.0,
            o.y + SAVE_Y + 14.0,
            folder_label,
            winui::TEXT(),
        );
        if winui::edit(
            ui,
            r(o, fx, SAVE_Y, RIGHT - 28.0 - fx, 21.0),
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
            r(o, RIGHT - 22.0, SAVE_Y, 22.0, 21.0),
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
        self.name_row(ui, &p, o, fx);
        self.others_row(ui, o);

        // The bottom row, each button as wide as its label in this language (#192).
        let bottom = self.height() - 32.0;
        let [watch_at, now_at, later_at, cancel_at] = winui::buttons_to_right(
            &p,
            RIGHT,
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
            pos2(o.x + 14.0, o.y + bottom + 4.0),
            &mut self.in_order,
            // i18n: Add torrent, a checkbox: download the files from their start, to watch a video while it downloads
            "Download in order",
            has,
            Some(o.x + watch_at.0),
        );
        let ready = has
            && count > 0
            && !self.folder.trim().is_empty()
            && !busy
            && self.name.error.is_none();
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
            r(o, watch_at.0, bottom, watch_at.1, 21.0),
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
        // Not when it can't go there (Later still adds it: room may be made first, or the folder
        // given to this account).
        let why = match fit {
            // i18n: why Add torrent's Download Now is greyed: the files ticked don't fit on the drive (the line above says why)
            space::Fit::Refused(_) => Some(crate::i18n::mark(
                "The files ticked don't fit on this drive",
            )),
            // i18n: why Add torrent's Download Now is greyed: the system doesn't let DDM write in the folder chosen (the line above says why)
            space::Fit::Locked(_) => Some(crate::i18n::mark("DDM can't save in this folder")),
            space::Fit::Fits(_) | space::Fit::Unknown => None,
        };
        let fits = why.is_none();
        let now = winui::button(
            ui,
            r(o, now_at.0, bottom, now_at.1, 21.0),
            "Download Now",
            kind(ready && fits, true),
            false,
            None,
        );
        let now = winui::why_disabled(now, ready && !fits, why.unwrap_or_default()).clicked()
            || (ready && fits && winui::enter_pressed(ui));
        let later = winui::button(
            ui,
            r(o, later_at.0, bottom, later_at.1, 21.0),
            // i18n: button: add it now, start downloading later
            "Later",
            kind(ready, false),
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, cancel_at.0, bottom, cancel_at.1, 21.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            return Outcome::Closed;
        }
        if ready && ((now && fits) || later) {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }

    /// The selected row's whole path in the torrent, under the list (two lines at most, cut in
    /// the middle past that, whole on hover), with its size and what it is: a long name shows
    /// there whole without a pointer on it.
    fn selected_path(&self, ui: &Ui, p: &egui::Painter, o: Pos2) {
        if self.meta.is_none() || self.lookup.is_some() {
            return;
        }
        let rows = self.shown_rows();
        let Some(node) = self
            .rows
            .selected
            .and_then(|k| rows.get(k))
            .map(|n| &self.tree[*n])
        else {
            // i18n: Add torrent, under the file list while no row is selected
            let hint = crate::i18n::t("Click a file to see its whole name here.");
            text(p, o.x + 11.0, o.y + PATH_Y, hint, winui::MUTED());
            return;
        };
        let mut about = vec![crate::dialogs::dialog_size(node.size)];
        if let Some(l) = node.label.map(label_text).filter(|l| !l.is_empty()) {
            about.push(l);
        }
        let about = about.join("  ·  ");
        // The path's lines, then its size and type after the last.
        let room = RIGHT - 11.0;
        let aw = winui::text_width(p, &about) + 16.0;
        let lines = winui::wrap_lines(p, &node.path, room);
        let shown: Vec<String> = match lines.as_slice() {
            [] => vec![String::new()],
            [one] if winui::text_width(p, one) + aw <= room => vec![one.clone()],
            [one] => vec![one.clone(), String::new()],
            [one, two] if winui::text_width(p, two) + aw <= room => {
                vec![one.clone(), two.clone()]
            }
            // Longer: the rest of it cut in its middle on the second line.
            [one, rest @ ..] => {
                let rest = rest.concat();
                let cut = winui::ellipsize_middle(p, &winui::tahoma(), &rest, (room - aw).max(0.0));
                vec![one.clone(), cut]
            }
        };
        for (k, l) in shown.iter().enumerate() {
            let y = o.y + PATH_Y + 13.0 * k as f32;
            text(p, o.x + 11.0, y, &crate::i18n::isolate(l), winui::TEXT());
        }
        let y = o.y + PATH_Y + 13.0 * (shown.len() - 1) as f32;
        // After the path's last line (English x: `text` mirrors it in a right-to-left window).
        let x = match shown.last() {
            Some(l) if !l.is_empty() => o.x + 11.0 + winui::text_width(p, l) + 16.0,
            _ => o.x + 11.0,
        };
        text(p, x, y, &about, winui::MUTED());
        let all = Rect::from_min_max(
            pos2(o.x + 11.0, o.y + PATH_Y - 11.0),
            pos2(o.x + RIGHT, o.y + PATH_Y + 15.0),
        );
        winui::copyable(ui, winui::rect(all), "torrent-path", &node.path, true);
    }

    /// Whether what is ticked fits on the folder's drive, as last answered (asked again when the
    /// folder changes, off the window's thread).
    fn fits(&mut self, ui: &Ui, rt: &tokio::runtime::Handle) -> space::Fit {
        let Some(m) = &self.meta else {
            return space::Fit::Unknown;
        };
        let dir = crate::dialogs::resolve_path(&self.folder);
        if self.folder.trim().is_empty() {
            return space::Fit::Unknown;
        }
        let folder = m.folder_in(&dir);
        self.space.ask(rt, ui.ctx(), folder.clone(), None);
        let largest = m
            .files
            .iter()
            .zip(&self.chosen)
            .filter(|(f, c)| **c && !f.padding)
            .map(|(f, _)| f.size)
            .max()
            .unwrap_or(0);
        let (_, bytes) = self.selection();
        self.space.fit(&folder, bytes, largest)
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
