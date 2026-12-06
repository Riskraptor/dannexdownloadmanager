//! A subscription's items in the list: added (their folder read beside the window, named by
//! the subscription's pattern, into the main queue), followed to their end, found again after
//! a crash, and its older files moved to the Recycle Bin to keep its last N.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError};

use super::super::*;
use crate::subscriptions::{self as subs, Kind, State};

/// A download is known to be in the saved list this long after it was added (the list saves
/// itself within a couple of seconds): missing after that, it was taken off by hand.
const CONFIRMED_AFTER: i64 = 5;

/// Items being added: their folder read beside the window (#743), then added together.
pub(super) struct Adding {
    pub(super) sub: u64,
    keys: Vec<String>,
    folder: PathBuf,
    names: Receiver<Vec<String>>,
    /// Asked for by hand (Download): no notification.
    quiet: bool,
}

/// A file being moved to the Recycle Bin to keep a subscription's last N.
pub(super) struct Trashing {
    sub: u64,
    key: String,
    download: Option<u64>,
    done: Receiver<bool>,
}

/// Sound files go to Music (unless it was deleted), the rest to Video.
fn category(sub: &subs::Sub, e: &subs::Entry) -> Category {
    let sound = match e.kind {
        Kind::Video => sub.opts.format.sound_only(),
        Kind::File => matches!(
            e.ext.as_deref(),
            Some("mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "wav" | "flac")
        ),
    };
    if sound && !Category::Music.deleted() {
        Category::Music
    } else {
        Category::Video
    }
}

/// Move `file` to the Recycle Bin (the Trash), or into `MDM_TEST_TRASH_DIR` when a test set it
/// (as extracted archives go, extractq.rs). True when it is gone, or was already.
fn to_trash(file: &std::path::Path) -> bool {
    if !file.exists() {
        return true;
    }
    if let Some(dir) = std::env::var_os("MDM_TEST_TRASH_DIR").filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        let name = file.file_name().unwrap_or_default();
        return std::fs::create_dir_all(&dir).is_ok()
            && std::fs::rename(file, dir.join(name)).is_ok();
    }
    #[cfg(windows)]
    return crate::win32::to_recycle_bin(&[file.to_owned()]);
    #[cfg(unix)]
    return crate::unix::to_trash(&[file.to_owned()]);
}

impl App {
    /// The folder subscription `sub`'s items go to: its own, else the category's folder and a
    /// folder named after it.
    fn subs_folder(&self, sub: &subs::Sub, e: &subs::Entry) -> PathBuf {
        let own = sub.opts.folder.trim();
        if !own.is_empty() {
            return PathBuf::from(own);
        }
        self.settings
            .category_dir(category(sub, e), &self.downloads)
            .join(mdm_engine::naming::sanitize(sub.shown_name()))
    }

    /// Subscription `id`'s new items (not paused) to the list: their folders read beside the
    /// window first, then added (`subs_poll_adding`).
    pub(super) fn subs_queue_new(&mut self, id: u64, quiet: bool) {
        let Some(sub) = self.subs.store.get(id) else {
            return;
        };
        if sub.paused {
            return;
        }
        let pending: HashSet<&str> = self
            .subs
            .adding
            .iter()
            .filter(|a| a.sub == id)
            .flat_map(|a| a.keys.iter().map(String::as_str))
            .collect();
        let mut by_folder: Vec<(PathBuf, Vec<String>)> = Vec::new();
        for e in sub
            .entries
            .iter()
            .filter(|e| e.state == State::New && e.download.is_none())
            .filter(|e| !pending.contains(e.key.as_str()))
        {
            let folder = self.subs_folder(sub, e);
            match by_folder.iter_mut().find(|(f, _)| *f == folder) {
                Some((_, keys)) => keys.push(e.key.clone()),
                None => by_folder.push((folder, vec![e.key.clone()])),
            }
        }
        // Oldest first: the list and the queue take them in the order they were published.
        for (folder, mut keys) in by_folder {
            keys.reverse();
            let (tx, names) = std::sync::mpsc::channel();
            let (dir, ctx) = (folder.clone(), self.ui_ctx.clone());
            let waits = self.removals_in(Some(&folder), &Writes::Folder);
            crate::launch::blocking(&self.rt, move || {
                for w in waits {
                    let _ = w.recv();
                }
                let _ = tx.send(mdm_engine::naming::names_in(&dir));
                ctx.request_repaint();
            });
            self.subs.adding.push(Adding {
                sub: id,
                keys,
                folder,
                names,
                quiet,
            });
        }
    }

    pub(super) fn subs_poll_adding(&mut self, now: i64) {
        if self.subs.adding.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        for a in std::mem::take(&mut self.subs.adding) {
            match a.names.try_recv() {
                Ok(names) => ready.push((a, names)),
                Err(TryRecvError::Empty) => self.subs.adding.push(a),
                Err(TryRecvError::Disconnected) => ready.push((a, Vec::new())),
            }
        }
        for (a, names) in ready {
            self.subs_add(a, &names, now);
        }
    }

    /// Items `a` of a subscription added to the list, their folder holding `names`: each named
    /// by the subscription's pattern (a name no file there and no other download has), a video
    /// with its quality and subtitles, a file as it is; then into the main queue, started at
    /// once unless the subscription waits for the queue.
    fn subs_add(&mut self, a: Adding, names: &[String], now: i64) {
        let Some(sub) = self.subs.store.get(a.sub).cloned() else {
            return;
        };
        if sub.paused {
            return;
        }
        let merge = crate::videodlg::found_tools(None).is_some_and(|t| t.2.is_some());
        let mut stems = playlist_stems(&a.folder, names, &self.items);
        let mut ids = Vec::new();
        for key in &a.keys {
            let Some(e) = sub
                .entry(key)
                .filter(|e| e.state == State::New && e.download.is_none())
            else {
                continue;
            };
            let Ok(url) = url::Url::parse(&e.url) else {
                if let Some(e) = self
                    .subs
                    .store
                    .get_mut(a.sub)
                    .and_then(|s| s.entry_mut(key))
                {
                    e.state = State::Skipped;
                }
                continue;
            };
            // Added before DDM ended without noting it (a crash): that download, not another.
            let existing = self
                .items
                .iter()
                .find(|i| {
                    i.url == url
                        && (i.video.is_some() == (e.kind == Kind::Video))
                        && i.dest.parent() == Some(a.folder.as_path())
                })
                .map(|i| i.id);
            let id = match existing {
                Some(id) => id,
                None => {
                    let stem = subs::stem(&sub.opts.pattern, e, sub.shown_name());
                    let (spec, ext) = match e.kind {
                        Kind::Video => {
                            let (selector, ext) =
                                subs::selector(sub.opts.quality, sub.opts.format, merge);
                            let subtitles = if sub.opts.subtitles && !sub.opts.format.sound_only() {
                                self.settings.video_subs.clone()
                            } else {
                                Default::default()
                            };
                            (
                                Some(model::VideoSpec {
                                    selector,
                                    subs: subtitles,
                                    ..Default::default()
                                }),
                                ext.to_owned(),
                            )
                        }
                        Kind::File => (None, e.ext.clone().unwrap_or_else(|| "mp3".into())),
                    };
                    let dest = stems.pick(&format!("{stem}.{ext}"));
                    let id = self.push_item(
                        url,
                        dest,
                        category(&sub, e),
                        sub.shown_name().to_owned(),
                        e.size,
                        None,
                        Default::default(),
                        // i18n: how a download was added (its log: "Added from a subscription"): a channel's, playlist's or podcast's new item
                        crate::i18n::mark("from a subscription"),
                    );
                    if let Some(item) = self.items.last_mut() {
                        item.video = spec;
                    }
                    id
                }
            };
            if let Some(e) = self
                .subs
                .store
                .get_mut(a.sub)
                .and_then(|s| s.entry_mut(key))
            {
                e.state = State::Queued;
                e.download = Some(id);
                e.queued_at = Some(now);
                e.confirmed = false;
                if !a.quiet {
                    self.subs
                        .news
                        .push((sub.shown_name().to_owned(), e.title.clone()));
                    self.subs.news_at = Some(Instant::now());
                }
            }
            if existing.is_none() {
                ids.push(id);
            }
        }
        self.subs.dirty = true;
        if ids.is_empty() {
            return;
        }
        self.queues[0].items.extend(ids.iter().copied());
        if sub.opts.start_now {
            self.start_queue(0);
        }
        self.dirty = true;
    }

    /// Once a second: each queued item's download followed (done: its file noted; taken off
    /// the list: so noted; lost with a crash before the list was saved: added again), files
    /// deleted to keep the last N, and items found while paused queued once resumed.
    pub(super) fn subs_follow(&mut self, now: i64) {
        let reconciled = std::mem::replace(&mut self.subs.reconciled, true);
        let mut changed = false;
        let mut requeue = Vec::new();
        for sub in &mut self.subs.store.subs {
            let mut lost = false;
            for e in &mut sub.entries {
                let Some(id) = e.download else { continue };
                let item = self.items.iter().find(|i| i.id == id);
                match (e.state, item) {
                    (State::Queued, Some(i)) => {
                        if !e.confirmed && now - e.queued_at.unwrap_or(now) >= CONFIRMED_AFTER {
                            e.confirmed = true;
                            changed = true;
                        }
                        if i.status == Status::Complete {
                            e.state = State::Done;
                            e.file = Some(i.dest.clone());
                            e.done_at = Some(now);
                            changed = true;
                        }
                    }
                    (State::Queued, None) if !e.confirmed && !reconciled => {
                        e.state = State::New;
                        e.download = None;
                        lost = true;
                        changed = true;
                    }
                    (State::Queued, None) => {
                        e.state = State::Removed;
                        changed = true;
                    }
                    // Moved since (Move/Rename, File missing → Locate): it is there now.
                    (State::Done, Some(i))
                        if e.file.as_ref() != Some(&i.dest) && e.file.is_some() =>
                    {
                        e.file = Some(i.dest.clone());
                        changed = true;
                    }
                    _ => {}
                }
            }
            if !sub.paused
                && (lost
                    || sub
                        .entries
                        .iter()
                        .any(|e| e.state == State::New && e.download.is_none()))
            {
                requeue.push(sub.id);
            }
        }
        self.subs.dirty |= changed;
        for id in requeue {
            self.subs_queue_new(id, false);
        }
        self.subs_keep_last();
    }

    /// Files beyond a subscription's last N moved to the Recycle Bin, beside the window: only
    /// files DDM downloaded for it, by the place the list knows them at.
    fn subs_keep_last(&mut self) {
        let mut jobs = Vec::new();
        for sub in &self.subs.store.subs {
            for key in sub.to_delete() {
                let busy = self
                    .subs
                    .trashing
                    .iter()
                    .any(|t| t.sub == sub.id && t.key == key);
                if busy || self.subs.trash_failed.contains(&(sub.id, key.clone())) {
                    continue;
                }
                let Some(e) = sub.entry(&key) else { continue };
                let row = e
                    .download
                    .and_then(|id| self.items.iter().find(|i| i.id == id));
                // Running again (Redownload): not deleted under it.
                if row.is_some_and(|i| i.live.is_some()) {
                    continue;
                }
                let Some(file) = row.map(|i| i.dest.clone()).or_else(|| e.file.clone()) else {
                    continue;
                };
                jobs.push((sub.id, key, e.download, file));
            }
        }
        for (sub, key, download, file) in jobs {
            let (tx, done) = std::sync::mpsc::channel();
            let ctx = self.ui_ctx.clone();
            crate::launch::blocking(&self.rt, move || {
                let _ = tx.send(to_trash(&file));
                ctx.request_repaint();
            });
            self.subs.trashing.push(Trashing {
                sub,
                key,
                download,
                done,
            });
        }
    }

    pub(super) fn subs_poll_trashing(&mut self) {
        if self.subs.trashing.is_empty() {
            return;
        }
        for t in std::mem::take(&mut self.subs.trashing) {
            let gone = match t.done.try_recv() {
                Ok(gone) => gone,
                Err(TryRecvError::Empty) => {
                    self.subs.trashing.push(t);
                    continue;
                }
                Err(TryRecvError::Disconnected) => false,
            };
            if !gone {
                tracing::warn!("subscription {}: an older file could not be deleted", t.sub);
                self.subs.trash_failed.insert((t.sub, t.key));
                continue;
            }
            if let Some(e) = self
                .subs
                .store
                .get_mut(t.sub)
                .and_then(|s| s.entry_mut(&t.key))
            {
                e.state = State::Deleted;
                e.file = None;
            }
            self.subs.dirty = true;
            if let Some(id) = t.download
                && self.items.iter().any(|i| i.id == id && i.live.is_none())
            {
                self.remove_downloads(&[id], false);
            }
        }
    }
}
