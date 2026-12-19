//! What the main window does as it closes (`Drop`): the list saved, downloads handed back to the
//! browser, and the downloads no Download File Info answered kept in the main queue.

use super::*;

/// A download no Download File Info answered: its address, login and browser context.
pub(super) type Unseen = (url::Url, Option<(String, String)>, ipc::Command);

impl Drop for App {
    fn drop(&mut self) {
        // The browsers' hosts end now, not when the process does (the setup replaces them).
        super::browser_link::bye();
        // Let any in-flight deferred rename (a file's beside the window, #743, a torrent folder's)
        // finish and update `item.dest` before saving.
        for (id, from, rx) in std::mem::take(&mut self.renaming) {
            if let Ok(r) = rx.recv_timeout(Duration::from_secs(2)) {
                self.apply_deferred_renamed(id, &from, r, false);
            }
        }
        for (id, from, is_dir, rx) in std::mem::take(&mut self.renaming_torrents) {
            if let Ok((r, sharing_error)) = rx.recv_timeout(Duration::from_secs(2)) {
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
        self.torrent_host.shutdown(&self.rt);
        // eD2k downloads too, from their part files.
        self.ed2k_host.shutdown();
        // Torrent search's crawl stops, its DHT nodes saved for the next start.
        self.search.stop();
        // No wake for a queue DDM won't be there to start (Linux's alarm would outlive it).
        self.wake.clear();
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
        // What the saver has in hand first, then the last state, written here and now.
        self.saver.flush();
        let _ = store::save_closing(
            self.next_id,
            &self.items,
            &self.list.layout(),
            &self.settings_to_save(),
            &self.queues,
        );
    }
}

impl App {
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
