//! The torrents' windows, answered: Torrent settings, the RSS feeds, Add trackers, a torrent's
//! Files and Add torrent (with the next torrent that waited for it); and, once, the sharing and
//! the file handlers at the first frame.

use super::*;

impl App {
    /// Once, at the first frame: the torrent file handlers follow the exe, and the finished
    /// torrents are shared again when asked.
    pub(super) fn torrents_at_start(&mut self) {
        if !self.torrents_started {
            self.torrents_started = true;
            // DDM's own handlers follow the exe (a portable copy may have moved); one another
            // client took since keeps them (Torrent settings says who has them).
            if self.settings.torrent_associations {
                let rt = self.rt.clone();
                crate::launch::blocking(&rt, crate::assoc::follow);
            }
            // eD2k links' handler too (Options → eD2k).
            if self.settings.ed2k_associations {
                let rt = self.rt.clone();
                crate::launch::blocking(&rt, crate::assoc::follow_ed2k);
            }
            if self.settings.torrent_keep_sharing {
                self.torrent_host.set_sharing(
                    &self.rt,
                    self.session_hashes(),
                    self.complete_torrents(),
                    true,
                );
            }
        }
    }

    /// Torrent settings: the network, the limits, sharing and the file handlers.
    pub(super) fn torrent_settings_answer(&mut self, ctx: &egui::Context) {
        if let Some(t) = &mut self.torrent_settings {
            match t.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.torrent_settings = None,
                Outcome::Done(crate::torrentdlg::TorrentChoice {
                    share,
                    assoc,
                    assoc_was,
                    catch,
                    net,
                    upload,
                    seeding,
                }) => {
                    self.torrent_settings = None;
                    // The network: the next torrent session takes it (torrent_tick).
                    net.apply(&mut self.settings);
                    // The upload limit: at once (torrent_tick sets it on the session).
                    (
                        self.settings.torrent_upload_on,
                        self.settings.torrent_upload_kb,
                    ) = upload;
                    // Seeding limits: the tick stops those over them; raised, the finished
                    // torrents now under them are shared again (when sharing stays on).
                    let s = &mut self.settings;
                    let before = s.sharing_limits();
                    s.torrent_stop_ratio_on = seeding.ratio_on;
                    s.torrent_stop_ratio = seeding.ratio;
                    s.torrent_stop_minutes_on = seeding.minutes_on;
                    s.torrent_stop_minutes = seeding.minutes;
                    if share
                        && share == self.settings.torrent_keep_sharing
                        && before != self.settings.sharing_limits()
                    {
                        self.torrent_host.set_sharing(
                            &self.rt,
                            self.session_hashes(),
                            self.complete_torrents(),
                            true,
                        );
                    }
                    if share != self.settings.torrent_keep_sharing {
                        self.settings.torrent_keep_sharing = share;
                        self.torrent_host.set_sharing(
                            &self.rt,
                            self.session_hashes(),
                            self.complete_torrents(),
                            share,
                        );
                    }
                    // Ticked now: the person asks DDM to open them (the system's way; Windows'
                    // Default apps where another app was chosen there). Unticked: what points at
                    // DDM goes, the setup's too (the window showed it ticked). Off the window's
                    // thread: the system's settings are written.
                    let rt = self.rt.clone();
                    match crate::torrentdlg::assoc_step(assoc, assoc_was) {
                        crate::torrentdlg::AssocStep::Offer => {
                            self.settings.torrent_associations = true;
                            crate::launch::blocking(&rt, || {
                                tracing::info!("torrent associations: {:?}", crate::assoc::offer());
                            });
                        }
                        crate::torrentdlg::AssocStep::Release => {
                            self.settings.torrent_associations = false;
                            crate::launch::blocking(&rt, crate::assoc::release);
                        }
                        crate::torrentdlg::AssocStep::Keep(on) => {
                            self.settings.torrent_associations = on;
                        }
                    }
                    // .torrent downloads and copied magnet links: TORRENT in Options → File
                    // types (the browsers' hosts get the change at once, `push_browser_rules`).
                    self.settings.auto_types =
                        mdm_ipc::capture::with_type(&self.settings.auto_types, "TORRENT", catch);
                    self.dirty = true;
                }
            }
        }
    }

    /// The RSS feeds' window: saved, refreshed, an article downloaded by hand.
    pub(super) fn rss_answer(&mut self, ctx: &egui::Context) {
        if let Some(w) = &mut self.rss_dlg {
            match w.show(ctx, &mut self.rss, &self.rss_busy) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.rss_dlg = None;
                    self.save_rss();
                }
                Outcome::Done(crate::rssdlg::Act::Saved) => self.save_rss(),
                Outcome::Done(crate::rssdlg::Act::Refresh(ids)) => {
                    self.save_rss();
                    let ids = if ids.is_empty() {
                        self.rss.feeds.iter().map(|f| f.id).collect()
                    } else {
                        ids
                    };
                    for id in ids {
                        self.rss_fetch(id);
                    }
                }
                // By hand: Add torrent, as for any address (a .torrent's is fetched).
                Outcome::Done(crate::rssdlg::Act::Download(link)) => {
                    let remote = url::Url::parse(&link)
                        .ok()
                        .filter(|u| matches!(u.scheme(), "http" | "https"))
                        .map(|url| crate::torrents::Remote {
                            parts: crate::app::RequestParts {
                                headers: Default::default(),
                                opts: crate::settings::own_net(),
                            },
                            url,
                        });
                    self.open_torrent_dialog_with(Some(link), remote, ctx);
                }
            }
        }
    }

    /// Add trackers, a torrent's Files, and Add torrent with the next torrent that waited
    /// for it.
    pub(super) fn torrent_answers(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.add_trackers {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.add_trackers = None,
                Outcome::Done(list) => {
                    let id = d.id;
                    self.add_trackers = None;
                    self.torrent_act(id, crate::torrents::Act::AddTrackers(list));
                }
            }
        }
        let mut torrent_files_selection = None;
        if let Some(d) = &mut self.torrent_files {
            match d.show(ctx) {
                Outcome::Open => {
                    torrent_files_selection = d.take_selection().map(|selection| (d.id, selection));
                }
                Outcome::Closed => self.torrent_files = None,
                Outcome::Done(_) => self.torrent_files = None,
            }
        }
        if let Some((id, (files, all, size))) = torrent_files_selection {
            self.choose_files(id, files, all, size);
        }
        // The next torrent handed over while Add torrent was open (#507), a frame after it
        // closed: that frame without it closes its window, and the next one opens as a window
        // of its own (opened in the same frame, the closed window would only change its
        // contents). One that goes to the debrid account opens nothing, and the one after it
        // is next.
        if self.torrent_dlg.is_none() && !self.torrent_waiting.is_empty() {
            if std::mem::take(&mut self.torrent_closed) {
                ctx.request_repaint();
            } else {
                while self.torrent_dlg.is_none()
                    && let Some((source, remote)) = self.torrent_waiting.pop_front()
                {
                    self.open_torrent_dialog_with(Some(source), remote, ctx);
                }
            }
        }
        if let Some(t) = &mut self.torrent_dlg {
            let films = self.settings.films.ask;
            let shown = t.show(
                ctx,
                &self.rt,
                &mut self.settings.films,
                &mut self.movies.later,
            );
            self.dirty |= films != self.settings.films.ask;
            let here = t.take_here();
            let closed = match shown {
                // Watch now of one the list has (watched before, or downloading): that one plays.
                Outcome::Open if here.is_some() => {
                    if let Some(id) = here.and_then(|h| self.torrent_item(&h)) {
                        self.play(id);
                    }
                    true
                }
                Outcome::Open => false,
                Outcome::Closed => true,
                Outcome::Done(add) => {
                    if self.settings.change_folder_on_last
                        && self
                            .settings
                            .keep_category_dir(add.category, &add.dir, &self.downloads)
                    {
                        self.dirty = true;
                    }
                    self.torrent_dlg = None;
                    // Watch now: played at once, without saving (player::watch).
                    if player::take_watch_now(ctx) {
                        self.watch_torrent(add, None);
                    } else {
                        self.add_torrent(add);
                    }
                    true
                }
            };
            if closed {
                self.torrent_dlg = None;
                self.torrent_closed = true;
                ctx.request_repaint();
            }
        }
    }
}
