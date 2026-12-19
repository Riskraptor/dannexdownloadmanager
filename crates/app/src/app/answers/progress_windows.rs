//! A download's own windows as it runs and once it is done, answered: the archive's password
//! and the 7-Zip notice as it is extracted, the turn-off countdown, the progress windows (each
//! one's action acted on) and Download complete, one at a time.

use super::*;

impl App {
    /// Extracting: the 7-Zip notice and an archive's password.
    pub(super) fn extract_answers(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.extracts.needs_7zip
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.extracts.needs_7zip = None;
        }
        if let Some(d) = &mut self.extracts.ask {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.extracts.answer(None),
                Outcome::Done(pw) => self.extracts.answer(pw),
            }
        }
    }

    /// When done, turn off the computer: its countdown.
    pub(super) fn turn_off_answer(&mut self, ctx: &egui::Context) {
        if let Some(t) = &mut self.turn_off {
            match t.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.turn_off = None,
                Outcome::Done(()) => {
                    t.execute();
                    self.turn_off = None;
                }
            }
        }
    }

    /// The progress windows shown (a hidden one waits in the tray), then each one's action
    /// acted on.
    pub(super) fn progress_answers(&mut self, ctx: &egui::Context) {
        let mut actions = Vec::new();
        // A progress window can be hidden in the tray only when there is one to bring it back.
        // Off-screen test copies have no tray icon: their windows are drawn as if they had one
        // (the captures and the accessibility checks see the hide button), unless the tray icon
        // is turned off (View → Tray icon).
        let tray = self.tray_available();
        let _progress = crate::framestats::span("progress windows");
        let rename_stamp = if !self.progress.is_empty() {
            self.progress_rename_guard_stamp()
        } else {
            0
        };
        for p in &mut self.progress {
            let all = self.settings.sharing();
            p.keep_sharing = self
                .items
                .iter()
                .find(|i| i.id == p.id)
                .and_then(|i| i.torrent.as_ref())
                .map_or(all.keep, |t| t.sharing(all).keep);
            if p.host.is_none() {
                p.host = Some(self.torrent_host.clone());
            }
            if p.rt.is_none() {
                p.rt = Some(self.rt.clone());
            }
            p.tray = tray;
            p.minimize_to_tray = self.settings.minimize_to_tray;
            p.main_shown = !self.hidden;
            // Hidden: not shown (its window is gone) until the tray or the list brings it back.
            if p.hidden && tray {
                continue;
            }
            p.hidden = false;
            p.speed = self.speeds.of(p.id).cloned();
            let shown = self.items.iter().find(|i| i.id == p.id);
            p.nets = shown.and_then(|i| self.nets.shown(i));
            p.connections =
                shown.and_then(|i| crate::app::networks::connections_shown(&self.settings, i));
            if let Some(item) = self.items.iter().find(|i| i.id == p.id) {
                if item.status == Status::Complete {
                    p.rename_disabled_reason = None;
                    p.rename_guard_stamp = Some(rename_stamp);
                } else if p.rename_guard_stamp != Some(rename_stamp) {
                    // Looked at off the window's thread (#743), with copies of the rows' places.
                    if p.rename_guard
                        .as_ref()
                        .is_none_or(|(s, _)| *s != rename_stamp)
                    {
                        let asked = crate::launch::Asked::default();
                        let (item, items) = (
                            item.place_copy(),
                            self.items.iter().map(Item::place_copy).collect::<Vec<_>>(),
                        );
                        let (downloads, settings, rss) = (
                            self.downloads.clone(),
                            self.settings.clone(),
                            self.rss.clone(),
                        );
                        let _ = asked.get(
                            &rename_stamp,
                            Duration::MAX,
                            Duration::ZERO,
                            Some(ctx),
                            move |_| {
                                deferred_rename_disabled_reason_with(
                                    &item, &downloads, &settings, &rss, &items,
                                )
                            },
                        );
                        p.rename_guard = Some((rename_stamp, asked));
                    }
                    if let Some(reason) = p.rename_guard.as_ref().and_then(|(s, a)| a.answer(s)) {
                        p.rename_disabled_reason = reason;
                        p.rename_guard_stamp = Some(rename_stamp);
                        p.rename_guard = None;
                    }
                }
                actions.push((p.id, p.show(ctx, item, item.snap.as_ref())));
            }
        }
        drop(_progress);
        for (id, a) in actions {
            self.progress_action(id, a);
        }
    }

    /// One progress window's action, for download `id`.
    fn progress_action(&mut self, id: u64, a: progress::Action) {
        match a {
            progress::Action::None => {}
            progress::Action::Pause => self.stop_by_hand(id),
            progress::Action::Resume => self.start(id, true),
            // Cancel, or the window's × on a running download (as IDM's): stopped, resumable;
            // a name confirmed in its Rename box is kept.
            progress::Action::Cancel => {
                let confirmed = self
                    .progress
                    .iter_mut()
                    .find(|p| p.id == id)
                    .and_then(Progress::take_confirmed_rename);
                if let Some(name) = confirmed
                    && let Some(item) = self.item(id)
                {
                    item.rename_on_complete = name;
                    self.dirty = true;
                }
                self.stop_by_hand(id);
                self.progress.retain(|p| p.id != id);
            }
            // The browser has it now (#376): its window closes, the row stays.
            progress::Action::WithBrowser => {
                self.download_with_browser(id);
                self.progress.retain(|p| p.id != id);
            }
            // A new address looked for (crate::refresh): the window stays, to show it go on.
            progress::Action::Refresh => self.refresh_address(id),
            // The Dannex Player (its window stays: the download goes on).
            progress::Action::Play => self.play(id),
            progress::Action::Keep => self.keep_watched(id, None),
            progress::Action::Rename(name) => {
                if let Some(item) = self.item(id) {
                    item.rename_on_complete = name;
                    self.dirty = true;
                }
            }
            progress::Action::Close => {
                let confirmed = self
                    .progress
                    .iter_mut()
                    .find(|p| p.id == id)
                    .and_then(Progress::take_confirmed_rename);
                if let Some(name) = confirmed
                    && let Some(item) = self.item(id)
                {
                    item.rename_on_complete = name;
                    self.dirty = true;
                }
                self.progress.retain(|p| p.id != id);
            }
            progress::Action::Hide => {
                let mut confirmed = None;
                if let Some(p) = self.progress.iter_mut().find(|p| p.id == id) {
                    confirmed = p.take_confirmed_rename();
                    p.hidden = true;
                }
                if let Some(name) = confirmed
                    && let Some(item) = self.item(id)
                {
                    item.rename_on_complete = name;
                    self.dirty = true;
                }
            }
            progress::Action::Limit(limit, remember) => {
                let mut helper = false;
                if let Some(item) = self.item(id) {
                    if let Some(l) = item.live.as_ref() {
                        l.dl.set_speed_limit(limit);
                        helper = l.dl.is_helper();
                    }
                    // Remembered, it applies again after a stop or a restart.
                    item.own_limit = if remember { limit } else { None };
                    self.dirty = true;
                }
                // A video or a gallery starts again with it (#708).
                if helper {
                    self.helper_own.insert(id, limit);
                    self.reapply_helper_limits();
                }
            }
            progress::Action::Connections(n) => self.set_connections(id, n),
            progress::Action::Network(net, on) => self.switch_network(id, &net, on),
            progress::Action::UploadLimit(limit) => {
                if let Some(item) = self.item(id)
                    && let Some(spec) = item.torrent.as_mut()
                {
                    // Kept with the torrent; a Run sets it now, a torrent sharing without
                    // one gets it at the next torrent_tick (torrent_accounts).
                    spec.upload_limit = limit;
                    if let Some(model::Job::Torrent(run)) = item.live.as_ref().map(|l| &l.dl) {
                        run.set_upload_limit(limit);
                    }
                    self.dirty = true;
                }
            }
            progress::Action::Share(share) => self.set_own_share(id, share),
            progress::Action::Choose(choice) => self.choose_files(id, choice),
        }
    }

    /// Download complete, one at a time.
    pub(super) fn complete_answer(&mut self, ctx: &egui::Context) {
        // Download complete, one box at a time at one place, as Download File Info is: many
        // downloads finishing together (a batch, a playlist) never cover the screen or fill the
        // taskbar; the next shows as one closes, and the one shown says how many wait behind it,
        // with Close all. Each keeps its own Open and Open folder.
        let waiting = self.complete.len().saturating_sub(1);
        if let Some(c) = self.complete.first_mut() {
            c.more = waiting;
            if !matches!(c.show(ctx), Outcome::Open) {
                let c = self.complete.remove(0);
                // "Don't show this again": none of the others either.
                if c.dont_show {
                    self.settings.show_complete = false;
                    self.dirty = true;
                }
                if c.dont_show || c.close_all {
                    self.complete.clear();
                }
                ctx.request_repaint();
            }
        }
    }
}
