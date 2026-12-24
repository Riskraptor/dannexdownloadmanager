//! The wizard's frame: each page's heading and explanation, the line saying what is wrong, the
//! row of buttons and the move from one page to the next (each page checks what it was given).

use super::*;

impl SiteGrabDlg {
    pub(super) fn body(&mut self, ui: &mut Ui, o: Pos2, queues: &[String]) -> Outcome<Ask> {
        let p = ui.painter().clone();
        let ended_early = self.project.ended.as_ref().filter(|e| e.early()).cloned();
        let (title, about) = match self.page {
            Page::Start => (
                // i18n: Site grabber, first page's heading
                crate::i18n::t("What to grab, and where to start"),
                // i18n: Site grabber, first page's explanation
                crate::i18n::t("Choose a template and the page the grabber starts from.")
                    .to_owned(),
            ),
            Page::Save => (
                // i18n: Site grabber, second page's heading
                crate::i18n::t("Where to save the files"),
                // i18n: Site grabber, second page's explanation
                crate::i18n::t("Choose the folder and the category of the files it downloads.")
                    .to_owned(),
            ),
            Page::Explore => (
                // i18n: Site grabber, third page's heading
                crate::i18n::t("What to explore and collect"),
                // i18n: Site grabber, third page's explanation
                crate::i18n::t("Choose how far to follow links and which files to collect.")
                    .to_owned(),
            ),
            Page::Run => (
                // i18n: Site grabber, the page shown while it explores the site
                crate::i18n::t("Exploring the site"),
                // i18n: Site grabber, the explanation while it explores the site
                crate::i18n::t("Pages are read a few at a time, with a pause between requests.")
                    .to_owned(),
            ),
            Page::Files => (
                // i18n: Site grabber, the page listing what it found
                crate::i18n::t("Files found"),
                match &ended_early {
                    // How the last run ended, when it stopped before the end: Continue goes on.
                    Some(end) => crate::i18n::fmt(
                        // i18n: Site grabber, above the files found when the last run stopped early; {end} says how ("Stopped at the most pages to explore.")
                        crate::i18n::t("{end} Continue explores further."),
                        &[("end", &end_text(end))],
                    ),
                    // i18n: Site grabber, the explanation above the list of files found
                    None => crate::i18n::t("Tick the files to download, then add them to a queue.")
                        .to_owned(),
                },
            ),
        };
        winui::text_font(
            &p,
            winui::tahoma_bold(),
            o.x + 14.0,
            o.y + 22.0,
            title,
            LIGHT_TEXT(),
        );
        winui::fit(
            ui,
            &p,
            o.x + 14.0,
            o.y + 40.0,
            &about,
            winui::MUTED(),
            o.x + RIGHT,
            "sitegrab-about",
        );
        winui::etched_h(&p, o.x, o.y + 52.0, W);
        match self.page {
            Page::Start => self.start_page(ui, o),
            Page::Save => self.save_page(ui, o),
            Page::Explore => self.explore_page(ui, o),
            Page::Run => self.run_page(ui, o),
            Page::Files => self.files_page(ui, o, queues),
        }
        if let Some(e) = self.error {
            let rc = winui::fit(
                ui,
                &p,
                o.x + 14.0,
                o.y + BUTTONS_Y - 12.0,
                crate::i18n::t(e),
                winui::ERROR(),
                o.x + RIGHT,
                "sitegrab-error",
            );
            winui::readable(ui, rc, "sitegrab-error", crate::i18n::t(e));
        }
        winui::etched_h(&p, o.x, o.y + BUTTONS_Y - 8.0, W);
        self.buttons(ui, o)
    }

    // ---- the buttons ------------------------------------------------------------------------

    fn buttons(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Ask> {
        let p = ui.painter().clone();
        let y = BUTTONS_Y;
        let back_w = winui::button_width(&p, "< Back", 73.0);
        let back_on = match self.page {
            Page::Start => false,
            Page::Run => !self.running,
            _ => true,
        };
        let back = winui::button_light(
            ui,
            r(o, 14.0, y, back_w, 21.0),
            // i18n: Site grabber button: the wizard's previous page
            "< Back",
            if back_on {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            },
            false,
        )
        .clicked()
            && back_on;
        if back {
            self.error = None;
            self.page = match self.page {
                Page::Save => Page::Start,
                Page::Explore => Page::Save,
                // From the results or a failure: the settings, to change them and start again.
                _ => Page::Explore,
            };
            return Outcome::Open;
        }
        match self.page {
            Page::Start | Page::Save | Page::Explore => {
                let last = self.page == Page::Explore;
                let go = if last {
                    // i18n: Site grabber button: start exploring the site
                    crate::i18n::mark("Start")
                } else {
                    // i18n: Site grabber button: the wizard's next page
                    crate::i18n::mark("Next >")
                };
                let at =
                    winui::buttons_to_right(&p, RIGHT, 8.0, &[(go, 73.0), ("Cancel", 73.0)], 180.0);
                let next = winui::button_light(
                    ui,
                    r(o, at[0].0, y, at[0].1, 21.0),
                    go,
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, at[1].0, y, at[1].1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                if next || winui::enter_pressed(ui) {
                    return self.next();
                }
                Outcome::Open
            }
            Page::Run => {
                let running = self.running;
                let at = winui::buttons_to_right(
                    &p,
                    RIGHT,
                    8.0,
                    &[("Stop", 73.0), ("Close", 73.0)],
                    180.0,
                );
                let stop = winui::button_light(
                    ui,
                    r(o, at[0].0, y, at[0].1, 21.0),
                    // i18n: Site grabber button: stop exploring (what was found stays)
                    "Stop",
                    if running {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked();
                let close = winui::button_light(
                    ui,
                    r(o, at[1].0, y, at[1].1, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if stop && running {
                    return Outcome::Done(Ask::Stop);
                }
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            }
            Page::Files => {
                // Continue: on from where the last run stopped (it ended early).
                if self.project.can_continue() {
                    let x = 14.0 + back_w + 8.0;
                    // i18n: Site grabber button: explore further, from where the last run stopped
                    let label = crate::i18n::mark("Continue");
                    let w = winui::button_width(&p, label, 73.0);
                    if winui::button_light(
                        ui,
                        r(o, x, y, w, 21.0),
                        label,
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        self.error = None;
                        return Outcome::Done(Ask::Continue);
                    }
                }
                let any = self.checked.iter().any(|c| *c);
                // "All" is every file not in the download list already (those are greyed): a
                // project's files opened again never add a second copy of what it added.
                let known = |i: usize| self.known.get(i).copied().unwrap_or(false);
                let some = (0..self.project.found.len()).any(|i| !known(i));
                let at = winui::buttons_to_right(
                    &p,
                    RIGHT,
                    8.0,
                    &[
                        ("Download selected", 73.0),
                        ("Download all", 73.0),
                        ("Close", 73.0),
                    ],
                    200.0,
                );
                let kind = |on: bool, default: bool| match (on, default) {
                    (false, _) => ButtonKind::Disabled,
                    (true, true) => ButtonKind::Default,
                    (true, false) => ButtonKind::Normal,
                };
                let selected = winui::button_light(
                    ui,
                    r(o, at[0].0, y, at[0].1, 21.0),
                    // i18n: Site grabber button: add the ticked files to the download list
                    "Download selected",
                    kind(any, true),
                    false,
                )
                .clicked()
                    && any;
                let all = winui::button_light(
                    ui,
                    r(o, at[1].0, y, at[1].1, 21.0),
                    // i18n: Site grabber button: add every file found to the download list
                    "Download all",
                    kind(some, false),
                    false,
                )
                .clicked()
                    && some;
                let close = winui::button_light(
                    ui,
                    r(o, at[2].0, y, at[2].1, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                // Not on Enter: it may be the filter's.
                if selected || all {
                    let files = self
                        .project
                        .found
                        .iter()
                        .enumerate()
                        .filter(|&(i, _)| {
                            if all {
                                !known(i)
                            } else {
                                self.checked.get(i).copied().unwrap_or(false)
                            }
                        })
                        .map(|(_, f)| f.clone())
                        .collect();
                    return Outcome::Done(Ask::Download {
                        files,
                        queue: self.project.queue,
                        start: self.project.start_now,
                    });
                }
                Outcome::Open
            }
        }
    }

    /// Next (or Start on the last settings page): the page's own check first.
    pub(super) fn next(&mut self) -> Outcome<Ask> {
        match self.page {
            Page::Start => {
                let Some(url) = mdm_sitegrab::start_url(&self.project.spec.start) else {
                    self.error = Some(bad_address());
                    return Outcome::Open;
                };
                if self.project.name.trim().is_empty() {
                    self.project.name = url.host_str().unwrap_or_default().to_owned();
                }
                self.error = None;
                self.page = Page::Save;
                Outcome::Open
            }
            Page::Save => {
                self.page = Page::Explore;
                Outcome::Open
            }
            Page::Explore => {
                if self.project().spec.types().is_empty() {
                    self.error = Some(no_types());
                    return Outcome::Open;
                }
                self.error = None;
                Outcome::Done(Ask::Crawl)
            }
            Page::Run | Page::Files => Outcome::Open,
        }
    }
}
