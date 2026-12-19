//! What Torrent settings → More asks for: trackers for the torrents nobody shares, and the
//! watched folder's new .torrent files; and torrents added without a window, their files looked
//! up beside it.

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
            let res = match host.session(known).await {
                Ok(t) => t
                    .metadata(&source, crate::torrentdlg::METADATA_WAIT, None)
                    .await
                    .map_err(|e| crate::errors::torrent(&e)),
                Err(e) => Err(e),
            };
            *out.lock().unwrap() = Some(res);
        });
        self.remote_torrents.push(crate::remote::Lookup {
            slot,
            category,
            queue,
            from_magnet,
            ask,
        });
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
