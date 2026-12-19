//! What Torrent settings → More asks for: trackers for the torrents nobody shares, and the
//! watched folder's new .torrent files; and torrents added without a window, their files looked
//! up beside it.

use mdm_ipc::phone::{PostLook, PostReason, PostState};

use super::torrent_cmds::{TorrentChecked, torrent_preexisting};
use super::*;

/// What the paired device that sent a torrent hears under the id `look`: it is in the list
/// (`came`: whether it started, else it waits in a queue), or why it isn't.
fn torrent_look(look: String, name: Option<&str>, came: Result<bool, PostReason>) -> PostLook {
    PostLook {
        look,
        state: came.map_or_else(PostReason::state, |_| PostState::Found),
        items: u32::from(came.is_ok()),
        started: came.unwrap_or(false),
        title: name.map(str::to_owned),
        reason: came.err(),
        ..Default::default()
    }
}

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
                    let bytes = mdm_torrent::Source::File(bytes);
                    let how = crate::remote::How {
                        ask: Some((source, None)),
                        ..Default::default()
                    };
                    self.look_up_quietly(crate::torrentdlg::Sought::Here(bytes), how);
                }
                None => self.torrent_waiting.push_back((source, None)),
            }
        }
    }

    /// The .torrent files chosen together (Tasks → Open torrent file): Add torrent opens for the
    /// first, "Do the same" ticked for the rest.
    pub(super) fn open_torrent_files_chosen(&mut self, files: Vec<PathBuf>, ctx: &egui::Context) {
        let mut files = files.into_iter().map(|f| f.display().to_string());
        let Some(first) = files.next() else { return };
        self.open_torrent_dialog(Some(first), ctx);
        let before = self.torrent_waiting.len();
        self.torrent_waiting.extend(files.map(|f| (f, None)));
        if self.torrent_waiting.len() > before
            && let Some(d) = &mut self.torrent_dlg
        {
            d.same_for_the_others();
        }
    }

    /// The torrents that waited for Add torrent, added as the one it was just asked about.
    pub(super) fn add_the_others(&mut self, like: crate::remote::Like) {
        for (source, remote) in std::mem::take(&mut self.torrent_waiting) {
            let sought = crate::torrentdlg::Sought::of(&source, remote.as_ref());
            let how = crate::remote::How {
                ask: Some((source, remote)),
                like: Some(like.clone()),
                ..Default::default()
            };
            self.look_up_quietly(sought, how);
        }
    }

    /// A torrent to add without a window: its files are looked up beside it, then it is added
    /// with every file (`poll_remote_torrents`). Add torrent opens with `how.ask` instead when it
    /// can't be added so (files of its names are there, or it can't be read).
    pub(super) fn look_up_quietly(
        &mut self,
        sought: crate::torrentdlg::Sought,
        how: crate::remote::How,
    ) {
        /// So many at once: hundreds may be chosen together, and a magnet link asks the swarm.
        static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(8);
        let from_magnet = sought.is_magnet();
        let slot: crate::remote::Slot = Default::default();
        let (out, host, known) = (
            slot.clone(),
            self.torrent_host.clone(),
            self.session_hashes(),
        );
        self.rt.spawn(async move {
            let _turn = TURNS.acquire().await;
            let wait = crate::torrentdlg::METADATA_WAIT;
            let res = match sought.read().await {
                Ok(source) => host.metadata(known, &source, wait, None).await,
                Err(e) => Err((e, false)),
            };
            *out.lock().unwrap() = Some(res);
        });
        self.remote_torrents.push(crate::remote::Lookup {
            slot,
            from_magnet,
            how,
        });
    }

    /// Tells the paired device that sent a torrent what came of it ([`torrent_look`]); nobody
    /// follows one without `look`.
    fn tell_sender(
        &self,
        look: Option<String>,
        name: Option<&str>,
        came: Result<bool, PostReason>,
    ) {
        if let (Some(remote), Some(look)) = (&self.remote, look) {
            remote.post_looked(torrent_look(look, name, came));
        }
    }

    /// The torrents looked up without a window whose files are known now: added with every file
    /// (into the category's folder, or that of the answer they follow), as an RSS rule adds one;
    /// never over files already there.
    pub(super) fn poll_remote_torrents(&mut self) {
        let mut ready = Vec::new();
        self.remote_torrents
            .retain_mut(|l| match l.slot.lock().unwrap().take() {
                Some(res) => {
                    ready.push((res, l.from_magnet, std::mem::take(&mut l.how)));
                    false
                }
                None => true,
            });
        for (res, from_magnet, how) in ready {
            let crate::remote::How {
                category,
                queue,
                ask,
                like,
                look,
            } = how;
            let meta = match res {
                Ok(meta) => meta,
                Err((e, late)) => {
                    tracing::warn!("a torrent could not be read: {e}");
                    self.torrent_waiting.extend(ask);
                    let why = if late {
                        PostReason::Timeout
                    } else {
                        PostReason::Error
                    };
                    self.tell_sender(look, None, Err(why));
                    continue;
                }
            };
            // The list has it: the trackers this copy names are given to it, as Add torrent does.
            if let Some(id) = self.torrent_item(&meta.info_hash) {
                let fresh = crate::torrents::new_trackers(&meta);
                if like.is_some() && !fresh.is_empty() {
                    self.torrent_act(id, crate::torrents::Act::AddTrackers(fresh));
                }
                let runs = self.item(id).is_some_and(|i| i.live.is_some());
                self.tell_sender(look, Some(&meta.name), Ok(runs));
                continue;
            }
            let category = category.unwrap_or_else(|| crate::torrentdlg::category_of(&meta));
            let like = like.unwrap_or_else(|| crate::remote::Like {
                dir: crate::model::category_folder(
                    category,
                    &self.downloads,
                    &self.settings.category_dirs,
                ),
                start_now: queue.is_none(),
                in_order: false,
            });
            // Its folder is looked at beside the window (#743), then it is added
            // (`poll_torrent_checks`).
            let add = crate::torrentdlg::TorrentAdd {
                files: crate::torrentdlg::chosen_but(&self.settings.torrent_skip, &meta.files),
                meta,
                dir: like.dir,
                category,
                start_now: like.start_now,
                from_magnet,
                in_order: like.in_order,
                queue,
                quiet: true,
                name: None,
            };
            let through_account = self.torrent_account().is_some();
            self.check_torrent_beside(move || {
                let there = !add.meta.existing_in(&add.dir).is_empty();
                let preexisting = !there && torrent_preexisting(&add, through_account);
                TorrentChecked::Sent {
                    add: Box::new(add),
                    there,
                    preexisting,
                    ask: ask.map(Box::new),
                    look,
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
                    look,
                } => {
                    let name = Some(add.meta.name.as_str());
                    if there {
                        tracing::warn!(
                            "{:?}: its files are already in {}",
                            add.meta.name,
                            add.dir.display()
                        );
                        self.torrent_waiting.extend(ask.map(|a| *a));
                        self.tell_sender(look, name, Err(PostReason::Exists));
                        continue;
                    }
                    self.tell_sender(look, name, Ok(add.start_now));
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
        let bytes = crate::torrents::read_torrent(&spec.hash).unwrap_or_default();
        self.trackers_dlg = Some(crate::torrentdlg::Trackers::new(
            id,
            name,
            mdm_torrent::trackers::listed(&bytes),
            mdm_torrent::is_private(&bytes),
        ));
    }

    /// Torrent → Save .torrent file…: a copy of the one kept for it, where the person says.
    pub(super) fn save_torrent_file(&mut self, id: u64, ctx: &egui::Context) {
        let Some((hash, name)) = self
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| Some((i.torrent.as_ref()?.hash.clone(), &i.file_name)))
        else {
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
            let kept = crate::torrents::read_torrent(&hash)
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound));
            match kept.and_then(|bytes| std::fs::write(&to, bytes)) {
                Ok(()) => None,
                Err(e) => {
                    tracing::warn!("{}: {e}", to.display());
                    Some(to)
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone hears that its torrent is in the list, or why it isn't: nobody answered a magnet
    /// link, its files are there already, it can't be read.
    #[test]
    fn what_a_phone_hears_of_its_torrent() {
        let told = |came| torrent_look("ab12".into(), Some("Big Buck Bunny"), came);
        let added = told(Ok(true));
        assert_eq!((&*added.look, added.state), ("ab12", PostState::Found));
        assert_eq!((added.items, added.started, added.reason), (1, true, None));
        assert_eq!(added.title.as_deref(), Some("Big Buck Bunny"));
        assert!(!added.more, "nothing more is said of it");
        assert!(!told(Ok(false)).started, "it waits in a queue");
        for (why, state) in [
            (PostReason::Timeout, PostState::Failed),
            (PostReason::Error, PostState::Failed),
            (PostReason::Exists, PostState::Nothing),
        ] {
            let not = told(Err(why));
            assert_eq!((not.state, not.reason), (state, Some(why)));
            assert_eq!((not.items, not.started), (0, false));
        }
    }
}
