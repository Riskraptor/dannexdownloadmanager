//! What Torrent settings → More asks for: trackers for the torrents nobody shares, and the
//! watched folder's new .torrent files; and torrents added without a window, their files looked
//! up beside it.

use super::torrent_cmds::{TorrentChecked, torrent_preexisting};
use super::*;

impl App {
    /// A downloading torrent without a peer for a minute is given the person's own trackers and,
    /// when ticked, the published ones; never a private one (its website's rules), and each once.
    pub(super) fn help_lonely(&mut self) {
        let public = self.settings.torrent_public_trackers;
        if !public && self.settings.torrent_trackers.trim().is_empty() {
            return;
        }
        let Some(t) = self.torrent_host.get() else {
            return;
        };
        let running = self
            .items
            .iter()
            .filter(|i| i.live.is_some() && i.status == Status::Downloading)
            .filter(|i| i.torrent_check.is_none())
            .filter_map(|i| i.torrent.as_ref())
            .filter(|spec| !t.seen_private(&spec.hash))
            .map(|spec| (spec.hash.as_str(), spec.peers));
        let alone = self.lonely.look(running, Instant::now());
        if alone.is_empty() {
            return;
        }
        let mut list =
            mdm_torrent::trackers::from_list(&self.settings.torrent_trackers, usize::MAX);
        if public {
            self.tracker_list.refresh(&self.rt);
            list.extend(crate::torrents::published_trackers());
        }
        // The published list hasn't come yet: at a later tick.
        if list.is_empty() {
            return;
        }
        for hash in alone {
            let Some(id) = self.torrent_item(&hash) else {
                continue;
            };
            if self.torrent_host.busy(&hash) {
                continue;
            }
            self.lonely.helped(&hash);
            if let Some(item) = self.item(id) {
                // i18n: event log entry: a torrent found nobody to download from for a minute, so it asks the trackers of Torrent settings too ("{n} trackers added" follows)
                item.note(crate::i18n::t("Nobody shares it yet: asking more trackers"));
            }
            self.torrent_act(id, crate::torrents::Act::AddTrackers(list.clone()));
        }
    }

    /// The watched folder's new .torrent files: Add torrent opens for each in turn, or they
    /// start at once.
    pub(super) fn look_in_watched(&mut self) {
        let dir = self.settings.torrent_watch.trim();
        if !self.settings.torrent_watch_on || dir.is_empty() {
            return;
        }
        let dir = crate::dialogs::resolve_path(dir);
        let start = self.settings.torrent_watch_start;
        for (file, bytes) in self.watched.poll(&self.rt, &dir, start) {
            tracing::info!("watched folder: {} is new", file.display());
            let source = file.display().to_string();
            match bytes {
                Some(bytes) => {
                    self.look_up_quietly(
                        mdm_torrent::Source::File(bytes),
                        None,
                        None,
                        Some(source),
                    );
                }
                None => self.torrent_waiting.push_back((source, None)),
            }
        }
    }

    /// A torrent to add without a window: its files are looked up beside it, then it is added
    /// with every file (`poll_remote_torrents`). `ask`: the .torrent file Add torrent opens
    /// with instead when it can't be added so (files of its names are there, or it can't be
    /// read).
    pub(super) fn look_up_quietly(
        &mut self,
        source: mdm_torrent::Source,
        category: Option<Category>,
        queue: Option<usize>,
        ask: Option<String>,
    ) {
        let from_magnet = matches!(source, mdm_torrent::Source::Magnet(_));
        let slot: crate::remote::Slot = Default::default();
        let (out, host, known) = (
            slot.clone(),
            self.torrent_host.clone(),
            self.session_hashes(),
        );
        self.rt.spawn(async move {
            let wait = crate::torrentdlg::METADATA_WAIT;
            let res = host.metadata(known, &source, wait, None).await;
            *out.lock().unwrap() = Some(res.map_err(|(e, _)| e));
        });
        self.remote_torrents.push(crate::remote::Lookup {
            slot,
            category,
            queue,
            from_magnet,
            ask,
        });
    }

    /// The torrents a paired device sent whose files are known now: added with every file
    /// (into the category's folder), as an RSS rule adds one; never over files already there.
    pub(super) fn poll_remote_torrents(&mut self) {
        let mut ready = Vec::new();
        self.remote_torrents
            .retain_mut(|l| match l.slot.lock().unwrap().take() {
                Some(res) => {
                    ready.push((res, l.category, l.queue, l.from_magnet, l.ask.take()));
                    false
                }
                None => true,
            });
        for (res, category, queue, from_magnet, ask) in ready {
            let meta = match res {
                Ok(meta) => meta,
                Err(e) => {
                    tracing::warn!("a torrent could not be read: {e}");
                    self.torrent_waiting.extend(ask.map(|a| (a, None)));
                    continue;
                }
            };
            if self.torrent_hashes().contains(&meta.info_hash) {
                continue;
            }
            let category = category.unwrap_or_else(|| crate::torrentdlg::category_of(&meta));
            let dir = crate::model::category_folder(
                category,
                &self.downloads,
                &self.settings.category_dirs,
            );
            // Its folder is looked at beside the window (#743), then it is added
            // (`poll_torrent_checks`).
            let add = crate::torrentdlg::TorrentAdd {
                files: crate::torrentdlg::chosen_but(&self.settings.torrent_skip, &meta.files),
                meta,
                dir,
                category,
                start_now: queue.is_none(),
                from_magnet,
                in_order: false,
                queue,
                quiet: true,
            };
            let through_account = self.torrent_account().is_some();
            self.check_torrent_beside(move || {
                let there = !add.meta.existing_in(&add.dir).is_empty();
                let preexisting = !there && torrent_preexisting(&add, through_account);
                TorrentChecked::Sent {
                    add: Box::new(add),
                    there,
                    preexisting,
                    ask,
                }
            });
        }
    }

    /// Ask `check` about a torrent's folder on a thread other than the window's (#743): a
    /// sleeping hard disk, a USB drive or a network folder can take seconds to answer. The
    /// answer comes to `poll_torrent_checks`.
    pub(super) fn check_torrent_beside(
        &mut self,
        check: impl FnOnce() -> TorrentChecked + Send + 'static,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            let _ = tx.send(check());
            ctx.request_repaint();
        });
        self.torrent_checks.push(rx);
    }

    /// The torrents' folders looked at: a paired device's torrent is added now (never over
    /// files of its names already there), and a torrent added already learns whether its
    /// folder held files before, while nothing of its own has come into it.
    pub(super) fn poll_torrent_checks(&mut self) {
        let mut done = Vec::new();
        self.torrent_checks.retain(|rx| match rx.try_recv() {
            Ok(c) => {
                done.push(c);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for c in done {
            match c {
                TorrentChecked::Sent {
                    add,
                    there,
                    preexisting,
                    ask,
                } => {
                    if there {
                        tracing::warn!(
                            "{:?}: its files are already in {}",
                            add.meta.name,
                            add.dir.display()
                        );
                        self.torrent_waiting.extend(ask.map(|a| (a, None)));
                        continue;
                    }
                    // Sent twice, or added another way meanwhile.
                    if self.torrent_hashes().contains(&add.meta.info_hash) {
                        continue;
                    }
                    self.add_torrent_with(*add, Some(preexisting));
                }
                TorrentChecked::Asked { add, preexisting } => {
                    // Added another way while its folder was looked at.
                    if !self.torrent_hashes().contains(&add.meta.info_hash) {
                        self.add_torrent_with(*add, Some(preexisting));
                    }
                }
                TorrentChecked::Added { id, preexisting } => {
                    if preexisting
                        && let Some(item) = self.item(id)
                        && item.downloaded == 0
                        && item.written_files.is_none()
                    {
                        item.preexisting_folder = true;
                        self.dirty = true;
                    }
                }
                TorrentChecked::Rss {
                    add,
                    there,
                    preexisting,
                    rule,
                    feed,
                    title,
                } => {
                    let taken = super::rss_feeds::Taken { there, preexisting };
                    self.rss_checked(*add, taken, &rule, feed, &title);
                }
            }
        }
    }

    /// Torrent → Trackers…: the window with what download `id`'s .torrent has.
    pub(super) fn open_trackers(&mut self, id: u64) {
        let Some((spec, name)) = self
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| Some((i.torrent.as_ref()?, &i.file_name)))
        else {
            return;
        };
        let bytes = crate::torrents::torrent_file(&spec.hash)
            .and_then(|f| std::fs::read(f).ok())
            .unwrap_or_default();
        self.trackers_dlg = Some(crate::torrentdlg::Trackers::new(
            id,
            name,
            mdm_torrent::trackers::listed(&bytes),
            mdm_torrent::is_private(&bytes),
        ));
    }

    /// Torrent → Save .torrent file…: a copy of the one kept for it, where the person says.
    pub(super) fn save_torrent_file(&mut self, id: u64, ctx: &egui::Context) {
        let Some((from, name)) = self.items.iter().find(|i| i.id == id).and_then(|i| {
            Some((
                crate::torrents::torrent_file(&i.torrent.as_ref()?.hash)?,
                &i.file_name,
            ))
        }) else {
            return;
        };
        let kind = crate::i18n::t("Torrent files").to_owned();
        let name = format!("{}.torrent", mdm_engine::naming::sanitize(name));
        // Copied on the dialog's own thread (the place can be a slow one): only what couldn't
        // be comes back (`poll_picks`).
        winui::start_pick(ctx, "app-torrent-save", move || {
            let to = rfd::FileDialog::new()
                .add_filter(kind, &["torrent"])
                .set_file_name(name)
                .save_file()?;
            match std::fs::copy(&from, &to) {
                Ok(_) => None,
                Err(e) => {
                    tracing::warn!("{}: {e}", to.display());
                    Some(to)
                }
            }
        });
    }
}
