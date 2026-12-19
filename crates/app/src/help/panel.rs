//! Help → Check for updates...: the window, from the check to a new version's notes, Update
//! now's steps and progress, and what it came to.

use std::time::Duration;

use egui::{pos2, vec2};

#[cfg(feature = "test-update")]
use super::REPO;
use super::VERSION;
use super::check::{CheckError, Found, Release, Slot, check};
use super::marks::{Badge, badge, failure_detail, failure_words, steps_row};
use super::tries::Step;
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// The update window's width, and its height with a new version's notes (else [`SHORT`]).
const WIDE: f32 = 480.0;
const TALL: f32 = 360.0;
const SHORT: f32 = 116.0;

/// Help → Check for updates... (and the automatic check when it finds one).
pub struct Updates {
    slot: Option<Slot>,
    result: Option<Result<Found, CheckError>>,
    /// Update now: the release file on its way (crate::update).
    job: Option<crate::update::Job>,
    /// What Update now came to, when it didn't close DDM.
    status: Option<UpdateStatus>,
    /// Update now pressed by a test (`/show update-now`, feature `test-update`).
    press: bool,
    /// The window was closed while the new version goes in place, which can't stop: it finishes
    /// out of sight and DDM restarts, or the window comes back with what went wrong.
    hidden: bool,
    /// The download's speed.
    rate: crate::update::Rate,
}

#[derive(Clone, Debug)]
enum UpdateStatus {
    Failed(crate::update::Failure),
    /// A .deb or .rpm, opened in the system's package installer.
    Opened,
}

impl Updates {
    /// Update now, as if pressed (`/show update-now`: Update now's end-to-end tests).
    #[cfg(feature = "test-update")]
    pub fn press_update_now(&mut self) {
        self.press = true;
    }

    fn new(slot: Option<Slot>, result: Option<Result<Found, CheckError>>) -> Self {
        Updates {
            slot,
            result,
            job: None,
            status: None,
            press: false,
            hidden: false,
            rate: crate::update::Rate::default(),
        }
    }

    pub fn check(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Self {
        Self::new(Some(check(rt, ctx)), None)
    }

    /// The automatic check found `release`.
    pub fn found(release: Release) -> Self {
        Self::new(None, Some(Ok(Found::Newer(release))))
    }

    /// After a restart whose update didn't install (`pending`, crate::update::Pending): the
    /// window says so, with the release asked for again (Try again).
    pub fn not_installed(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        pending: &crate::update::Pending,
    ) -> Self {
        let mut u = Self::check(rt, ctx);
        u.status = Some(UpdateStatus::Failed(crate::update::Failure::NotInstalled {
            to: pending.to.clone(),
        }));
        u
    }

    /// The window in a state of its own, for its pictures (`/show update-demo:<state>`, feature
    /// `test-update`): a release found (`found`), downloading (`downloading`), a failure
    /// (`failed`), the latest (`latest`), a check that failed (`offline`).
    #[cfg(feature = "test-update")]
    pub fn demo(state: &str) -> Self {
        let notes = crate::notes::latest_section(crate::notes::CHANGELOG)
            .map(|(_, n)| n)
            .unwrap_or_default();
        let release = Release {
            version: "9.9.9".into(),
            tag: "v9.9.9".into(),
            date: "2026-12-01".into(),
            notes,
            page: format!("{REPO}/releases"),
            assets: Vec::new(),
            sizes: Vec::new(),
        };
        let mut u = Self::found(release);
        match state {
            "latest" => u.result = Some(Ok(Found::Latest)),
            "offline" => u.result = Some(Err(CheckError::Offline("No such host is known".into()))),
            "failed" => {
                u.status = Some(UpdateStatus::Failed(crate::update::Failure::InUse(
                    std::path::PathBuf::from(
                        r"C:\Apps\Dannex Download Manager\dannexdownloadmanager.exe",
                    ),
                )))
            }
            "not-installed" => {
                u.status = Some(UpdateStatus::Failed(crate::update::Failure::NotInstalled {
                    to: "9.9.9".into(),
                }))
            }
            _ => {}
        }
        u
    }

    /// `weekly`: the automatic check (its switch is here, under the answer). `running`: the
    /// downloads running now, which pause for the update and continue after the restart.
    /// `Done(true)`: the update is going in place, DDM closes for it (and starts again).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
        weekly: &mut bool,
        running: &[u64],
    ) -> Outcome<bool> {
        if let Some(r) = self.slot.as_ref().and_then(Slot::take) {
            self.result = Some(r);
            self.slot = None;
        }
        // The release file arrived (checked) and is in place (on the job's thread): DDM closes
        // once the new copy (or the setup) has started.
        if let Some(res) = self.job.as_ref().and_then(crate::update::Job::result) {
            self.job = None;
            match res {
                Ok(crate::update::Next::Restart(mut cmd)) => {
                    if let Some(Ok(Found::Newer(rel))) = &self.result {
                        crate::update::write_pending(&crate::update::Pending {
                            to: rel.version.clone(),
                            from: VERSION.to_owned(),
                            resume: running.to_vec(),
                            page: rel.page.clone(),
                        });
                    }
                    match cmd.spawn() {
                        Ok(_) => return Outcome::Done(true),
                        Err(e) => {
                            crate::update::drop_pending();
                            tracing::warn!("update: the new copy didn't start: {e}");
                            self.status = Some(UpdateStatus::Failed(
                                crate::update::Failure::Other(e.to_string()),
                            ));
                        }
                    }
                }
                Ok(crate::update::Next::Opened) => self.status = Some(UpdateStatus::Opened),
                Err(crate::update::Failure::Cancelled) => {}
                Err(f) => self.status = Some(UpdateStatus::Failed(f)),
            }
            self.hidden = false;
        }
        if let Some(job) = &self.job {
            ctx.request_repaint_after(Duration::from_millis(100));
            let got = job.progress.got.load(std::sync::atomic::Ordering::Relaxed);
            self.rate.sample(ctx.input(|i| i.time), got);
        }
        // Closed past the point of no return: it finishes out of sight.
        if self.hidden {
            return Outcome::Open;
        }
        let tall = matches!(self.result, Some(Ok(Found::Newer(_))));
        let out = window(
            ctx,
            "updates",
            "Check for updates",
            [WIDE, if tall { TALL } else { SHORT }],
            false,
            winui::BG(),
            |ui, o| {
                if tall {
                    self.release_body(ui, o, rt, weekly, running.len())
                } else {
                    self.short_body(ui, o, rt, weekly)
                }
            },
        );
        match out {
            // Its ×, past the point of no return: the window goes, the update goes on.
            Outcome::Closed if self.job.as_ref().is_some_and(|j| !j.phase().cancellable()) => {
                self.hidden = true;
                Outcome::Open
            }
            other => other,
        }
    }

    /// Checking, the latest, or a check that failed: one line and its buttons.
    fn short_body(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        rt: &tokio::runtime::Handle,
        weekly: &mut bool,
    ) -> Outcome<bool> {
        let mut p = ui.painter().clone();
        let ink = winui::TEXT();
        let (left, right) = (o.x + 12.0, o.x + WIDE - 12.0);
        let bottom = SHORT - 32.0;
        let time = ui.input(|i| i.time);
        let id = egui::Id::unique("update-check");
        // An answer that was waited for fades in; one that came at once is just there, and the
        // bar never shows for it.
        let waiting = crate::loading::shown(ui, id, self.result.is_none());
        let arrived = crate::loading::arrived(ui, id, self.result.is_some());
        if self.result.is_some() {
            p.multiply_opacity(arrived);
        }
        let failed = matches!(self.result, Some(Err(_)));
        match &self.result {
            None => {
                winui::text(
                    &p,
                    left,
                    o.y + 26.0,
                    crate::i18n::t("Checking for updates..."),
                    ink,
                );
                if let Some(alpha) = waiting {
                    let mut p = p.clone();
                    p.multiply_opacity(alpha);
                    let rc =
                        egui::Rect::from_min_max(pos2(left, o.y + 38.0), pos2(right, o.y + 42.0));
                    crate::loading::busy_bar(ui, &p, rc);
                }
                // What it waits for, under the bar: the line above and the bar stay as they are.
                let step = self.slot.as_ref().map(Slot::step).unwrap_or_default();
                if let Some(words) = step_words(step) {
                    let muted = winui::MUTED();
                    winui::fit(ui, &p, left, o.y + 60.0, words, muted, right, "update-step");
                }
            }
            Some(Ok(_)) => {
                badge(&p, left + 7.0, o.y + 30.0, 7.0, Badge::Done, time);
                let line = crate::i18n::fmt(
                    crate::i18n::t(
                        "You have the latest version of Dannex Download Manager ({version}).",
                    ),
                    &[("version", VERSION)],
                );
                winui::paragraph(&p, left + 22.0, o.y + 34.0, &line, ink, right, 13.0);
            }
            Some(Err(e)) => {
                badge(&p, left + 7.0, o.y + 22.0, 7.0, Badge::Problem, time);
                let head = winui::text_font(
                    &p,
                    winui::tahoma_bold(),
                    left + 22.0,
                    o.y + 26.0,
                    // i18n: Check for updates: headline when the check got no answer (the reason under it)
                    crate::i18n::t("DDM couldn't check for updates"),
                    ink,
                );
                let words = e.words();
                let rect = winui::fit(
                    ui,
                    &p,
                    left + 22.0,
                    o.y + 46.0,
                    &words,
                    winui::MUTED(),
                    right,
                    "update-error",
                );
                if let Some(d) = e.detail() {
                    winui::full_on_hover(ui, rect.union(head), "update-error-detail", d);
                }
            }
        }
        let close_label = if self.result.is_none() {
            // i18n: button: stop checking for updates
            crate::i18n::mark("Cancel")
        } else {
            crate::i18n::mark("OK")
        };
        let row: Vec<(&str, f32)> = failed
            .then_some(("Retry", 73.0))
            .into_iter()
            .chain([(close_label, 73.0)])
            .collect();
        let placed = winui::buttons_to_right(&p, WIDE - 12.0, 9.0, &row, 150.0);
        let (first_at, close_at) = (placed[0], placed[placed.len() - 1]);
        winui::checkbox_until(
            ui,
            o + vec2(12.0, bottom + 4.0),
            weekly,
            // i18n: check box in the update window: look for a new version every time DDM starts
            "Check for updates at every start",
            true,
            Some(o.x + first_at.0 - 8.0),
        );
        let mut enter = winui::enter_pressed(ui);
        if failed {
            // i18n: button: check for updates again
            let retry = winui::button(
                ui,
                r(o, first_at.0, bottom, first_at.1, 21.0),
                "Retry",
                ButtonKind::Default,
                false,
                None,
            );
            if retry.clicked() || enter {
                self.slot = Some(check(rt, ui.ctx()));
                self.result = None;
                enter = false;
            }
        }
        let kind = if failed {
            ButtonKind::Normal
        } else {
            ButtonKind::Default
        };
        let close = winui::button(
            ui,
            r(o, close_at.0, bottom, close_at.1, 21.0),
            close_label,
            kind,
            false,
            None,
        )
        .clicked();
        if close || winui::escape_pressed(ui) || enter {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }

    /// A new version: its notes, what Update now is doing or came to, and its buttons.
    fn release_body(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        rt: &tokio::runtime::Handle,
        weekly: &mut bool,
        running: usize,
    ) -> Outcome<bool> {
        use crate::update::Phase;
        let Some(Ok(Found::Newer(rel))) = self.result.clone() else {
            return Outcome::Open;
        };
        let p = ui.painter().clone();
        let (ink, muted) = (winui::TEXT(), winui::MUTED());
        let (left, right) = (o.x + 12.0, o.x + WIDE - 12.0);
        let time = ui.input(|i| i.time);
        let install = mdm_tools::update::Install::detect();
        // A package of another package manager (pacman, …): that one updates it.
        let managed = install == mdm_tools::update::Install::System;
        let asset = crate::update::asset_for(install, &rel.version, &rel.assets);
        let size = asset.as_deref().and_then(|a| rel.size_of(a));
        // The headline and what is known of the release.
        let headline = crate::i18n::fmt(
            // i18n: Check for updates: headline when a new version is out; {version} like "2.0.2"
            crate::i18n::t("Dannex Download Manager {version} is available"),
            &[("version", &rel.version)],
        );
        let shown = winui::ellipsize(&p, &winui::tahoma_bold(), &headline, right - left);
        let drawn = winui::text_font(&p, winui::tahoma_bold(), left, o.y + 24.0, &shown, ink);
        if shown != headline {
            winui::full_on_hover(ui, drawn, "update-line", &headline);
        }
        let about = if managed {
            crate::i18n::fmt(
                // i18n: Check for updates, under the new version's line, when DDM was installed by the Linux system's package manager (pacman, ...), which DDM can't update itself
                crate::i18n::t(
                    "You have version {version}, from your system's package manager: update it there.",
                ),
                &[("version", VERSION)],
            )
        } else {
            let mut parts = vec![crate::i18n::fmt(
                // i18n: Check for updates, under the new version's headline, first of a few facts separated by dots; {version} the running version, like "2.0.1"
                crate::i18n::t("You have {version}"),
                &[("version", VERSION)],
            )];
            if !rel.date.is_empty() {
                parts.push(crate::i18n::fmt(
                    // i18n: Check for updates, under the new version's headline: when it came out; {date} like "2026-12-01"
                    crate::i18n::t("Released {date}"),
                    &[("date", &crate::i18n::ltr(&rel.date))],
                ));
            }
            // How big its download is.
            if let Some(s) = size {
                parts.push(crate::model::size(s));
            }
            parts.join("   ·   ")
        };
        winui::fit(
            ui,
            &p,
            left,
            o.y + 42.0,
            &about,
            muted,
            right,
            "update-have",
        );
        let failure = match &self.status {
            Some(UpdateStatus::Failed(f)) if *f != crate::update::Failure::Cancelled => {
                Some(f.clone())
            }
            _ => None,
        };
        // Something to say under the notes: Update now's progress, what it came to, or the
        // downloads it will pause. Else the notes take that room too.
        let below = self.job.is_some()
            || failure.is_some()
            || self.status.is_some()
            || (!managed && running > 0 && asset.is_some());
        // What's new: the release's CHANGELOG section(s), formatted (crate::notes); it scrolls when
        // longer than the box (issue #5).
        let bottom_of_notes = if below { 226.0 } else { TALL - 44.0 };
        let notes =
            egui::Rect::from_min_max(pos2(left, o.y + 52.0), pos2(right, o.y + bottom_of_notes));
        winui::field_frame(&p, winui::rect(notes), winui::FieldLook::ReadOnly);
        crate::notes::view(
            ui,
            egui::Id::unique("update-notes"),
            notes,
            &release_notes(&rel.notes),
            ink,
            true,
        );
        // Under the notes: how Update now is going, or what it came to.
        let y = o.y + 236.0;
        if let Some(job) = &self.job {
            let phase = job.phase();
            let (got, total) = (
                job.progress.got.load(std::sync::atomic::Ordering::Relaxed),
                job.progress
                    .total
                    .load(std::sync::atomic::Ordering::Relaxed),
            );
            let downloaded = total > 0 && got >= total;
            // The step's mark breathes, and the bar moves: steadily, or not at all with less
            // motion.
            crate::loading::keep_moving(ui);
            let beat = if crate::loading::reduced() { 0.0 } else { time };
            steps_row(
                &p,
                left,
                right,
                y + 14.0,
                crate::update::Step::of(phase, downloaded),
                beat,
            );
            let fraction = job
                .progress
                .fraction()
                .filter(|_| matches!(phase, Phase::Downloading | Phase::Retrying) && !downloaded);
            let line = match phase {
                Phase::Downloading | Phase::Retrying if downloaded => {
                    // i18n: Check for updates, after Update now downloaded the file: checking it against the release's signed checksums
                    crate::i18n::t("Checking the update...").to_owned()
                }
                Phase::Downloading => crate::i18n::fmt(
                    // i18n: Check for updates, while Update now downloads; {percent} like "42%"
                    crate::i18n::t("Downloading the update... {percent}"),
                    &[(
                        "percent",
                        &fraction.map_or(String::new(), |f| crate::i18n::percent(f64::from(f), 0)),
                    )],
                ),
                Phase::Retrying => crate::i18n::fmt(
                    // i18n: Check for updates: the update's download was cut off and starts again by itself; {try} and {tries} like "2" and "4"
                    crate::i18n::t("Connection lost. Retrying ({try}/{tries})..."),
                    &[
                        ("try", &crate::i18n::integer(u64::from(job.attempt()))),
                        (
                            "tries",
                            &crate::i18n::integer(u64::from(crate::update::DOWNLOAD_TRIES)),
                        ),
                    ],
                ),
                // i18n: Check for updates: unpacking the downloaded update, before anything changes
                Phase::Preparing => crate::i18n::t("Preparing the update...").to_owned(),
                // i18n: Check for updates: the system's password prompt is open for the update
                Phase::Authorizing => crate::i18n::t("Waiting for your password...").to_owned(),
                // i18n: Check for updates, after Update now downloaded it: unpacking and putting the new version in place
                Phase::Replacing => crate::i18n::t("Installing the update...").to_owned(),
            };
            winui::fit(ui, &p, left, y + 40.0, &line, ink, right, "update-status");
            let rc = egui::Rect::from_min_max(pos2(left, y + 46.0), pos2(right, y + 50.0));
            let id = egui::Id::unique("update-progress");
            // Known progress glides. The rest moves without one; a moment of it (the check of
            // the file) leaves the full bar as it is.
            let busy = crate::loading::shown(ui, id, fraction.is_none());
            match (fraction, busy) {
                (Some(f), _) => {
                    let f = crate::loading::glide(ui, id, f);
                    winui::progress_bar(&p, rc, Some(f), time);
                }
                (None, Some(alpha)) => {
                    let mut p = p.clone();
                    p.multiply_opacity(alpha);
                    crate::loading::busy_bar(ui, &p, rc);
                }
                (None, None) => {
                    winui::progress_bar(&p, rc, Some(if downloaded { 1.0 } else { 0.0 }), time)
                }
            }
            let detail = match phase {
                Phase::Downloading if !downloaded && total > 0 => {
                    let mut parts = vec![crate::i18n::fmt(
                        // i18n: how much of the update has come; {done} and {total} are sizes like "12.40 MB"
                        crate::i18n::t("{done} of {total}"),
                        &[
                            ("done", &crate::model::size(got)),
                            ("total", &crate::model::size(total)),
                        ],
                    )];
                    if let Some(speed) = self.rate.speed() {
                        parts.push(crate::model::rate(speed));
                    }
                    if let Some(left) = self.rate.secs_left(got, total) {
                        parts.push(crate::i18n::fmt(
                            // i18n: time until the update's download ends; {time} like "1 min 22 sec"
                            crate::i18n::t("{time} left"),
                            &[("time", &crate::model::time(left))],
                        ));
                    }
                    parts.join("   ·   ")
                }
                Phase::Downloading | Phase::Preparing | Phase::Authorizing => String::new(),
                Phase::Retrying => crate::i18n::t(
                    // i18n: Check for updates, under the update's progress while its download starts again by itself
                    "It resumes where it stopped.",
                )
                .to_owned(),
                Phase::Replacing => crate::i18n::t(
                    // i18n: Check for updates, under the update's progress once Cancel is greyed out: DDM closes and starts again by itself
                    "Can't be cancelled now. DDM restarts when done.",
                )
                .to_owned(),
            };
            winui::fit(
                ui,
                &p,
                left,
                y + 66.0,
                &detail,
                muted,
                right,
                "update-detail",
            );
        } else if let Some(f) = &failure {
            let (head, hint) = failure_words(f);
            badge(&p, left + 7.0, y + 10.0, 7.0, Badge::Problem, time);
            let lines = winui::paragraph(
                &p,
                left + 22.0,
                y + 14.0,
                &head,
                winui::ERROR(),
                right,
                14.0,
            );
            winui::paragraph(
                &p,
                left + 22.0,
                y + 18.0 + 14.0 * lines as f32,
                &hint,
                muted,
                right,
                14.0,
            );
            if let Some(d) = failure_detail(f) {
                let zone = egui::Rect::from_min_max(pos2(left, y), pos2(right, y + 76.0));
                winui::full_on_hover(ui, winui::rect(zone), "update-failure-detail", &d);
            }
        } else if matches!(self.status, Some(UpdateStatus::Opened)) {
            badge(&p, left + 7.0, y + 10.0, 7.0, Badge::Done, time);
            winui::paragraph(
                &p,
                left + 22.0,
                y + 14.0,
                crate::i18n::t("The update is open in your system's package installer."),
                ink,
                right,
                14.0,
            );
        } else if !managed && running > 0 && asset.is_some() {
            // What the person must know before Update now: their running downloads.
            // i18n: Check for updates, under the notes: the downloads running now, which Update now pauses and DDM resumes after restarting; {n} how many
            let said = crate::i18n::tn(
                running as u64,
                "{n} download will pause and resume after the restart.",
                "{n} downloads will pause and resume after the restart.",
            );
            winui::paragraph(&p, left, y + 14.0, &said, muted, right, 14.0);
        }
        // The buttons.
        let failed = failure.is_some();
        let retry = failure
            .as_ref()
            .is_some_and(crate::update::Failure::can_retry)
            && asset.is_some();
        let working = self.job.is_some();
        let cancellable = self.job.as_ref().is_none_or(|j| j.phase().cancellable());
        // The first button: Update now (Try again after a failure) or Download; then Download
        // page after a failure; then Later, Cancel or Close.
        let first: Option<&str> = if managed || matches!(self.status, Some(UpdateStatus::Opened)) {
            None
        } else if failed {
            // i18n: button: try the update again after it failed
            retry.then_some(crate::i18n::mark("Try again"))
        } else if asset.is_some() {
            // i18n: button: download and install the new version, then restart
            Some(crate::i18n::mark("Update now"))
        } else {
            // i18n: button: open the new version's page (this copy can't update itself)
            Some(crate::i18n::mark("Download"))
        };
        // i18n: button: opens the new version's page on the website, where its files can be downloaded by hand
        let page_label = failed.then_some(crate::i18n::mark("Download page"));
        let close_label = if working {
            // i18n: button: stop downloading the update
            crate::i18n::mark("Cancel")
        } else if failed {
            crate::i18n::mark("Close")
        } else if first.is_some() {
            // i18n: button: not now (download the update later)
            crate::i18n::mark("Later")
        } else {
            crate::i18n::mark("OK")
        };
        let row: Vec<(&str, f32)> = first
            .into_iter()
            .chain(page_label)
            .chain([close_label])
            .map(|l| (l, 73.0))
            .collect();
        let bottom = TALL - 32.0;
        let placed = winui::buttons_to_right(&p, WIDE - 12.0, 9.0, &row, 160.0);
        let at = |i: usize| r(o, placed[i].0, bottom, placed[i].1, 21.0);
        // Before the buttons, when nothing runs: the automatic check's switch.
        if !working && !failed {
            winui::checkbox_until(
                ui,
                o + vec2(12.0, bottom + 4.0),
                weekly,
                // i18n: check box in the update window: look for a new version every time DDM starts
                "Check for updates at every start",
                true,
                Some(o.x + placed[0].0 - 8.0),
            );
        }
        let mut enter = winui::enter_pressed(ui);
        let mut start = std::mem::take(&mut self.press) && !working;
        let mut i = 0;
        if let Some(label) = first {
            let kind = if working {
                ButtonKind::Disabled
            } else {
                ButtonKind::Default
            };
            let pressed =
                winui::button(ui, at(i), label, kind, false, None).clicked() || (enter && !working);
            if pressed {
                enter = false;
                if asset.is_some() {
                    start = true;
                } else {
                    crate::launch::open(&rel.page);
                    return Outcome::Done(false);
                }
            }
            i += 1;
        }
        if page_label.is_some() {
            if winui::button(ui, at(i), "Download page", ButtonKind::Normal, false, None).clicked()
                && !crate::offscreen()
            {
                crate::launch::open(&rel.page);
            }
            i += 1;
        }
        if start && let Some(asset) = asset.clone() {
            self.status = None;
            self.rate = crate::update::Rate::default();
            self.job = Some(crate::update::Job::start(
                rt,
                ui.ctx(),
                install,
                rel.assets.clone(),
                asset,
            ));
        }
        let kind = if !cancellable {
            ButtonKind::Disabled
        } else if first.is_some() || failed {
            ButtonKind::Normal
        } else {
            ButtonKind::Default
        };
        let close = winui::why_disabled(
            winui::button(ui, at(i), close_label, kind, false, None),
            !cancellable,
            // i18n: hover text on the greyed-out Cancel button while the new version goes in place
            "Can't be cancelled now.",
        )
        .clicked();
        if !cancellable {
            Outcome::Open
        } else if (close || winui::escape_pressed(ui)) && working {
            // Cancel: the download stops, the window stays (Update now again, Later).
            if let Some(job) = self.job.take()
                && !job.cancel()
            {
                self.job = Some(job);
            }
            Outcome::Open
        } else if close || winui::escape_pressed(ui) || (enter && first.is_none()) {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }
}

/// Where a check is, under its bar; nothing while it goes as usual.
fn step_words(step: Step) -> Option<&'static str> {
    use crate::i18n::t;
    Some(match step {
        Step::Asking => return None,
        // i18n: Check for updates, under the moving bar: the server's answer takes longer than usual
        Step::Slow => t("The connection is slow. Still waiting for the answer."),
        // i18n: Check for updates, under the moving bar: the server didn't answer in time and is asked again by itself
        Step::Again => t("No answer yet. Trying again."),
        // i18n: Check for updates, under the moving bar: this computer is offline or can't reach the server; DDM tries again by itself
        Step::NoConnection => t("No connection. Trying again."),
        // i18n: Check for updates, under the moving bar: a newer version was found, and its notes are on their way
        Step::Details => t("A new version is out. Getting what's new."),
    })
}

/// What's new in a release, as the update window shows it: its CHANGELOG section (the GitHub
/// release's notes without what the release workflow adds around it, crate::notes), else (a release
/// whose notes are only that) what there is.
fn release_notes(body: &str) -> Vec<crate::notes::Block> {
    let section = crate::notes::release_section(body);
    crate::notes::parse(if section.is_empty() { body } else { &section })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The update window shows the release's CHANGELOG section: GitHub's notes for 1.1.5 (as
    /// release.yml made them) less the Mac builds' invitation.
    #[test]
    fn the_update_window_shows_the_changelog_section() {
        let body = "**On a Mac?** Try the `-experimental` files.\n\n- **HTTP/2 downloads:** HTTPS\n  downloads negotiate it.\n\n## Thanks to\n\n<a href=\"x\"><img src=\"y\"></a>\n\n@someone";
        assert_eq!(
            crate::notes::to_plain(&release_notes(body)),
            "• HTTP/2 downloads: HTTPS downloads negotiate it."
        );
        // Notes that are only the workflow's own: shown as they are rather than nothing.
        assert_eq!(
            crate::notes::to_plain(&release_notes("**On a Mac?** Try it.")),
            "On a Mac? Try it."
        );
    }
}
