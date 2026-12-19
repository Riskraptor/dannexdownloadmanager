//! The third page (how far to explore, what to collect, the limits) and the page shown while the
//! site is explored (pages read, files found, the address being read, how it ended).

use super::*;

impl SiteGrabDlg {
    // ---- page 3: depth, scope, types, patterns, limits -------------------------------------

    pub(super) fn explore_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let mid = 300.0;
        // Left: how far, where, which types.
        let labels = [
            // i18n: Site grabber: label of how many links deep it explores
            crate::i18n::t("Depth:"),
            // i18n: Site grabber: label of the user's own file extensions to collect
            crate::i18n::t("Other types:"),
        ];
        let fx = winui::label_column(&p, 14.0, &labels, 70.0);
        winui::text_right(&p, o.x + fx - 7.0, o.y + 80.0, labels[0], LIGHT_TEXT());
        winui::spin_box(
            ui,
            r(o, fx, 64.0, 64.0, 23.0),
            &mut self.depth,
            0,
            u64::from(mdm_sitegrab::MAX_DEPTH),
            true,
            "sitegrab-depth",
        );
        winui::fit(
            ui,
            &p,
            o.x + fx + 72.0,
            o.y + 80.0,
            // i18n: Site grabber: after the Depth box: how many links away from the start page pages are explored
            crate::i18n::t("links from the start page"),
            LIGHT_TEXT(),
            o.x + mid - 12.0,
            "sitegrab-depth-after",
        );
        text(
            &p,
            o.x + 14.0,
            o.y + 110.0,
            // i18n: Site grabber: before the choice of which sites' pages are explored
            crate::i18n::t("Explore pages on:"),
            LIGHT_TEXT(),
        );
        let scopes = [
            // i18n: Site grabber: explore pages on the start address's host only
            (Scope::SameHost, crate::i18n::mark("The same host")),
            // i18n: Site grabber: explore pages on the start address's domain and its subdomains
            (
                Scope::SameDomain,
                crate::i18n::mark("The same domain and its subdomains"),
            ),
            // i18n: Site grabber: explore pages on any site the links lead to
            (Scope::Any, crate::i18n::mark("Any site")),
        ];
        for (k, (scope, caption)) in scopes.into_iter().enumerate() {
            if winui::radio_light_until(
                ui,
                o + vec2(24.0, 116.0 + 19.0 * k as f32),
                self.project.spec.scope == scope,
                caption,
                true,
                Some(o.x + mid - 8.0),
            )
            .clicked()
            {
                self.project.spec.scope = scope;
            }
        }
        winui::checkbox_light_until(
            ui,
            o + vec2(14.0, 178.0),
            &mut self.project.spec.below,
            // i18n: Site grabber: explore only the pages in the start address's folder and below it (part of a site), not those above it
            "Only pages under the start address's folder",
            true,
            Some(o.x + mid - 8.0),
        );
        winui::checkbox_light_until(
            ui,
            o + vec2(14.0, 198.0),
            &mut self.project.spec.files_anywhere,
            // i18n: Site grabber: collect the files explored pages link to on other sites too (pictures on another host)
            "Collect files from other sites too",
            true,
            Some(o.x + mid - 8.0),
        );
        text(
            &p,
            o.x + 14.0,
            o.y + 234.0,
            // i18n: Site grabber: before the file types to collect
            crate::i18n::t("File types:"),
            LIGHT_TEXT(),
        );
        let groups = [
            // i18n: Site grabber: a file type to collect
            (Group::Images, crate::i18n::mark("Images")),
            // i18n: Site grabber: a file type to collect
            (Group::Video, crate::i18n::mark("Video")),
            // i18n: Site grabber: a file type to collect
            (Group::Audio, crate::i18n::mark("Audio")),
            // i18n: Site grabber: a file type to collect
            (Group::Documents, crate::i18n::mark("Documents")),
            // i18n: Site grabber: a file type to collect (zip, rar, 7z…)
            (Group::Archives, crate::i18n::mark("Archives")),
            // i18n: Site grabber: a file type to collect (exe, msi, dmg…)
            (Group::Programs, crate::i18n::mark("Programs")),
            // i18n: Site grabber: a file type to collect: the pages themselves
            (Group::Pages, crate::i18n::mark("Web pages")),
            // i18n: Site grabber: a file type to collect: what pages need to show
            (Group::Assets, crate::i18n::mark("Styles, scripts, fonts")),
        ];
        let mut changed = false;
        for (k, (g, caption)) in groups.into_iter().enumerate() {
            let (x, until) = if k < 4 {
                (24.0, 150.0)
            } else {
                (156.0, mid - 8.0)
            };
            let mut on = self.project.spec.groups.contains(&g);
            if winui::checkbox_light_until(
                ui,
                o + vec2(x, 242.0 + 19.0 * (k % 4) as f32),
                &mut on,
                caption,
                true,
                Some(o.x + until),
            )
            .clicked()
            {
                changed = true;
                if on {
                    self.project.spec.groups.push(g);
                } else {
                    self.project.spec.groups.retain(|x| *x != g);
                }
            }
        }
        winui::text_right(&p, o.x + fx - 7.0, o.y + 342.0, labels[1], LIGHT_TEXT());
        let before = self.project.spec.custom.clone();
        winui::edit_light(
            ui,
            r(o, fx, 328.0, mid - 12.0 - fx, 23.0),
            &mut self.project.spec.custom,
            true,
            false,
        );
        changed |= self.project.spec.custom != before;
        winui::fit(
            ui,
            &p,
            o.x + fx,
            o.y + 368.0,
            // i18n: Site grabber: under Other types
            crate::i18n::t("Extensions separated by spaces, for example PSD RAW"),
            winui::MUTED(),
            o.x + mid - 12.0,
            "sitegrab-custom-hint",
        );
        if changed {
            // Types chosen by hand: the template that has them, else Custom.
            self.project.template = Template::of(&self.project.spec);
            if self.error == Some(no_types()) {
                self.error = None;
            }
        }

        // Right: the addresses taken or left, the limits, politeness.
        let rx = mid + 6.0;
        text(
            &p,
            o.x + rx,
            o.y + 76.0,
            // i18n: Site grabber: label of the patterns a file's address must match to be collected
            crate::i18n::t("Only files whose address is like:"),
            LIGHT_TEXT(),
        );
        winui::edit_light(
            ui,
            r(o, rx, 82.0, RIGHT - rx, 23.0),
            &mut self.project.spec.include,
            true,
            false,
        );
        text(
            &p,
            o.x + rx,
            o.y + 126.0,
            // i18n: Site grabber: label of the patterns of addresses neither explored nor collected
            crate::i18n::t("Leave out addresses like:"),
            LIGHT_TEXT(),
        );
        winui::edit_light(
            ui,
            r(o, rx, 132.0, RIGHT - rx, 23.0),
            &mut self.project.spec.exclude,
            true,
            false,
        );
        winui::paragraph(
            &p,
            o.x + rx,
            o.y + 172.0,
            // i18n: Site grabber: how the address patterns are written
            crate::i18n::t(
                "* stands for any text and ? for one character; a pattern without them matches any address that contains it. Separate patterns with spaces.",
            ),
            winui::MUTED(),
            o.x + RIGHT,
            14.0,
        );
        let limits: [(&str, u32, u32); 4] = [
            // i18n: Site grabber: label of the most pages it explores
            (crate::i18n::t("Most pages:"), 1, mdm_sitegrab::MAX_PAGES),
            // i18n: Site grabber: label of the most files it collects
            (crate::i18n::t("Most files:"), 1, mdm_sitegrab::MAX_FILES),
            // i18n: Site grabber: label of the pause between two requests to one site, in milliseconds
            (
                crate::i18n::t("Pause between requests (ms):"),
                0,
                mdm_sitegrab::MAX_DELAY_MS,
            ),
            // i18n: Site grabber: label of how many requests it makes at once
            (
                crate::i18n::t("Requests at once:"),
                1,
                mdm_sitegrab::MAX_CONNECTIONS,
            ),
        ];
        let boxes = [
            &mut self.max_pages,
            &mut self.max_files,
            &mut self.delay,
            &mut self.connections,
        ];
        let bx = RIGHT - 74.0;
        for (k, ((caption, min, max), value)) in limits.into_iter().zip(boxes).enumerate() {
            let y = 236.0 + 28.0 * k as f32;
            let (rc, cut) = winui::text_right_within(
                &p,
                o.x + bx - 7.0,
                o.y + y + 14.0,
                caption,
                LIGHT_TEXT(),
                o.x + rx,
            );
            if cut {
                winui::full_on_hover(ui, rc, ("sitegrab-limit", k), caption);
            }
            winui::spin_box(
                ui,
                r(o, bx, y, 74.0, 23.0),
                value,
                u64::from(min),
                u64::from(max),
                true,
                &format!("sitegrab-limit-{k}"),
            );
        }
        winui::checkbox_light(
            ui,
            o + vec2(rx, 352.0),
            &mut self.project.spec.robots,
            // i18n: Site grabber: check box: leave out the pages the site's robots.txt asks robots not to visit
            "Follow the site's robots.txt",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(rx, 374.0),
            &mut self.project.spec.sizes,
            // i18n: Site grabber: check box: ask the server each file's size once exploring is done
            "Look up each file's size",
            true,
        );
    }

    // ---- while it explores ------------------------------------------------------------------

    pub(super) fn run_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let s = &self.status;
        let int = |n: u64| crate::i18n::integer(n);
        let (line, color) = match &s.phase {
            Phase::Exploring => (
                // i18n: Site grabber: while it reads the site's pages
                crate::i18n::t("Reading the pages...").to_owned(),
                LIGHT_TEXT(),
            ),
            Phase::Sizing { done, total } => (
                crate::i18n::fmt(
                    // i18n: Site grabber: after exploring, while it asks each file's size; {done} and {total} are numbers
                    crate::i18n::t("Looking up the files' sizes: {done} of {total}"),
                    &[("done", &int(*done as u64)), ("total", &int(*total as u64))],
                ),
                LIGHT_TEXT(),
            ),
            Phase::Ended(end) => (
                end_text(end),
                match end {
                    End::Failed(_) => winui::ERROR(),
                    _ => LIGHT_TEXT(),
                },
            ),
        };
        let running = self.running && !matches!(s.phase, Phase::Ended(_));
        let x = if running {
            crate::loading::spinner(ui, pos2(winui::mx(o.x + 20.0), o.y + 76.0), 6.0);
            34.0
        } else {
            14.0
        };
        let rc = winui::fit(
            ui,
            &p,
            o.x + x,
            o.y + 80.0,
            &line,
            color,
            o.x + RIGHT,
            "sitegrab-phase",
        );
        winui::readable(ui, rc, "sitegrab-phase", &line);
        if running {
            let fraction = match s.phase {
                Phase::Sizing { done, total } if total > 0 => Some(done as f32 / total as f32),
                _ => None,
            };
            let bar = r(o, 14.0, 92.0, W - 28.0, 4.0);
            match fraction {
                Some(_) => winui::progress_bar(&p, bar, fraction, 0.0),
                None => crate::loading::busy_bar(ui, &p, bar),
            }
        }
        let counts = [
            // i18n: Site grabber: how many pages it has read; {n} is a number
            (crate::i18n::t("Pages explored: {n}"), u64::from(s.pages)),
            // i18n: Site grabber: how many pages are still to be read; {n} is a number
            (crate::i18n::t("Pages waiting: {n}"), u64::from(s.waiting)),
            // i18n: Site grabber: how many files it has collected; {n} is a number
            (crate::i18n::t("Files found: {n}"), s.files as u64),
            // i18n: Site grabber: how many addresses the site's robots.txt kept it from; {n} is a number
            (
                crate::i18n::t("Left out for robots.txt: {n}"),
                u64::from(s.robots_skipped),
            ),
            // i18n: Site grabber: how many addresses failed (an error, no answer); {n} is a number
            (
                crate::i18n::t("Could not be read: {n}"),
                u64::from(s.failed),
            ),
        ];
        for (k, (template, n)) in counts.iter().enumerate() {
            let line = crate::i18n::fmt(template, &[("n", &int(*n))]);
            let rc = winui::fit(
                ui,
                &p,
                o.x + 14.0,
                o.y + 128.0 + 20.0 * k as f32,
                &line,
                LIGHT_TEXT(),
                o.x + RIGHT,
                ("sitegrab-count", k),
            );
            winui::readable(ui, rc, ("sitegrab-count", k), &line);
        }
        if let Some(url) = &s.current {
            let shown = crate::i18n::fmt(
                // i18n: Site grabber: the address it is reading now; {address} is a web address
                crate::i18n::t("Now: {address}"),
                &[("address", &crate::i18n::ltr(url))],
            );
            winui::fit_middle(
                ui,
                &p,
                o.x + 14.0,
                o.y + 246.0,
                &shown,
                winui::MUTED(),
                o.x + RIGHT,
                "sitegrab-now",
            );
        }
        if let Phase::Ended(End::Failed(fault)) = &s.phase {
            let why = fault_text(fault);
            winui::paragraph(
                &p,
                o.x + 14.0,
                o.y + 246.0,
                &why,
                LIGHT_TEXT(),
                o.x + RIGHT,
                15.0,
            );
        }
        if running {
            winui::paragraph(
                &p,
                o.x + 14.0,
                o.y + 290.0,
                // i18n: Site grabber, while it explores: closing the window doesn't stop it
                crate::i18n::t(
                    "You can close this window: exploring goes on. The project shows under Grabber projects in Categories; open it there to come back here.",
                ),
                winui::MUTED(),
                o.x + RIGHT,
                15.0,
            );
        }
    }
}
