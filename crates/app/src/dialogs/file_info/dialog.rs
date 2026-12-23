//! The window drawn and answered: the address, Save As and its category, the description, the
//! size found, Start / Later / Cancel.

use super::*;

/// Its width as it opens the first time, and its least.
const WIDTH: f32 = 570.0;

impl FileInfo {
    /// The system's Save window for the file shown in Save As (answered as `key`), where one
    /// chooses its folder and its name together.
    fn pick_file(&self, ctx: &egui::Context, key: &str) {
        let now = self.dest();
        // i18n: title of the system's window where the place and name of the file to download are chosen
        let title = crate::i18n::t("Save the download as").to_owned();
        let all = crate::i18n::t("All files").to_owned();
        winui::start_pick(ctx, key, move || {
            let mut pick = rfd::FileDialog::new().set_title(title);
            if let Some(name) = now.file_name() {
                pick = pick.set_file_name(name.to_string_lossy());
            }
            if let Some(dir) = now.parent().filter(|d| d.is_dir()) {
                pick = pick.set_directory(dir);
            }
            // Its type first: a name typed without it gets it.
            if let Some(ext) = now.extension().and_then(|e| e.to_str()) {
                pick = pick.add_filter(ext.to_uppercase(), &[ext]);
            }
            pick.add_filter(all, &["*"]).save_file()
        });
    }

    pub(in crate::dialogs) fn dialog(
        &mut self,
        ctx: &egui::Context,
        icons: &mut crate::chrome::ShellIcons,
    ) -> Outcome<Start> {
        self.follow_metalink(ctx);
        // A Metalink of several files: Add Metalink lists them (the app opens it with them).
        if self.handoff.is_some() {
            return Outcome::Closed;
        }
        self.follow_probe();
        // A web page's links: Link grabber lists them in place of this window.
        if self.follow_page() {
            return Outcome::Closed;
        }
        // The name numbered in its folder, once the disk has answered (#743).
        self.place.follow(&mut self.save_as);
        self.follow_route(ctx);
        // The "Download through" line (#44) takes a row of its own while an account takes the
        // address: the window grows by it.
        let account = if self.through.is_some() { 26.0 } else { 0.0 };
        // So do the internet connections, once there are several to choose from.
        let several = networks::shown();
        let dy = account + if several { networks::NETWORKS_ROW } else { 0.0 };
        // This window's id: several are open at once, and what is kept for one (the folder
        // chooser's answer) is never another's.
        let wid = self.window_id();
        let file_pick = format!("{wid}-file");
        // As wide as the person makes it: names and addresses run long.
        wide_window(
            ctx,
            &wid,
            "Download File Info",
            [WIDTH, 248.0 + dy],
            winui::BG(),
            |ui, o, size| {
                let p = ui.painter().clone();
                // The boxes end as much further right, and what stands right of them goes along.
                let ex = size.x - WIDTH;
                // The labels' column: right-aligned at 88, or after the widest label in a longer
                // language; the boxes start 8 px after it and keep their right edges.
                let labels = ["URL", "Category", "Save As", "Description", "Server"];
                let lx = labels
                    .iter()
                    .chain(several.then_some(&"Networks"))
                    .map(|l| 12.0 + winui::text_width(&p, crate::i18n::t(l)).ceil())
                    .fold(88.0_f32, f32::max);
                let fx = lx + 8.0;
                winui::text_right(
                    &p,
                    o.x + lx,
                    o.y + 18.0,
                    crate::i18n::t("URL"),
                    winui::TEXT(),
                );
                let url_rc = r(o, fx, 5.0, 462.0 + ex - fx, 23.0);
                let url_box = winui::edit(ui, url_rc, &mut self.url_text, true, false);
                // An edited address is the one downloaded (it was ignored before).
                if url_box.changed() {
                    self.url_edited(ui.ctx());
                }
                if self.url_bad {
                    winui::error_frame(&p, url_rc);
                }

                // i18n: noun: label before the list of categories
                winui::text_right(
                    &p,
                    o.x + lx,
                    o.y + 49.0,
                    crate::i18n::t("Category"),
                    winui::TEXT(),
                );
                let cat_rect = r(o, fx, 36.0, 174.0, 21.0);
                let shown = self.category.shown();
                let cat = winui::combo(ui, cat_rect, &shown, "category");
                if cat.clicked() || winui::combo_keys(ui, &cat) {
                    self.category_open = !self.category_open;
                }
                let category_was_open = self.category_open;
                // "+": a new category (the app's category window).
                let add = winui::small_button(ui, r(o, fx + 180.0, 35.0, 22.0, 21.0), "+");
                let name = crate::i18n::t("Add category");
                winui::expose(&add, egui::Role::Button, name, true, None);
                if add.on_hover_text(name).clicked() {
                    self.new_category = true;
                }

                winui::text_right(
                    &p,
                    o.x + lx,
                    o.y + 76.0,
                    crate::i18n::t("Save As"),
                    winui::TEXT(),
                );
                let save_rc = r(o, fx, 63.0, 431.0 + ex - fx, 21.0);
                let save = winui::combo_edit(ui, save_rc, &mut self.save_as);
                // Opened, the keys are in Save As (its name is what one changes here).
                if !self.focused {
                    save.request_focus();
                    self.focused = true;
                }
                if save.changed() {
                    self.edited = true;
                    self.typed = true;
                }
                let fault = place::fault(&self.dest());
                if fault.is_some() {
                    winui::error_frame(&p, save_rc);
                }
                // The arrow: the folders saved to before.
                if winui::combo_arrow(ui, save_rc, "save-as", self.folders_open).clicked()
                    || winui::combo_keys(ui, &save)
                {
                    self.folders_open = !self.folders_open;
                }
                // Up / Down step through the folders saved to before (the file name stays).
                let dir = Path::new(&self.save_as).parent().map(|d| d.to_path_buf());
                let at = self
                    .folders
                    .iter()
                    .position(|f| dir.as_deref() == Some(resolve_path(f).as_path()));
                if !self.folders_open
                    && let Some(i) = winui::history_keys(ui, &save, self.folders.len(), at)
                {
                    let folder = resolve_path(&self.folders[i]);
                    self.set_folder(&folder);
                    self.edited = true;
                }
                winui::keep_edit_keys(ui, &save, self.folders_open);
                let folders_were_open = self.folders_open;
                if self.folders_open {
                    let shown: Vec<String> = self
                        .folders
                        .iter()
                        .map(|f| display_path(Path::new(f)))
                        .collect();
                    if let Some(i) = winui::drop_list(
                        ui,
                        "save-as-history",
                        save_rc,
                        &shown,
                        None,
                        crate::i18n::t("No folders yet"),
                        &mut self.folders_open,
                    ) {
                        let folder = PathBuf::from(&self.folders[i]);
                        self.set_folder(&folder);
                    }
                }
                // "...": the system's Save window, for the folder and the name.
                let pick = winui::small_button(ui, r(o, 439.0 + ex, 64.0, 22.0, 21.0), "...");
                // i18n: Download File Info: what the "..." button beside Save As does
                let name = crate::i18n::t("Choose the folder and the name");
                winui::expose(&pick, egui::Role::Button, name, true, None);
                if pick.on_hover_text(name).clicked() {
                    self.pick_file(ui.ctx(), &file_pick);
                }
                if let Some(file) = winui::picked(ui.ctx(), &file_pick) {
                    self.set_file(file);
                }

                let caption = crate::i18n::fmt(
                    // i18n: Download File Info: checkbox; the folder in Save As becomes this category's folder from now on; {category} = the category's name (Video, Music...)
                    crate::i18n::t("Always save {category} files to this folder"),
                    &[("category", &self.category.saved_as().shown())],
                );
                let gap_end = o.x + fx + 26.0 + winui::text_width(&p, &caption) + 5.0;
                winui::group_box(
                    &p,
                    r(o, fx, 97.0, 462.0 + ex - fx, 45.0),
                    Some((o.x + fx + 8.0, gap_end)),
                );
                winui::checkbox(
                    ui,
                    o + vec2(fx + 8.0, 90.0),
                    &mut self.remember,
                    &caption,
                    true,
                );
                let mut folder = format!(
                    "{}\\",
                    display_path(&crate::model::category_folder(
                        self.category,
                        &self.downloads,
                        &self.dirs
                    ))
                    .trim_end_matches('\\')
                );
                let folder_rc = r(o, fx + 8.0, 112.0, 444.0 + ex - fx, 23.0);
                winui::edit(ui, folder_rc, &mut folder, false, false);
                // Greyed as IDM shows it, and still copyable.
                winui::copyable(ui, folder_rc, "remembered-folder", &folder, false);

                // i18n: noun: label before a free-text box describing the file
                winui::text_right(
                    &p,
                    o.x + lx,
                    o.y + 161.0,
                    crate::i18n::t("Description"),
                    winui::TEXT(),
                );
                winui::edit(
                    ui,
                    r(o, fx, 148.0, 462.0 + ex - fx, 23.0),
                    &mut self.description,
                    true,
                    false,
                );

                // Through a debrid account (#44): ticked, the service unlocks the link; unticked,
                // the address is downloaded directly. Either way it is looked up again.
                if let Some(through) = &self.through {
                    let mut on = !self.direct;
                    let caption = crate::i18n::fmt(
                        // i18n: Download File Info: a check box, ticked when the download goes through the user's debrid account; {service} the service and the account, "Real-Debrid (labuser)". Unticked: downloaded directly
                        crate::i18n::t("Download through {service}"),
                        &[("service", through)],
                    );
                    winui::checkbox_until(
                        ui,
                        o + vec2(fx, 186.0),
                        &mut on,
                        &caption,
                        true,
                        Some(o.x + 462.0 + ex),
                    );
                    if on == self.direct {
                        self.direct = !on;
                        self.look_again(ui.ctx());
                    }
                }

                if several {
                    self.networks_row(ui, o, lx, fx, 186.0 + account);
                }

                // Where the server is (#140), as the look saw it: "..." while it looks; blank when
                // nothing was asked (the browser had the answer) or the look failed.
                // i18n: label before where a download's server is (its country and round trip)
                winui::text_right(
                    &p,
                    o.x + lx,
                    o.y + 193.0 + dy,
                    crate::i18n::t("Server"),
                    winui::TEXT(),
                );
                match &self.info {
                    None => crate::whereis::line(
                        ui,
                        o.x + fx,
                        o.y + 193.0 + dy,
                        o.x + 462.0 + ex,
                        None,
                        &wid,
                    ),
                    Some(Ok(pi)) => {
                        if let Some(server) = &pi.server {
                            let seen = crate::whereis::Seen::from(server);
                            crate::whereis::line(
                                ui,
                                o.x + fx,
                                o.y + 193.0 + dy,
                                o.x + 462.0 + ex,
                                Some(&seen),
                                &wid,
                            );
                        }
                    }
                    Some(Err(_)) => {}
                }

                // Held back while the address or the file's name can't be downloaded to (an
                // empty Save As, or a folder, made it the profile folder).
                let name_bad = {
                    let typed = self.save_as.trim();
                    let dest = self.dest();
                    // A local disk answers within the wait; a share that doesn't reads as no
                    // folder meanwhile (the download says so if it can't write there).
                    let folder = || {
                        self.dest_dir
                            .get(
                                &dest,
                                std::time::Duration::from_secs(1),
                                std::time::Duration::from_millis(50),
                                Some(ui.ctx()),
                                |d| d.is_dir(),
                            )
                            .unwrap_or(false)
                    };
                    typed.is_empty()
                        || typed.ends_with(['\\', '/'])
                        || dest.file_name().is_none()
                        || folder()
                };
                let blocked = if let Some(error) = self.metalink_error.clone() {
                    Some(error)
                } else if self.url_bad {
                    Some("Invalid address".to_owned())
                } else if name_bad {
                    // i18n: why Start Download is greyed in Download File Info
                    Some(crate::i18n::mark("Type the file's name in Save As").to_owned())
                } else {
                    fault.map(str::to_owned)
                };
                self.blocked = blocked.is_some();
                let (later_kind, start_kind) = if blocked.is_some() {
                    (ButtonKind::Disabled, ButtonKind::Disabled)
                } else {
                    (ButtonKind::Normal, ButtonKind::Default)
                };
                // The row as wide as its labels in this language need (#192), ending where it
                // ends in English.
                let [later_at, start_at, cancel_at] = winui::button_row(
                    &p,
                    &[
                        ("Download Later", 97.0 + ex, 109.0),
                        ("Start Download", 225.0 + ex, 109.0),
                        ("Cancel", 352.0 + ex, 109.0),
                    ],
                    19.0,
                    11.0,
                    200.0,
                )[..] else {
                    unreachable!("three buttons")
                };
                // 12 px under the Server line, 12 px over the window's edge.
                let later = winui::button(
                    ui,
                    r(o, later_at.0, 215.0 + dy, later_at.1, 21.0),
                    "Download Later",
                    later_kind,
                    false,
                    Some(9),
                );
                let later =
                    winui::why_disabled(later, blocked.is_some(), blocked.as_deref().unwrap_or(""));
                let start = winui::button(
                    ui,
                    r(o, start_at.0, 215.0 + dy, start_at.1, 21.0),
                    "Start Download",
                    start_kind,
                    true,
                    Some(0),
                );
                let start =
                    winui::why_disabled(start, blocked.is_some(), blocked.as_deref().unwrap_or(""));
                let cancel = winui::button(
                    ui,
                    r(o, cancel_at.0, 215.0 + dy, cancel_at.1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    Some(0),
                );

                // Right column, centred on x ≈ 516 at first: the file's icon and its size.
                // The shell's own 32 px icon for this file type, as IDM shows.
                let ext = Path::new(&self.save_as)
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                icons.paint(
                    ui,
                    crate::chrome::IconKey::ExtLarge(ext),
                    o + vec2(500.0 + ex, 45.0),
                );
                let (size, reason) = match &self.info {
                    // While the address is asked (#3): what is going on, the size in its place
                    // as soon as it answers (the window is up meanwhile, nothing waits for it).
                    None => (
                        // i18n: Download File Info, where the file's size will show: DDM is asking the server for the file's name and size (short: the column is about 90 pixels wide)
                        crate::i18n::t("Checking...").to_owned(),
                        Some(
                            // i18n: Download File Info: tooltip over "Checking..." where the size will show
                            crate::i18n::t("Asking the server for the file's name and size")
                                .to_owned(),
                        ),
                    ),
                    Some(Ok(_)) if self.is_page() => self.page_line(),
                    Some(Ok(pi)) => (
                        // i18n: a download's size is not known (the server didn't say)
                        pi.size
                            .map_or(crate::i18n::t("unknown").to_owned(), dialog_size),
                        None,
                    ),
                    // i18n: in Download File Info, where the size goes: the address didn't answer
                    Some(Err(e)) => (crate::i18n::t("Error").to_owned(), Some(e.clone())),
                };
                // Muted while asked; a long translation cut to the column (whole on hover).
                let asking = self.info.is_none();
                let ink = if asking {
                    winui::MUTED()
                } else {
                    winui::TEXT()
                };
                let size = winui::ellipsize(&p, &winui::tahoma(), &size, SIZE_COLUMN);
                let w = winui::text_width(&p, &size);
                let at = winui::text(&p, o.x + 515.0 + ex - w / 2.0, o.y + 103.0, &size, ink);
                // Why the address didn't answer (not found, sign-in needed…): on hover, copyable.
                if let Some(reason) = reason {
                    winui::copyable(ui, at, (&wid, "error"), &reason, true);
                }
                self.room(ui, o + vec2(ex, 0.0), &wid);
                // Preview, under the size, for a ZIP archive: its files listed before it downloads
                // (read from its end by range). Other files have none: a part file is written by
                // many connections at once and isn't one a player can open.
                if preview::listable(&self.save_as) {
                    let ready = matches!(self.info, Some(Ok(_)));
                    let kind = if ready {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    };
                    // i18n: Download File Info: button under the size: lists a ZIP archive's files before it downloads
                    let label = "Preview";
                    let resp = winui::button(
                        ui,
                        r(o, 471.0 + ex, 116.0, 88.0, 21.0),
                        label,
                        kind,
                        false,
                        Some(0),
                    );
                    let why = match &self.info {
                        // i18n: Download File Info: why Preview is greyed while the address is asked
                        None => crate::i18n::mark("Waiting for the server's answer"),
                        // i18n: Download File Info: why Preview is greyed when the address didn't answer
                        _ => crate::i18n::mark("The address didn't answer"),
                    };
                    let resp = winui::why_disabled(resp, !ready, why);
                    let resp = if ready {
                        // i18n: Download File Info: tooltip of Preview
                        resp.on_hover_text(crate::i18n::t(
                            "See the files in this archive before downloading it",
                        ))
                    } else {
                        resp
                    };
                    if ready && resp.clicked() {
                        self.open_preview(ui.ctx());
                    }
                } else if self.is_page() {
                    self.page_button(ui, r(o, 471.0 + ex, 116.0, 88.0, 21.0));
                }

                // The categories in a list window of their own (the shared drop list: keys,
                // Escape, never cut off by this short window).
                if self.category_open {
                    let all = Category::all();
                    let labels: Vec<String> = all.iter().map(|c| c.shown()).collect();
                    if let Some(i) = winui::drop_list(
                        ui,
                        "file-info-category",
                        cat_rect,
                        &labels,
                        all.iter().position(|c| *c == self.category),
                        "",
                        &mut self.category_open,
                    ) && let Some(c) = all.get(i)
                    {
                        self.set_category(*c);
                    }
                }

                // Escape closes an open drop list first, then the dialog.
                let key =
                    |k| !folders_were_open && !category_was_open && ui.input(|i| i.key_pressed(k));
                if cancel.clicked() || key(egui::Key::Escape) {
                    Outcome::Closed
                } else if blocked.is_some() {
                    Outcome::Open
                } else if start.clicked() || key(egui::Key::Enter) {
                    Outcome::Done(Start::Now)
                } else if later.clicked() {
                    Outcome::Done(Start::Later)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
