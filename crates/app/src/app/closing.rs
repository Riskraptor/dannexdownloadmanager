//! DDM's end (`App::finish`): everything that runs stopped where it can go on from, the list and
//! the settings saved, downloads handed back to the browser, and the downloads no Download File
//! Info answered kept in the main queue. One end for all that bring it: the window closed for good
//! (Exit, the setup, a "when done"; `Drop`), and the system ending its session (ending.rs), which
//! gives it a few seconds.

use super::*;

/// A download no Download File Info answered: its address, login and browser context.
pub(super) type Unseen = (url::Url, Option<(String, String)>, ipc::Command);

/// How long the session's end may take: Windows waits five seconds before it tells the person
/// that DDM keeps the computer from shutting down.
const SESSION_END: Duration = Duration::from_secs(4);

/// The part of it kept for writing what is left to write, whatever the stops before it took.
const FOR_WRITING: Duration = Duration::from_millis(1200);

/// How long one step of the end may take, `most` when nothing hurries it, less as its time
/// (`until`) runs out, and still a moment once it has: what answers at once is heard.
fn may_take(most: Duration, until: Option<Instant>, now: Instant) -> Duration {
    until.map_or(most, |t| {
        most.min(t.saturating_duration_since(now))
            .max(Duration::from_millis(20))
    })
}

/// The main window closes, and DDM with it: never only into the notification area, where closing
/// it by hand may send it (Options' "Keep running when closing the window").
fn leave(ctx: &egui::Context, exiting: &mut bool) {
    *exiting = true;
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

impl Drop for App {
    fn drop(&mut self) {
        self.finish(None);
    }
}

impl App {
    /// DDM quits: Exit, the setup, a "when done".
    pub(super) fn quit(&mut self, ctx: &egui::Context) {
        leave(ctx, &mut self.exiting);
    }

    /// The system ends its session (shutting down, restarting, signing out), or closes DDM to
    /// replace its files: the same end, within what the system gives it. The process ends right
    /// after (ending.rs).
    pub fn end_session(&mut self) {
        tracing::info!("the session ends: stopping the downloads and saving the list");
        self.exiting = true;
        self.finish(Some(Instant::now() + SESSION_END));
    }

    /// The notification area's icon goes: when DDM alone is closed, it would stay there until
    /// the pointer passes over it.
    #[cfg(windows)]
    pub fn take_down_tray(&mut self) {
        self.tray = None;
    }

    /// DDM's end, once, whoever asks: `until` when the system gives it only so long.
    fn finish(&mut self, until: Option<Instant>) {
        if std::mem::replace(&mut self.desk.ended, true) {
            return;
        }
        // What is asked of the system and of other threads is waited for this long at most.
        let stops = until.and_then(|t| t.checked_sub(FOR_WRITING));
        let within = |most: Duration| may_take(most, stops, Instant::now());
        // The browsers' hosts end now, not when the process does (the setup replaces them).
        super::browser_link::bye();
        // The list as it is, before anything that takes a while: the system may not wait.
        if until.is_some() {
            self.save_here();
        }
        // Every download stops where it is and writes down what it has: the next start goes on
        // from there (the process's end left out what came since the last look, 2 s of it). The
        // torrents' and eD2k's hosts stop theirs, below.
        for l in self.items.iter().filter_map(|i| i.live.as_ref()) {
            use model::Job;
            match &l.dl {
                Job::File(_) | Job::Video { .. } | Job::Gallery { .. } | Job::Zip(_) => {
                    l.dl.cancel();
                }
                Job::Torrent(_) | Job::Remote(_) | Job::Ed2k(_) => {}
            }
        }
        // Let any in-flight deferred rename (a file's beside the window, #743, a torrent folder's)
        // finish and update `item.dest` before saving.
        for (id, from, rx) in std::mem::take(&mut self.renaming) {
            if let Ok(r) = rx.recv_timeout(within(Duration::from_secs(2))) {
                self.apply_deferred_renamed(id, &from, r, false);
            }
        }
        for (id, from, is_dir, rx) in std::mem::take(&mut self.renaming_torrents) {
            if let Ok((r, sharing_error)) = rx.recv_timeout(within(Duration::from_secs(2))) {
                self.apply_finished_torrent_rename(id, &from, is_dir, r, sharing_error, false);
            }
        }
        // An archive being extracted stops; its staging folder goes with it.
        self.extracts.stop();
        // A conversion or a copy stops; its temporary file goes with it.
        self.after.jobs.stop_all();
        // A player streaming from DDM closes with it (its stream is gone).
        player::shutdown();
        // Torrents stop with their pieces saved, so the next start goes on from them.
        self.torrent_host
            .shutdown(&self.rt, within(Duration::from_secs(5)));
        // eD2k downloads too, from their part files.
        self.ed2k_host.shutdown();
        // Torrent search's crawl stops, its DHT nodes saved for the next start.
        self.search.stop();
        // No wake for a queue DDM won't be there to start (Linux's alarm would outlive it).
        self.wake.clear();
        self.downloads_stopped(within(Duration::from_secs(1)));
        self.keep_unseen();
        // The feeds as last handed to their saver; the statistics as they are; the site
        // grabber's projects (a grab under way stopped, to continue at the next start).
        self.rss_saver.flush();
        self.subs.flush();
        self.lists.flush();
        self.stats.flush();
        if let Some(s) = &mut self.net.store {
            s.flush();
        }
        self.grab_exit();
        self.save_here();
    }

    /// The list and the settings written here and now: what the saver has in hand first, then
    /// the last state.
    fn save_here(&mut self) {
        self.saver.flush();
        self.note_stopped_by_hand();
        let _ = store::save_closing(
            self.next_id,
            &self.items,
            &self.list.layout(),
            &self.settings_to_save(),
            &self.queues,
        );
    }

    /// Wait until the engine's downloads have stopped and written down what they have, `within`
    /// at most (a disk slow to take it: the state of 2 s ago is there).
    fn downloads_stopped(&self, within: Duration) {
        use mdm_engine::download::State;
        let until = Instant::now() + within;
        let stopping = |i: &Item| {
            i.live.as_ref().is_some_and(|l| {
                matches!(l.dl, model::Job::File(_))
                    && !matches!(
                        l.dl.snapshot().state,
                        State::Done | State::Failed | State::Cancelled
                    )
            })
        };
        while self.items.iter().any(stopping) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Quitting: downloads the browser handed over that never got their Download File Info
    /// (waiting their turn, or arriving at the last moment) go to the main queue as Download
    /// Later, not lost (the browser gave its own copy up). Commands after this get "gone".
    pub(super) fn keep_unseen(&mut self) {
        let mut unseen: Vec<Unseen> = self
            .file_info_waiting
            .drain(..)
            .map(|(new, context, _)| (new.url, new.login, context))
            .collect();
        // The ones Download File Info windows show, unanswered (an early download is in the
        // list already), first.
        let shown: Vec<Unseen> = std::mem::take(&mut self.file_infos)
            .into_iter()
            .filter(|fi| fi.early.is_none())
            .map(|fi| (fi.url, fi.login, fi.context))
            .collect();
        unseen.splice(0..0, shown);
        while let Ok(mut inc) = self.commands.try_recv() {
            super::incoming::name_by_title(&mut inc.cmd);
            if inc.reply.is_none()
                && let Some(url) = inc
                    .cmd
                    .url
                    .as_deref()
                    .and_then(|u| url::Url::parse(u.trim()).ok())
                    .filter(mdm_engine::supported)
            {
                unseen.push((url, None, inc.cmd));
            }
        }
        for (url, login, context) in unseen {
            let guessed = context.name.is_none();
            let name = context
                .name
                .clone()
                .unwrap_or_else(|| mdm_engine::naming::file_name(None, &url));
            let name = mdm_engine::naming::sanitize(&name);
            let from = [context.referer.as_deref(), Some(url.as_str())];
            let category = Category::of_download(&name, &from);
            let dir = self.settings.category_dir(category, &self.downloads);
            let dest = mdm_engine::naming::destination(&dir, &name);
            let size = context.size;
            let id = self.push_item(
                url,
                dest,
                category,
                String::new(),
                size,
                login,
                context,
                crate::i18n::mark("from the browser"),
            );
            self.name_guessed(id, guessed);
            self.queues[0].items.push(id);
        }
        // The channel's receiver goes with it: later commands are answered "gone".
        self.commands = std::sync::mpsc::channel().1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Exit when done" closes DDM for good, with closing the window set up to keep it in the
    /// notification area too: the window was only hidden (`exiting` was never said).
    #[test]
    fn quitting_is_never_taken_for_closing_the_window() {
        let ctx = egui::Context::default();
        let mut exiting = false;
        let mut out = ctx.run_ui(Default::default(), |ui| leave(ui.ctx(), &mut exiting));
        out.textures_delta.clear();
        assert!(
            exiting,
            "the tray's rule (tray_icon.rs) leaves this close alone"
        );
        let asked = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(asked.contains(&egui::ViewportCommand::Close), "{asked:?}");
    }

    /// At the session's end each step gets what is left of the time, and the writing after
    /// them its own.
    #[test]
    fn each_step_of_the_end_has_its_time() {
        let now = Instant::now();
        let secs = Duration::from_secs;
        assert_eq!(may_take(secs(5), None, now), secs(5));
        let until = now + SESSION_END - FOR_WRITING;
        assert_eq!(may_take(secs(2), Some(until), now), secs(2));
        assert_eq!(
            may_take(secs(5), Some(until), now),
            SESSION_END - FOR_WRITING
        );
        let late = until + secs(3);
        assert_eq!(
            may_take(secs(2), Some(until), late),
            Duration::from_millis(20)
        );
    }
}
