//! The window under its title bar: the tab page shown, the speed graph's band under it, the
//! bar, the button row (details, Download with the browser, Play while downloading or Save,
//! Pause or Resume, Cancel) and the details (a torrent's tabs, or each connection's part).

use super::*;

impl Progress {
    /// `frac`: the download's fraction as it is (the text); `drawn`: the bar's fill and the
    /// segments as they glide ([`Glide`]).
    pub(super) fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        item: &Item,
        snap: Option<&Snapshot>,
        frac: Option<f64>,
        drawn: (f64, &[(u64, f64)]),
    ) -> Action {
        let p = ui.painter().clone();
        self.sync_rename_from_item(item);
        if let Some(wait) = self.poll_rename_autosave(std::time::Instant::now()) {
            ui.ctx()
                .request_repaint_after(wait + std::time::Duration::from_millis(15));
        }
        if self.tab == Tab::Networks && !self.has_networks() {
            self.tab = Tab::Status;
        }
        let hide = self.tabs(ui, o);
        let hide_tab = match self.tab {
            Tab::Status => {
                self.status_page(ui, o, item, snap, frac);
                false
            }
            Tab::Networks => {
                self.networks_page(ui, o);
                false
            }
            Tab::Limiter => self.limiter_page(ui, o, item),
            Tab::Completion => self.completion_page(ui, o, item),
        };
        if hide_tab {
            self.hide(self.tab);
            // The strip above was drawn with the tab still on it: draw the window again at once,
            // without showing this pass, so the tab goes in one step. A download's window
            // otherwise waits for its next timed repaint (250 ms while it downloads) on the old page.
            ui.ctx().request_discard("Hide tab");
            ui.ctx().request_repaint();
        }

        // The speed graph (beyond IDM) in its band under the tab page; the rest under it.
        let band = o + vec2(0.0, self.status_drop());
        let runs = item.status == Status::Downloading;
        let by_net = self.nets.as_ref().map(layers).unwrap_or_default();
        crate::speedgraph::progress_band(ui, &p, band, self.speed.as_ref(), &by_net, runs, self.id);
        let lower = band + vec2(0.0, GRAPH_BAND);

        // The progress bar: IDM's green on the shared, themed track.
        winui::meter(&p, r(lower, 17.0, 180.0, 513.0, 16.0), drawn.0 as f32);

        let mut action = if hide { Action::Hide } else { Action::None };
        let details_label = if self.details {
            crate::i18n::mark("<< Hide details")
        } else {
            crate::i18n::mark("Show details >>")
        };
        let other_tab = self.tab != Tab::Status;
        let kind = if other_tab {
            ButtonKind::Default
        } else {
            ButtonKind::Normal
        };
        // The row as wide as its labels in this language need (#192), each laid out for the
        // longer of its two labels so it keeps its size when they change; Cancel stays at the
        // window's edge. A download the site's bot check refused (#376) has "Download with the
        // browser" between the details and Resume.
        let with_browser = crate::handback::offered(item);
        // A download whose link expired: Refresh download address, right on the error.
        let refresh = !with_browser && crate::refresh::offered(item);
        // A running torrent with a video or sound file, or such a file from the web: the Dannex
        // Player, as the list's right-click menu has it, in the same place. One watched without saving (Watch now)
        // plays already: Save there instead.
        let keep = !with_browser && item.only_watched();
        let playable =
            !with_browser
                && !keep
                && item.status == Status::Downloading
                && if item.remote.is_some() {
                    // Through a debrid service (#44): from the service's link, or the disk.
                    crate::app::player::remote_playable(item)
                } else {
                    crate::app::player::web_playable(item)
                        || item.torrent.as_ref().zip(self.host.as_ref()).is_some_and(
                            |(spec, host)| crate::app::player::torrent_playable(host, &spec.hash),
                        )
                };
        let mut row = vec![
            (
                winui::widest_label(&p, &["<< Hide details", "Show details >>"]),
                30.0,
                138.0,
            ),
            (winui::widest_label(&p, &["Pause", "Resume"]), 311.0, 82.0),
            ("Cancel", 422.0, 73.0),
        ];
        if with_browser {
            row.insert(1, ("Download with the browser", 176.0, 127.0));
        } else if refresh {
            row.insert(1, ("Refresh download address", 172.0, 131.0));
        } else if playable {
            row.insert(1, ("Play while downloading", 176.0, 127.0));
        } else if keep {
            row.insert(1, ("Save", 176.0, 127.0));
        }
        let mut placed = winui::button_row(&p, &row, 8.0, 30.0, 200.0);
        let browser_at = with_browser.then(|| placed.remove(1));
        let refresh_at = refresh.then(|| placed.remove(1));
        let play_at = playable.then(|| placed.remove(1));
        let keep_at = keep.then(|| placed.remove(1));
        let [details_at, pause_at, cancel_at] = placed[..] else {
            unreachable!("three buttons")
        };
        if winui::button(
            ui,
            r(lower, details_at.0, 206.0, details_at.1, 22.0),
            details_label,
            kind,
            false,
            None,
        )
        .clicked()
        {
            self.details = !self.details;
            self.details_chosen = Some(self.details);
        }
        if let Some(at) = browser_at
            && winui::button(
                ui,
                r(lower, at.0, 206.0, at.1, 22.0),
                // i18n: button of a download the site's bot check (Cloudflare) refused: open its address in the web browser, which downloads the file itself (and keeps it); the same words as the right-click item
                "Download with the browser",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            action = Action::WithBrowser;
        }
        if let Some(at) = refresh_at
            && winui::button(
                ui,
                r(lower, at.0, 206.0, at.1, 22.0),
                // i18n: button of a download whose link expired (the server refused it, or no longer has it): DDM looks for a new link to the file and goes on from where it was; the same words as the right-click item
                "Refresh download address",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            action = Action::Refresh;
        }
        if let Some(at) = play_at
            && winui::button(
                ui,
                r(lower, at.0, 206.0, at.1, 22.0),
                // i18n: button of a running torrent's progress window: plays its video or sound in the Dannex Player while the pieces arrive (the same words as the right-click item)
                "Play while downloading",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            action = Action::Play;
        }
        if let Some(at) = keep_at
            && winui::button(
                ui,
                r(lower, at.0, 206.0, at.1, 22.0),
                // i18n: button of the progress window of a torrent watched without saving (Watch now): keep it as a normal download in its folder (the same words as the right-click item)
                "Save",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
        {
            action = Action::Keep;
        }
        let running = item.status == Status::Downloading;
        let can_resume = matches!(item.status, Status::Stopped | Status::Error);
        let (label, pkind) = if running {
            // i18n: verb: pause the download
            (crate::i18n::mark("Pause"), ButtonKind::Normal)
        } else if can_resume {
            // i18n: verb: continue the download
            (crate::i18n::mark("Resume"), ButtonKind::Normal)
        } else {
            (crate::i18n::mark("Pause"), ButtonKind::Disabled)
        };
        if winui::button(
            ui,
            r(lower, pause_at.0, 206.0, pause_at.1, 22.0),
            label,
            pkind,
            false,
            None,
        )
        .clicked()
        {
            action = if running {
                Action::Pause
            } else {
                Action::Resume
            };
        }
        if winui::button(
            ui,
            r(lower, cancel_at.0, 206.0, cancel_at.1, 22.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            action = Action::Cancel;
        }

        if self.details && item.torrent.is_some() {
            self.torrent_details(ui, &p, lower + vec2(0.0, torrent_drop(item)), item);
        } else if self.details {
            // i18n: progress window: caption over the bar showing where each connection started in the file and how far it has got
            let caption = crate::i18n::t("Each connection's part of the file");
            // Over the middle of the bar (17 to 529), however long its translation is.
            let beside = ((512.0 - winui::text_width(&p, caption)) / 2.0).max(0.0);
            winui::text_in_window(
                ui,
                &p,
                lower.x + 17.0 + beside.round(),
                lower.y + 242.0,
                caption,
                winui::TEXT(),
            );
            segment_bar(&p, lower, item, drawn.1, self.nets.as_ref());
            let nets = self.nets.as_ref().filter(|n| !n.of.is_empty());
            connections(ui, &p, lower, snap, nets);
        }
        action
    }
}
