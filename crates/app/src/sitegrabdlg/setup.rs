//! The first two pages: the template, the start address, a login and cookies; then where the
//! files go (the folder, the site's folders kept, the category, offline, where they are listed).

use super::*;

impl SiteGrabDlg {
    // ---- page 1: template, start address, login and cookies --------------------------------

    pub(super) fn start_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let labels = [
            // i18n: Site grabber: label of the template drop-down (All images, Documents…)
            crate::i18n::t("Template:"),
            // i18n: Site grabber: label of the address of the page it starts from
            crate::i18n::t("Start address:"),
            // i18n: Site grabber: label of the project's name (shown under Grabber projects)
            crate::i18n::t("Project name:"),
        ];
        let fx = winui::label_column(&p, 14.0, &labels, 120.0);
        let label = |y: f32, s: &str| {
            winui::text_right(&p, o.x + fx - 7.0, o.y + y, s, LIGHT_TEXT());
        };
        label(80.0, labels[0]);
        let names: Vec<&str> = Template::ALL.iter().map(|t| template_name(*t)).collect();
        let now = Template::ALL
            .iter()
            .position(|t| *t == self.project.template)
            .unwrap_or(0);
        if let Some(i) = winui::combo_light(
            ui,
            r(o, fx, 64.0, 260.0, 23.0),
            &names,
            now,
            true,
            "sitegrab-template",
        ) {
            self.set_template(Template::ALL[i]);
        }
        winui::paragraph(
            &p,
            o.x + fx,
            o.y + 106.0,
            template_about(self.project.template),
            winui::MUTED(),
            o.x + RIGHT,
            15.0,
        );

        label(150.0, labels[1]);
        let before = self.project.spec.start.clone();
        let edit = winui::edit_light(
            ui,
            r(o, fx, 136.0, RIGHT - fx, 23.0),
            &mut self.project.spec.start,
            true,
            false,
        );
        if !self.focused {
            edit.request_focus();
            self.focused = true;
        }
        if self.project.spec.start != before {
            if self.error == Some(bad_address()) {
                self.error = None;
            }
            if !self.named {
                self.project.name = mdm_sitegrab::start_url(&self.project.spec.start)
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
            }
        }
        winui::fit(
            ui,
            &p,
            o.x + fx,
            o.y + 176.0,
            // i18n: Site grabber: under the start address
            crate::i18n::t("For example https://example.com/gallery/"),
            winui::MUTED(),
            o.x + RIGHT,
            "sitegrab-start-hint",
        );

        label(212.0, labels[2]);
        let before = self.project.name.clone();
        winui::edit_light(
            ui,
            r(o, fx, 198.0, RIGHT - fx, 23.0),
            &mut self.project.name,
            true,
            false,
        );
        if self.project.name != before {
            self.named = !self.project.name.trim().is_empty();
        }

        group(
            ui,
            o,
            14.0,
            236.0,
            W - 28.0,
            128.0,
            // i18n: Site grabber: the box of the site's user name, password and cookies
            "Login and cookies, if the site asks for them",
        );
        let inner = [
            // i18n: Site grabber: label of the site's user name
            crate::i18n::t("User name:"),
            // i18n: Site grabber: label of the site's password
            crate::i18n::t("Password:"),
            // i18n: Site grabber: label of the cookies sent to the site (as a browser sends them: name=value; name2=value2)
            crate::i18n::t("Cookies:"),
        ];
        let lx = winui::label_column(&p, 26.0, &inner, 120.0).max(fx);
        winui::text_right(&p, o.x + lx - 7.0, o.y + 274.0, inner[0], LIGHT_TEXT());
        winui::edit_light(
            ui,
            r(o, lx, 260.0, 220.0, 23.0),
            &mut self.project.user,
            true,
            false,
        );
        winui::text_right(&p, o.x + lx - 7.0, o.y + 303.0, inner[1], LIGHT_TEXT());
        winui::password_light(
            ui,
            r(o, lx, 289.0, 220.0, 23.0),
            &mut self.project.password,
            true,
        );
        winui::text_right(&p, o.x + lx - 7.0, o.y + 332.0, inner[2], LIGHT_TEXT());
        winui::edit_light(
            ui,
            r(o, lx, 318.0, RIGHT - 12.0 - lx, 23.0),
            &mut self.project.cookies,
            true,
            false,
        );
        winui::fit(
            ui,
            &p,
            o.x + lx,
            o.y + 356.0,
            // i18n: Site grabber: under the Cookies box: how cookies are written
            crate::i18n::t("As the browser sends them: name=value; name2=value2"),
            winui::MUTED(),
            o.x + RIGHT - 12.0,
            "sitegrab-cookies-hint",
        );
        winui::paragraph(
            &p,
            o.x + 26.0,
            o.y + 384.0,
            // i18n: Site grabber: where its login and cookies go
            crate::i18n::t(
                "The login and cookies go to the start address's site only. Sites Logins in Options are used too.",
            ),
            winui::MUTED(),
            o.x + RIGHT,
            15.0,
        );
    }

    pub(super) fn set_template(&mut self, t: Template) {
        let mut spec = self.project().spec;
        t.apply(&mut spec);
        self.depth = spec.depth.to_string();
        self.max_pages = spec.max_pages.to_string();
        self.max_files = spec.max_files.to_string();
        self.project.spec.groups = spec.groups;
        self.project.spec.custom = spec.custom;
        self.project.spec.sizes = spec.sizes;
        self.project.template = t;
        // A site to read offline: its pages made to work from the disk, under one folder.
        if t != Template::Custom {
            self.project.offline = t == Template::Offline;
        }
        if self.project.offline {
            self.project.keep_folders = true;
            if self.project.folder.trim().is_empty() {
                self.project.folder = self.default_folder.clone();
            }
        }
        if self.error == Some(no_types()) {
            self.error = None;
        }
    }

    // ---- page 2: folder, folders kept, category, offline, listed ---------------------------

    pub(super) fn save_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let labels = [
            // i18n: Site grabber: label of the folder the files go to
            crate::i18n::t("Save to:"),
            // i18n: Site grabber: label of the category its downloads are listed under
            crate::i18n::t("Category:"),
        ];
        let fx = winui::label_column(&p, 14.0, &labels, 90.0);
        winui::text_right(&p, o.x + fx - 7.0, o.y + 80.0, labels[0], LIGHT_TEXT());
        let (browse_x, browse_w) =
            winui::buttons_to_right(&p, RIGHT, 8.0, &[("Browse...", 73.0)], 160.0)[0];
        winui::edit_light(
            ui,
            r(o, fx, 66.0, browse_x - 8.0 - fx, 23.0),
            &mut self.project.folder,
            true,
            false,
        );
        if winui::button_light(
            ui,
            r(o, browse_x, 67.0, browse_w, 21.0),
            "Browse...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            // i18n: title of the folder picker of Site grabber
            let title = crate::i18n::t("Site grabber folder").to_owned();
            let typed = Path::new(self.project.folder.trim()).to_path_buf();
            winui::start_pick(ui.ctx(), "sitegrab-folder", move || {
                let mut pick = rfd::FileDialog::new().set_title(title);
                if typed.is_dir() {
                    pick = pick.set_directory(&typed);
                }
                pick.pick_folder()
            });
        }
        if let Some(dir) = winui::picked(ui.ctx(), "sitegrab-folder") {
            self.project.folder = dir.display().to_string();
        }
        winui::paragraph(
            &p,
            o.x + fx,
            o.y + 108.0,
            if self.project.offline {
                // i18n: Site grabber: under Save to, when the pages are made to work offline
                crate::i18n::t("Left empty, the site goes to the General category's folder.")
            } else {
                // i18n: Site grabber: under Save to
                crate::i18n::t(
                    "Left empty, each file goes to its category's folder (Options → Save to).",
                )
            },
            winui::MUTED(),
            o.x + RIGHT,
            15.0,
        );
        let offline = self.project.offline;
        if winui::radio_light(
            ui,
            o + vec2(fx, 132.0),
            self.project.keep_folders || offline,
            // i18n: Site grabber: a choice of where files go: under folders named after the site and the address's folders
            "Keep the site's folders (its name, then each folder of the address)",
            !offline,
        )
        .clicked()
        {
            self.project.keep_folders = true;
        }
        if winui::radio_light(
            ui,
            o + vec2(fx, 152.0),
            !self.project.keep_folders && !offline,
            // i18n: Site grabber: a choice of where files go: all in the folder chosen
            "Put every file in this one folder",
            !offline,
        )
        .clicked()
        {
            self.project.keep_folders = false;
        }

        winui::text_right(&p, o.x + fx - 7.0, o.y + 196.0, labels[1], LIGHT_TEXT());
        let cats = Category::all();
        let shown: Vec<String> = cats.iter().map(|c| c.shown()).collect();
        let mut items: Vec<&str> = vec![
            // i18n: Site grabber: the category choice that lists each file under its type's category
            crate::i18n::t("Each by its file type"),
        ];
        items.extend(shown.iter().map(String::as_str));
        let now = self
            .project
            .category
            .and_then(|c| cats.iter().position(|x| *x == c))
            .map_or(0, |i| i + 1);
        if let Some(i) = winui::combo_light(
            ui,
            r(o, fx, 180.0, 240.0, 23.0),
            &items,
            now,
            true,
            "sitegrab-category",
        ) {
            self.project.category = i.checked_sub(1).and_then(|i| cats.get(i).copied());
        }

        if winui::checkbox_light(
            ui,
            o + vec2(14.0, 226.0),
            &mut self.project.offline,
            // i18n: Site grabber: check box: the downloaded pages' links are changed to open the saved copies, to read the site without a connection
            "Make the pages work offline: their links open the saved copies",
            true,
        )
        .clicked()
            && self.project.offline
        {
            self.project.keep_folders = true;
            if self.project.folder.trim().is_empty() {
                self.project.folder = self.default_folder.clone();
            }
        }
        winui::paragraph(
            &p,
            o.x + 32.0,
            o.y + 254.0,
            // i18n: Site grabber: under "Make the pages work offline"
            crate::i18n::t(
                "Each file is saved where its address says, and each page and style sheet is changed once downloaded. Right-click the project, then Open offline copy.",
            ),
            winui::MUTED(),
            o.x + RIGHT,
            15.0,
        );
        winui::checkbox_light(
            ui,
            o + vec2(14.0, 306.0),
            &mut self.project.listed,
            // i18n: Site grabber: check box: the downloads are listed under All Downloads as well as under the project
            "List the downloads under All Downloads too",
            true,
        );
        winui::paragraph(
            &p,
            o.x + 32.0,
            o.y + 334.0,
            // i18n: Site grabber: under "List the downloads under All Downloads too"
            crate::i18n::t(
                "Else they show under the project, in Grabber projects, and in their queue.",
            ),
            winui::MUTED(),
            o.x + RIGHT,
            15.0,
        );
    }
}
