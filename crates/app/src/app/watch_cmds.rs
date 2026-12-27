//! Watch now's side of the main window (`player::watch`): a torrent played without saving it.
//! Into its hidden folder as it starts; saved (moved to the usual folder) when the person says
//! so; else it waits there for the next time, and is cleared away when it is finished, old, or
//! in the way (`player::cache` decides, [`App::tidy_watched`] does it).

use super::*;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use super::player_cmds::player_side;
use crate::app::player::cache::{self, After};
use crate::app::player::watch::{self, Left};

/// How often what waits is looked over.
const TIDY: Duration = Duration::from_secs(60);

impl App {
    /// Add torrent → Watch now: the torrent goes into a hidden temporary folder beside the usual
    /// one (`player::watch`), downloads its files in order, and plays at once (its first episode,
    /// or its main file). `film`: the Movies page's film it is. Its folder is made beside the
    /// window (a sleeping or network drive takes its time); `watch_prepared` goes on from there.
    ///
    /// With "Save everything I watch" it is an ordinary download from the start, in the usual
    /// folder, played while it comes.
    pub(super) fn watch_torrent(&mut self, add: crate::torrentdlg::TorrentAdd, film: Option<u64>) {
        let hash = add.meta.info_hash.clone();
        let usual = add.dir.clone();
        if self.settings.watch.after == After::Saved {
            let id = self.add_torrent_here(add.into_watched(usual), None);
            self.play_when_there(id);
            return;
        }
        let folder = watch::folder_for(&usual, &hash);
        let title = add.meta.name.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            let made = std::fs::create_dir_all(&folder).map_err(|e| e.to_string());
            if made.is_ok() {
                // Hidden in Explorer too (elsewhere its dot hides it).
                #[cfg(windows)]
                crate::win32::hide_folder(&usual.join(watch::FOLDER));
                watch::add(watch::Watched {
                    hash,
                    folder: folder.clone(),
                    usual,
                    kept: false,
                    title,
                    film,
                    left: 0,
                    size: 0,
                    how: Left::default(),
                });
            }
            let _ = tx.send(player_side::Prepared {
                add: add.into_watched(folder),
                made,
            });
            ctx.request_repaint();
        });
        self.players.prepared.push(rx);
    }

    /// Watch now's folder is there: the torrent downloads into it, and plays.
    pub(super) fn watch_prepared(&mut self, p: player_side::Prepared) {
        if let Err(e) = p.made {
            self.notice = Some((
                crate::i18n::mark("Add torrent"),
                crate::i18n::fmt(
                    // i18n: message when Watch now can't make its temporary folder, with the reason
                    crate::i18n::t("The torrent couldn't be watched: {error}"),
                    &[("error", &e)],
                ),
            ));
            return;
        }
        let id = self.add_torrent_here(p.add, Some(false));
        if let Some(item) = self.item(id) {
            // i18n: event log entry: the torrent was opened with Watch now: it plays at once, and is kept only for a while unless the person saves it
            item.note(crate::i18n::t("Watching, not saved"));
        }
        self.play_when_there(id);
    }

    /// Download `id` plays once the session has its files (`player_tick`).
    fn play_when_there(&mut self, id: u64) {
        self.players.waiting.push(player_side::Waiting {
            id,
            picked: None,
            since: Instant::now(),
        });
    }

    /// Save (the player's, the progress window's, the right-click menu's, K): a torrent watched
    /// without saving becomes a normal download, moved to the usual folder once its player
    /// closes: to `folder`, or the usual one.
    pub(super) fn keep_watched(&mut self, id: u64, folder: Option<std::path::PathBuf>) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        if !watch::keep(&hash, folder) {
            return;
        }
        if let Some(item) = self.item(id) {
            // i18n: event log entry: a torrent watched without saving was saved by the person: it becomes a normal download in the usual folder
            item.note(crate::i18n::t("Saved"));
        }
        self.dirty = true;
        player::kept(id);
        // No player for it any more (its window was closed meanwhile): moved now.
        if !player::playing(id) {
            self.finish_watch(id, Left::default());
        }
    }

    /// A torrent watched without saving, its player closed, left as `how` says. Saved, it moves to
    /// the usual folder. Not, it waits for the next time when something of it was watched (now,
    /// or an earlier time); else it goes with its files. It stops first (`player_tick` waits for
    /// that before it moves or goes).
    pub(super) fn finish_watch(&mut self, id: u64, how: Left) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        let Some(w) = watch::get(&hash) else {
            return;
        };
        if self.moved_out(id, &w) {
            return;
        }
        // Once (a player's end and K can both ask).
        if self.players.finishing.contains(&id) {
            return;
        }
        if w.kept {
            self.players.finishing.insert(id);
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.stop_by_hand(id);
            }
            let resume = self.item(id).is_some_and(|i| i.status != Status::Complete);
            self.players.keeping.push((id, resume));
        } else if self.settings.watch.after != After::Goes && (how.begun() || w.how.begun()) {
            // It didn't come to play this time: it is where it was.
            let how = if how.begun() { how } else { w.how.clone() };
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.stop_by_hand(id);
            }
            if how.seen {
                self.movies.later.remove(&later_of(&w, String::new()));
            }
            let size = self.item(id).map_or(0, |i| i.downloaded);
            watch::left(&hash, how, size, crate::library::unix_now());
            // What waits is looked over again, this one too.
            self.players.tidied = None;
            self.dirty = true;
        } else {
            self.drop_watched(id);
        }
    }

    /// A torrent watched without saving goes, with its files, once it has stopped.
    pub(super) fn drop_watched(&mut self, id: u64) {
        if !self.players.finishing.insert(id) {
            return;
        }
        if self.item(id).is_some_and(|i| i.live.is_some()) {
            self.stop_by_hand(id);
        }
        self.players.removing.push(id);
    }

    /// Whether the person took `w` out of its temporary folder (Move/Rename): it is theirs now,
    /// an ordinary download that nothing here moves or clears away.
    fn moved_out(&mut self, id: u64, w: &watch::Watched) -> bool {
        if self.item(id).is_none_or(|i| i.dest.starts_with(&w.folder)) {
            return false;
        }
        watch::forget(&w.hash);
        self.players.finishing.remove(&id);
        let left = w.folder.clone();
        crate::launch::blocking(&self.rt, move || watch::remove_folder(&left));
        true
    }

    /// The download of torrent `hash`.
    pub(super) fn torrent_item(&self, hash: &str) -> Option<u64> {
        self.items
            .iter()
            .find(|i| {
                i.torrent
                    .as_ref()
                    .is_some_and(|t| t.hash.eq_ignore_ascii_case(hash))
            })
            .map(|i| i.id)
    }

    /// A torrent watched without saving goes: off the list with its files, then its temporary
    /// folder (whatever is left in it).
    pub(super) fn remove_watched(&mut self, id: u64) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        // What it names is asked again: the person may have moved it while it stopped.
        let Some(w) = watch::get(&hash) else {
            self.players.finishing.remove(&id);
            return;
        };
        if self.moved_out(id, &w) {
            return;
        }
        self.players.finishing.remove(&id);
        tracing::info!("player: a torrent watched without saving goes, with its files");
        self.remove_downloads(&[id], true);
        watch::forget(&hash);
        // After the session has let go of its files (it removes them on its own thread).
        crate::launch::blocking(&self.rt, move || {
            std::thread::sleep(Duration::from_millis(500));
            watch::remove_folder(&w.folder);
        });
    }

    /// A kept torrent goes to the usual folder: out of the session (its pieces kept), its file or
    /// folder renamed there (the same drive), back in the session at its new place. Beside the
    /// window; `kept_moved` takes the answer.
    pub(super) fn move_kept(&mut self, id: u64, resume: bool) {
        let Some(item) = self.item(id) else { return };
        let Some(spec) = item.torrent.clone() else {
            return;
        };
        let Some(w) = watch::get(&spec.hash) else {
            return;
        };
        let from = item.dest.clone();
        let session = self.torrent_host.get();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ui_ctx.clone();
        self.rt.spawn(async move {
            let res = player_side::move_kept(session, &spec, &w, &from).await;
            let _ = tx.send(player_side::Moved {
                id,
                hash: spec.hash.clone(),
                resume,
                res,
            });
            ctx.request_repaint();
        });
        self.players.moves.push(rx);
    }

    /// A kept torrent's move done: the row names its new place, and it goes on downloading.
    pub(super) fn kept_moved(&mut self, done: player_side::Moved) {
        watch::forget(&done.hash);
        self.players.finishing.remove(&done.id);
        let Some(item) = self.item(done.id) else {
            return;
        };
        match done.res {
            Ok((dest, folder, temp)) => {
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: a kept torrent (watched without saving first) was moved to its folder; {folder} is where it is now
                    crate::i18n::t("Moved to {folder}"),
                    &[("folder", &crate::i18n::ltr(&dest.display().to_string()))],
                ));
                let old = item.dest.clone();
                if let Some(files) = item.written_files.as_mut() {
                    for p in files {
                        if let Ok(rel) = p.strip_prefix(&old) {
                            *p = dest.join(rel);
                        }
                    }
                }
                item.dest = dest;
                if let Some(spec) = item.torrent.as_mut() {
                    spec.folder = folder;
                }
                crate::launch::blocking(&self.rt, move || watch::remove_folder(&temp));
            }
            Err(why) => {
                tracing::warn!("player: a kept torrent stays in its temporary folder: {why}");
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: a kept torrent couldn't be moved to its folder and stays where it downloaded, with the reason
                    crate::i18n::t("Couldn't move it: {error}"),
                    &[("error", &why)],
                ));
                // Saved by the person, and not where they chose: said, with where it is.
                let at = item
                    .dest
                    .parent()
                    .unwrap_or(&item.dest)
                    .display()
                    .to_string();
                self.notice = Some((
                    crate::i18n::mark("Dannex Player"),
                    crate::i18n::fmt(
                        // i18n: message when a film saved from the Dannex Player couldn't be moved to the folder chosen, with the reason; {folder} is where it stays
                        crate::i18n::t("It couldn't be moved: {error}\n\nIt is still in {folder}"),
                        &[("error", &why), ("folder", &crate::i18n::ltr(&at))],
                    ),
                ));
            }
        }
        self.dirty = true;
        if done.resume && self.item(done.id).is_some_and(|i| i.can_start()) {
            self.start(done.id, false);
        }
    }

    /// At start: what an earlier run left of Watch now. Saved ones that hadn't moved yet do now.
    /// One whose player was open when DDM closed (or crashed) counts as left now, where it is
    /// remembered to be; nothing of it seen, it goes. The rest wait on.
    pub(super) fn clean_watched(&mut self) {
        let all = watch::all();
        if all.is_empty() {
            return;
        }
        let memory = player::memory::folder()
            .map(|d| player::memory::Memory::load(&d))
            .unwrap_or_default();
        for w in all {
            // Without its download: `tidy_watched` clears it away.
            let Some(id) = self.torrent_item(&w.hash) else {
                continue;
            };
            if w.kept || w.left == 0 {
                self.finish_watch(id, cache::left_unheard(&memory, &w.hash));
            } else if self.item(id).is_some_and(|i| i.live.is_some()) {
                // It started again with DDM.
                self.stop_by_hand(id);
            }
        }
    }

    /// At every tick, each minute: what waits and shouldn't any more is cleared away. The room
    /// the drives have is asked beside the window.
    pub(super) fn tidy_watched(&mut self) {
        if let Some(rx) = &self.players.free {
            match rx.try_recv() {
                Ok(free) => {
                    self.players.free = None;
                    self.clear_watched(&free);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.players.free = None,
            }
            return;
        }
        let due = self.players.tidied.is_none_or(|t| t.elapsed() >= TIDY);
        // One being made ready has no download yet.
        if !due || !self.players.prepared.is_empty() {
            return;
        }
        self.players.tidied = Some(Instant::now());
        let beside: BTreeSet<PathBuf> = watch::all().into_iter().map(|w| w.usual).collect();
        if beside.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            let free: HashMap<PathBuf, u64> = beside
                .into_iter()
                .filter_map(|d| mdm_engine::disk::volume_of(&d).map(|v| (d, v.free)))
                .collect();
            let _ = tx.send(free);
            ctx.request_repaint();
        });
        self.players.free = Some(rx);
    }

    fn clear_watched(&mut self, free: &HashMap<PathBuf, u64>) {
        let all = watch::all();
        let mut waits = Vec::new();
        for w in &all {
            let Some(id) = self.torrent_item(&w.hash) else {
                // Taken off the list by the person: its hidden files have nobody any more. One
                // being saved is moving, and one just asked for has no download yet.
                if !w.kept && self.players.prepared.is_empty() {
                    watch::forget(&w.hash);
                    let folder = w.folder.clone();
                    crate::launch::blocking(&self.rt, move || watch::remove_folder(&folder));
                }
                continue;
            };
            if self.moved_out(id, w) {
                continue;
            }
            let busy = w.kept
                || w.left == 0
                || player::playing(id)
                || player::starting(id)
                || self.players.finishing.contains(&id)
                || self.players.waiting.iter().any(|x| x.id == id)
                || self.item(id).is_some_and(|i| i.live.is_some());
            waits.push(cache::Waits {
                hash: w.hash.clone(),
                size: w.size,
                left: w.left,
                seen: w.how.seen,
                beside: w.usual.clone(),
                busy,
            });
        }
        let now = crate::library::unix_now();
        for hash in cache::going(&waits, &self.settings.watch, now, free) {
            let (Some(id), Some(w)) = (
                self.torrent_item(&hash),
                all.iter().find(|w| w.hash == hash),
            ) else {
                continue;
            };
            // Not finished: it is still there to watch, its place remembered, only its data goes.
            if !w.how.seen && self.settings.watch.after != After::Goes {
                let link = crate::torrents::magnet_of(&hash)
                    .or_else(|| self.item(id).map(|i| i.url.to_string()));
                if let Some(link) = link {
                    tracing::info!("player: an unfinished film makes room; it is in Watch later");
                    let private =
                        crate::torrents::read_torrent(&hash).map(|b| mdm_torrent::is_private(&b));
                    self.movies.later.add(crate::movies::Entry {
                        what: later_of(w, link),
                        title: w.title.clone(),
                        year: None,
                        added: now,
                        private,
                    });
                }
            }
            self.drop_watched(id);
        }
    }
}

/// `w` as Watch later knows it: its film, else the torrent itself (`link`).
fn later_of(w: &watch::Watched, link: String) -> crate::movies::What {
    match w.film {
        Some(id) => crate::movies::What::Film {
            id,
            kind: mdm_films::Kind::Film,
        },
        None => crate::movies::What::Torrent {
            hash: w.hash.clone(),
            link,
        },
    }
}
