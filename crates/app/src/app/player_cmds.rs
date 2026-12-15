//! The Dannex Player's side of the main window (`player`): Play for a torrent (streamed while
//! it downloads, starting it if it waits) or a finished file, the file a player moves to chosen,
//! Add torrent's Watch now and its Keep it, and Watch now's endings (removed with its files, or
//! moved to the usual folder), cleaned up at start after a crash.

use super::*;

impl App {
    /// Play (the list's right-click menu, its first item; a torrent's progress window): the
    /// download in the Dannex Player (`player`). A torrent the session has is streamed from it,
    /// every playable file in its order, starting where it was left (or at its first episode, its
    /// main file); a stopped one starts first. A finished file plays from the disk.
    pub(super) fn play(&mut self, id: u64) {
        self.play_picked(id, None, false);
    }

    /// [`Self::play`] from torrent file `picked`; `watch`: a torrent watched without saving it
    /// (Watch now).
    pub(super) fn play_picked(&mut self, id: u64, picked: Option<usize>, watch: bool) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let (status, live, label) = (item.status, item.live.is_some(), item.file_name.clone());
        // Through a debrid service, still downloading (#44): it starts if it waits, and plays
        // once the service has its files.
        if item.remote.is_some() && status != Status::Complete {
            if !live && self.item(id).is_some_and(|i| i.can_start()) {
                self.start(id, false);
            }
            if !self.play_remote(id, picked) {
                self.players.waiting.push(player_side::Waiting {
                    id,
                    picked,
                    watch,
                    since: Instant::now(),
                });
            }
            return;
        }
        let Some(spec) = item.torrent.clone() else {
            if status == Status::Complete {
                self.play_file(id, item.dest.clone(), label);
            }
            return;
        };
        let in_session = self
            .torrent_host
            .get()
            .is_some_and(|t| t.seen(&spec.hash).is_some());
        if status == Status::Complete && !in_session {
            self.play_finished_torrent(id, spec, label, picked);
            return;
        }
        // Not running (stopped, waiting in a queue, paused in the session): it starts, and plays
        // once the session has it. A finished one plays from its pieces as they are.
        if !live && status != Status::Complete && self.item(id).is_some_and(|i| i.can_start()) {
            self.start(id, false);
        }
        if !self.play_stream(id, picked, watch) {
            self.players.waiting.push(player_side::Waiting {
                id,
                picked,
                watch,
                since: Instant::now(),
            });
        }
    }

    /// Stream torrent `id` into the player; false while the session doesn't have its files yet
    /// (it is waited for, `player_tick`).
    fn play_stream(&mut self, id: u64, picked: Option<usize>, watch: bool) -> bool {
        if self.items.iter().any(|i| i.id == id && i.remote.is_some()) {
            return self.play_remote(id, picked);
        }
        let Some((spec, label)) = self
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| i.torrent.clone().map(|s| (s, i.file_name.clone())))
        else {
            return true;
        };
        let Some(t) = self.torrent_host.get() else {
            return false;
        };
        let Some((files, chosen, _)) = t.seen_files(&spec.hash) else {
            return false;
        };
        let mut entries = player::torrent_entries(&spec.hash, &files, &player::From::Torrent);
        // Subtitles Find subtitles saved beside its videos.
        crate::subfind::add_saved(&mut entries, &spec.folder, &files);
        // The files the person unticked stay out of the playlist, unless picked (then chosen),
        // or unless none of those ticked plays.
        if let Some(chosen) = chosen.as_deref() {
            let ticked: Vec<player::Entry> = entries
                .iter()
                .filter(|e| {
                    matches!(e.from, player::From::Torrent(i) if chosen.contains(&i) || picked == Some(i))
                })
                .cloned()
                .collect();
            if !ticked.is_empty() {
                entries = ticked;
            }
        }
        if entries.is_empty() {
            self.notice = Some((
                crate::i18n::mark("Dannex Player"),
                // i18n: message when Play finds no video or sound file in the torrent
                crate::i18n::t("Nothing to play in it.").to_owned(),
            ));
            return true;
        }
        let memory = player::memory::folder()
            .map(|d| player::memory::Memory::load(&d))
            .unwrap_or_default();
        let start = player::pick_start(&entries, &files, chosen.as_deref(), picked, &memory);
        // A player reads each file from its start, and its end first (a video's index is often
        // there): those pieces come first, besides what the player reads now.
        if let Err(e) = t.set_order(
            &spec.hash,
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: true,
            },
        ) {
            tracing::warn!(torrent = %label, "player: the pieces' order couldn't change: {e}");
        }
        // The file it starts at and every subtitle file of the playlist, ticked first.
        let mut ticked: Vec<usize> = entries
            .iter()
            .flat_map(|e| e.subs.iter())
            .filter_map(|s| match s.from {
                player::From::Torrent(i) => Some(i),
                player::From::Disk(_) | player::From::Remote(_) => None,
            })
            .collect();
        if let player::From::Torrent(index) = entries[start].from {
            ticked.push(index);
        }
        self.choose_all_for_player(id, &ticked);
        let plan = player::Plan {
            item: id,
            label,
            start,
            torrent: Some(player::Streamed {
                torrents: t.clone(),
                hash: spec.hash.clone(),
                names: files
                    .iter()
                    .map(|f| {
                        let name = f.path.file_name().map_or_else(
                            || f.path.display().to_string(),
                            |n| n.to_string_lossy().into_owned(),
                        );
                        (name, f.padding)
                    })
                    .collect(),
                sizes: files.iter().map(|f| f.size).collect(),
            }),
            entries,
            remote: None,
            watch,
        };
        player::play(plan, &self.ui_ctx);
        true
    }

    /// A finished torrent no longer in the session: its files from the disk, in their order, with
    /// their subtitles. Its file list is read from the .torrent kept for it, beside the window.
    fn play_finished_torrent(
        &mut self,
        id: u64,
        spec: crate::torrents::TorrentSpec,
        label: String,
        picked: Option<usize>,
    ) {
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            let files = crate::torrents::torrent_file(&spec.hash)
                .and_then(|f| std::fs::read(f).ok())
                .and_then(|b| mdm_torrent::files_from_bytes(&b).ok())
                .unwrap_or_default();
            let folder = spec.folder.clone();
            let mut entries = player::torrent_entries(&spec.hash, &files, &|i| {
                player::From::Disk(folder.join(&files[i].path))
            });
            // Only what is on the disk (files unticked were never downloaded).
            entries.retain(|e| matches!(&e.from, player::From::Disk(p) if p.is_file()));
            for e in &mut entries {
                e.subs
                    .retain(|s| matches!(&s.from, player::From::Disk(p) if p.is_file()));
            }
            if entries.is_empty() {
                player::failed(
                    id,
                    // i18n: message when Play finds none of the finished torrent's video or sound files on the disk
                    crate::i18n::t("Its files are gone.").to_owned(),
                    &ctx,
                );
                return;
            }
            let memory = player::memory::folder()
                .map(|d| player::memory::Memory::load(&d))
                .unwrap_or_default();
            let start =
                player::pick_start(&entries, &files, spec.files.as_deref(), picked, &memory);
            player::play(
                player::Plan {
                    item: id,
                    label,
                    entries,
                    start,
                    torrent: None,
                    remote: None,
                    watch: false,
                },
                &ctx,
            );
        });
    }

    /// Files opened from the system (`/play`, "Open with", the default player): those given, or
    /// one with the rest of its folder in play order (`player::opened_entries`), read beside the
    /// window. A player already playing opened files gives way to these, as one player does.
    pub(super) fn play_opened(&mut self, paths: Vec<String>) {
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            let (entries, start) = player::opened_entries(&paths);
            if entries.is_empty() {
                player::failed(
                    player::OPENED,
                    // i18n: message when a file opened from the system with the Dannex Player isn't there (or isn't a video or sound)
                    crate::i18n::t("The file isn't there, or isn't a video or a sound.").to_owned(),
                    &ctx,
                );
                return;
            }
            let label = entries[start].name.clone();
            player::play(
                player::Plan {
                    item: player::OPENED,
                    label,
                    entries,
                    start,
                    torrent: None,
                    remote: None,
                    watch: false,
                },
                &ctx,
            );
        });
    }

    /// A finished file (any download's): played alone from the disk, if it is a video or a sound.
    fn play_file(&mut self, id: u64, path: PathBuf, label: String) {
        let ctx = self.ui_ctx.clone();
        crate::launch::blocking(&self.rt, move || {
            if !path.is_file() {
                player::failed(
                    id,
                    // i18n: message when Play finds the finished file gone from the disk
                    crate::i18n::t("The file is gone.").to_owned(),
                    &ctx,
                );
                return;
            }
            player::play(
                player::Plan {
                    item: id,
                    label,
                    entries: vec![player::file_entry(&path)],
                    start: 0,
                    torrent: None,
                    remote: None,
                    watch: false,
                },
                &ctx,
            );
        });
    }

    /// Torrent `id`'s file `index` plays: chosen to download when it was unticked (its pieces come
    /// while it plays anyway; now the Files tab and the list say so too).
    fn choose_for_player(&mut self, id: u64, index: usize) {
        self.choose_all_for_player(id, &[index]);
    }

    /// [`Self::choose_for_player`] for several files at once (a file and its subtitles): ticked
    /// before they are read (a stream of an unticked file makes that file on the disk), merged
    /// with what is ticked.
    fn choose_all_for_player(&mut self, id: u64, indexes: &[usize]) {
        let Some(spec) = self.item(id).and_then(|i| i.torrent.clone()) else {
            return;
        };
        let Some(chosen) = spec.files.clone() else {
            return;
        };
        let missing: Vec<usize> = indexes
            .iter()
            .copied()
            .filter(|i| !chosen.contains(i))
            .collect();
        if missing.is_empty() {
            return;
        }
        let Some((files, _, _)) = self
            .torrent_host
            .get()
            .and_then(|t| t.seen_files(&spec.hash))
        else {
            return;
        };
        let mut now = chosen;
        now.extend(&missing);
        now.sort_unstable();
        now.dedup();
        let all = (0..files.len()).all(|i| files[i].padding || now.binary_search(&i).is_ok());
        let size = now
            .iter()
            .filter_map(|i| files.get(*i))
            .filter(|f| !f.padding)
            .map(|f| f.size)
            .sum();
        tracing::info!("player: files {missing:?} of a torrent are chosen to play them");
        self.choose_files(id, now, all, size);
    }

    /// Add torrent → Watch now: the torrent goes into a hidden temporary folder beside the usual
    /// one (`player::watch`), downloads its files in order, and plays at once (its first episode,
    /// or its main file). When the player closes it goes with its files, unless Keep it was chosen.
    pub(super) fn watch_torrent(&mut self, mut add: crate::torrentdlg::TorrentAdd) {
        let hash = add.meta.info_hash.clone();
        let usual = add.dir.clone();
        let folder = player::watch::folder_for(&usual, &hash);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.notice = Some((
                crate::i18n::mark("Add torrent"),
                crate::i18n::fmt(
                    // i18n: message when Watch now can't make its temporary folder, with the reason
                    crate::i18n::t("The torrent couldn't be watched: {error}"),
                    &[("error", &e.to_string())],
                ),
            ));
            return;
        }
        // Hidden in Explorer too (elsewhere its dot hides it).
        #[cfg(windows)]
        crate::win32::hide_folder(&usual.join(player::watch::FOLDER));
        player::watch::add(&hash, folder.clone(), usual);
        add.dir = folder;
        add.start_now = true;
        add.in_order = true;
        add.queue = None;
        let Some(id) = self.add_torrent_here(add, Some(false)) else {
            player::watch::forget(&hash);
            return;
        };
        if let Some(item) = self.item(id) {
            // i18n: event log entry: the torrent was added with Add torrent → Watch now (it plays at once, and goes when the player closes unless kept)
            item.note(crate::i18n::t("Watching, not saved"));
        }
        self.players.waiting.push(player_side::Waiting {
            id,
            picked: None,
            watch: true,
            since: Instant::now(),
        });
    }

    /// Keep it (the progress window's button, the right-click menu's, K in the player): a torrent
    /// watched without saving becomes a normal download, moved to the usual folder once its player
    /// closes.
    pub(super) fn keep_watched(&mut self, id: u64) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        if !player::watch::keep(&hash) {
            return;
        }
        if let Some(item) = self.item(id) {
            // i18n: event log entry: a torrent watched without saving was kept (Keep it): it becomes a normal download in the usual folder
            item.note(crate::i18n::t("Kept"));
        }
        self.dirty = true;
        player::kept(id);
        // No player for it any more (its window was closed meanwhile): moved now.
        if !player::playing(id) {
            self.finish_watch(id);
        }
    }

    /// A torrent watched without saving, its player closed: kept, it moves to the usual folder;
    /// not, it goes with its files. A running one is stopped first (`player_tick` waits for it).
    fn finish_watch(&mut self, id: u64) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        let Some(w) = player::watch::get(&hash) else {
            return;
        };
        // Once (a player's end and K can both ask).
        if !self.players.finishing.insert(id) {
            return;
        }
        if self.item(id).is_some_and(|i| i.live.is_some()) {
            self.stop_by_hand(id);
        }
        if w.kept {
            let resume = self.item(id).is_some_and(|i| i.status != Status::Complete);
            self.players.keeping.push((id, resume));
        } else {
            self.players.removing.push(id);
        }
    }

    /// What the players said, the torrents waiting to play, and Watch now's endings: at every
    /// frame. The first time, what an earlier run left of Watch now is cleaned up.
    pub(super) fn player_tick(&mut self) {
        let ctx = self.ui_ctx.clone();
        // Tasks → Play a file: the file chosen.
        if let Some(path) = winui::picked(&ctx, "app-play-file") {
            self.play_opened(vec![path.display().to_string()]);
        }
        if !self.players.cleaned {
            self.players.cleaned = true;
            self.clean_watched();
        }
        player::tick(&self.rt, &ctx);
        for e in player::take_events() {
            match e {
                player::Event::Playing { item, index, .. } => self.choose_for_player(item, index),
                player::Event::Keep { item } => self.keep_watched(item),
                player::Event::FindSubs { item, from } => self.find_subtitles_playing(item, from),
                player::Event::Failed { item, why } => {
                    if let Some(i) = self.item(item) {
                        i.note(why.clone());
                    }
                    self.notice = Some((crate::i18n::mark("Dannex Player"), why));
                }
                player::Event::Ended { item, hash, watch } => {
                    if player::playing(item) {
                        continue;
                    }
                    // Started only to play a file (`PLAY_ONLY`): gone with its player, unless the
                    // window was opened since (`show_window`) or a download runs. Minimized for
                    // want of a notification area, it is still unopened.
                    if item == player::OPENED
                        && crate::PLAY_ONLY.load(std::sync::atomic::Ordering::Relaxed)
                        && !self.items.iter().any(|i| i.live.is_some())
                    {
                        self.run(Cmd::Exit, None, &ctx);
                        return;
                    }
                    // Its own order again, as the list says (Download in order or not).
                    if let Some(hash) = hash
                        && let Some(spec) = self.item(item).and_then(|i| i.torrent.clone())
                        && spec.hash == hash
                        && let Some(t) = self.torrent_host.get()
                    {
                        let _ = t.set_order(&hash, spec.order());
                    }
                    // Watch now's torrent (whichever player of it closed last): kept or gone.
                    let watched = self
                        .item(item)
                        .and_then(|i| i.torrent.as_ref())
                        .is_some_and(|t| player::watch::get(&t.hash).is_some());
                    if watch || watched {
                        self.finish_watch(item);
                    }
                }
            }
        }
        // Torrents waiting for the session to have them, then they play (3 minutes at most: a
        // magnet's file list, a session that can't start).
        let waiting = std::mem::take(&mut self.players.waiting);
        for w in waiting {
            if self.item(w.id).is_none() {
                continue;
            }
            if self.play_stream(w.id, w.picked, w.watch) {
                continue;
            }
            if w.since.elapsed() < Duration::from_secs(180) {
                self.players.waiting.push(w);
                ctx.request_repaint_after(Duration::from_millis(250));
            } else {
                self.notice = Some((
                    crate::i18n::mark("Dannex Player"),
                    // i18n: message when a torrent couldn't play because its download didn't start within 3 minutes
                    crate::i18n::t("The torrent didn't start.").to_owned(),
                ));
                if w.watch {
                    self.finish_watch(w.id);
                }
            }
        }
        // Watch now's endings, once each torrent has stopped.
        let removing = std::mem::take(&mut self.players.removing);
        for id in removing {
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.players.removing.push(id);
                ctx.request_repaint_after(Duration::from_millis(100));
                continue;
            }
            self.remove_watched(id);
        }
        let keeping = std::mem::take(&mut self.players.keeping);
        for (id, resume) in keeping {
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.players.keeping.push((id, resume));
                ctx.request_repaint_after(Duration::from_millis(100));
                continue;
            }
            self.move_kept(id, resume);
        }
        self.players.moves.retain(|rx| match rx.try_recv() {
            Ok(done) => {
                self.players.moved.push(done);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for done in std::mem::take(&mut self.players.moved) {
            self.kept_moved(done);
        }
        if !self.players.moves.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// A torrent watched without saving goes: off the list with its files, then its temporary
    /// folder (whatever is left in it).
    fn remove_watched(&mut self, id: u64) {
        let Some(hash) = self
            .item(id)
            .and_then(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
        else {
            return;
        };
        let folder = player::watch::get(&hash).map(|w| w.folder);
        self.players.finishing.remove(&id);
        tracing::info!("player: a torrent watched without saving goes, with its files");
        self.remove_downloads(&[id], true);
        player::watch::forget(&hash);
        if let Some(folder) = folder {
            // After the session has let go of its files (it removes them on its own thread).
            crate::launch::blocking(&self.rt, move || {
                std::thread::sleep(Duration::from_millis(500));
                player::watch::remove_folder(&folder);
            });
        }
    }

    /// A kept torrent goes to the usual folder: out of the session (its pieces kept), its file or
    /// folder renamed there (the same drive), back in the session at its new place. Beside the
    /// window; `kept_moved` takes the answer.
    fn move_kept(&mut self, id: u64, resume: bool) {
        let Some(item) = self.item(id) else { return };
        let Some(spec) = item.torrent.clone() else {
            return;
        };
        let Some(w) = player::watch::get(&spec.hash) else {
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
    fn kept_moved(&mut self, done: player_side::Moved) {
        player::watch::forget(&done.hash);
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
                crate::launch::blocking(&self.rt, move || player::watch::remove_folder(&temp));
            }
            Err(why) => {
                tracing::warn!("player: a kept torrent stays in its temporary folder: {why}");
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: a kept torrent couldn't be moved to its folder and stays where it downloaded, with the reason
                    crate::i18n::t("Couldn't move it: {error}"),
                    &[("error", &why)],
                ));
            }
        }
        self.dirty = true;
        if done.resume && self.item(done.id).is_some_and(|i| i.can_start()) {
            self.start(done.id, false);
        }
    }

    /// At start: what an earlier run left of Watch now (DDM closed or crashed while one played).
    /// Kept ones move to the usual folder; the rest go with their files; a temporary folder left
    /// without its download goes too.
    fn clean_watched(&mut self) {
        for w in player::watch::all() {
            let id = self
                .items
                .iter()
                .find(|i| {
                    i.torrent
                        .as_ref()
                        .is_some_and(|t| t.hash.eq_ignore_ascii_case(&w.hash))
                })
                .map(|i| i.id);
            match id {
                // Stopped first if it started again with DDM; then moved, or gone.
                Some(id) => self.finish_watch(id),
                None => {
                    player::watch::forget(&w.hash);
                    let folder = w.folder.clone();
                    crate::launch::blocking(&self.rt, move || {
                        player::watch::remove_folder(&folder)
                    });
                }
            }
        }
    }
}

/// The app's side of the Dannex Player: what waits, and Watch now's endings under way.
pub(super) mod player_side {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Instant;

    /// A torrent that plays once the session has its files.
    pub struct Waiting {
        pub id: u64,
        pub picked: Option<usize>,
        pub watch: bool,
        pub since: Instant,
    }

    /// A kept torrent's move: its new place (the row's, the session's folder) and the temporary
    /// folder to remove, or why it stays.
    pub struct Moved {
        pub id: u64,
        pub hash: String,
        pub resume: bool,
        pub res: Result<(PathBuf, PathBuf, PathBuf), String>,
    }

    #[derive(Default)]
    pub struct Players {
        pub waiting: Vec<Waiting>,
        /// Watch now's torrents to remove, and to move (with: start again after), once stopped.
        pub removing: Vec<u64>,
        pub keeping: Vec<(u64, bool)>,
        pub moves: Vec<std::sync::mpsc::Receiver<Moved>>,
        pub moved: Vec<Moved>,
        /// What an earlier run left was cleaned up.
        pub cleaned: bool,
        /// Watch now's torrents being finished (removed or moved): each once.
        pub finishing: std::collections::HashSet<u64>,
    }

    /// Move kept torrent `spec` (its row's file or folder `from`, in `w.folder`) to `w.usual`:
    /// out of `session` (its piece map kept), renamed, back in at its new place. A one-file
    /// torrent whose name is taken there stays (its file's name is the torrent's).
    pub async fn move_kept(
        session: Option<Arc<mdm_torrent::Torrents>>,
        spec: &crate::torrents::TorrentSpec,
        w: &crate::app::player::watch::Watched,
        from: &Path,
    ) -> Result<(PathBuf, PathBuf, PathBuf), String> {
        let name = from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| "no name".to_owned())?;
        let usual = w.usual.clone();
        let several = spec.folder == from;
        let to = {
            let (u, n) = (usual.clone(), name.clone());
            crate::launch::blocking_here(move || crate::app::player::watch::kept_place(&u, &n))
                .await
                .map_err(|e| e.to_string())?
        };
        if !several && to != usual.join(&name) {
            return Err(crate::i18n::t("a file of its name is there already").to_owned());
        }
        let detached = match &session {
            Some(t) => t.detach(&spec.hash).await.map_err(|e| e.to_string())?,
            None => None,
        };
        let (f, t2) = (from.to_owned(), to.clone());
        let renamed = crate::launch::blocking_here(move || {
            if let Some(parent) = t2.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut res = std::fs::rename(&f, &t2);
            // A file still held a moment (the player closing).
            for _ in 0..20 {
                if res.is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
                res = std::fs::rename(&f, &t2);
            }
            res
        })
        .await
        .map_err(|e| e.to_string())?;
        let folder = if several { to.clone() } else { usual.clone() };
        let bytes = crate::torrents::torrent_file(&spec.hash).and_then(|f| std::fs::read(f).ok());
        if let Err(e) = renamed {
            // Back in the session where it was.
            if let (Some(t), Some(bytes)) = (&session, &bytes) {
                let _ = t
                    .attach(
                        &spec.hash,
                        bytes,
                        &spec.folder,
                        spec.files.clone(),
                        detached,
                    )
                    .await;
            }
            return Err(e.to_string());
        }
        if let (Some(t), Some(bytes)) = (&session, &bytes)
            && let Err(e) = t
                .attach(&spec.hash, bytes, &folder, spec.files.clone(), detached)
                .await
        {
            tracing::warn!("player: a kept torrent is back in the session at its next start: {e}");
        }
        Ok((to, folder, w.folder.clone()))
    }
}
