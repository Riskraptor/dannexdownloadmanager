//! Whole playlists and channels in the app (crate::lists): the videos chosen in Download video
//! added at once, a channel's playlists read one after another beside the window and added as
//! they come (going on after DDM was closed), what is downloaded already left out, the list
//! followed from then on when asked, and once its last video has ended, how many came without
//! their subtitles.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError};

use mdm_tools::lists::video_key;
use mdm_tools::playlist::{self, Entry, Listing};

use super::subs::unix_now;
use super::*;
use crate::lists::{self, How, ListsWindow, Now, Tag};
use crate::playlistdlg::{Downloaded, ListVideo, PlaylistAdd};
use crate::subscriptions as subs_model;

/// Lists left from the last time are read this long after DDM starts (its start stays quick).
const FIRST_ROUND: Duration = Duration::from_secs(8);
/// `playlists.json` is written this often at most.
const SAVED_EVERY: Duration = Duration::from_secs(3);

/// What the app keeps for playlists and channels.
pub(super) struct ListsHub {
    pub(super) store: lists::Store,
    /// What the browser's request carried (its cookies) for each download under way: never
    /// saved; after a restart the lists are read without.
    contexts: HashMap<u64, ipc::Command>,
    /// The list being read now, by its job.
    reading: Option<(u64, Listing)>,
    window: Option<ListsWindow>,
    /// Asked for in this run (a list left from the last one waits a moment after the start).
    asked: bool,
    started: Instant,
    last_round: Option<Instant>,
    saver: store::Saver,
    dirty: bool,
    saved_at: Instant,
}

impl ListsHub {
    pub(super) fn load() -> ListsHub {
        ListsHub {
            store: lists::Store::path()
                .map(|p| lists::Store::load(&p))
                .unwrap_or_default(),
            contexts: HashMap::new(),
            reading: None,
            window: None,
            asked: false,
            started: Instant::now(),
            last_round: None,
            saver: store::Saver::writing("playlists saver", lists::write),
            dirty: false,
            saved_at: Instant::now(),
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        self.saved_at = Instant::now();
        let Some(path) = lists::Store::path() else {
            return;
        };
        match self.store.encode() {
            Ok(json) => self.saver.queue(path, json),
            Err(e) => tracing::warn!("playlists: not saved: {e}"),
        }
    }

    /// DDM closing: a list being read is left to go on with; what is waiting written now.
    pub(super) fn flush(&mut self) {
        if let Some((_, listing)) = self.reading.take() {
            listing.cancel();
        }
        if self.dirty {
            self.save();
        }
        self.saver.flush();
    }
}

/// Videos of one list being added (#743): its folder is read beside the window, their names
/// picked once the names there are known (`App::poll_playlist_adds`).
pub(super) struct ListAdding {
    pub(super) batch: u64,
    pub(super) videos: Vec<ListVideo>,
    /// The list's size, for the numbers in the names; None: names without numbers.
    pub(super) numbers: Option<u64>,
    pub(super) folder: PathBuf,
    pub(super) how: How,
    pub(super) context: ipc::Command,
    /// The first of them selected in the list of downloads (a list added by hand).
    pub(super) select: bool,
    pub(super) found: Receiver<FolderRead>,
}

/// A list's folder as read beside the window.
#[derive(Default)]
pub(super) struct FolderRead {
    /// The names there, lowercase.
    pub(super) names: Vec<String>,
    /// Those of the videos that are there already, by their place in `ListAdding::videos`.
    pub(super) there: HashSet<usize>,
}

impl App {
    /// Download video → Download Now / Later for a playlist or a channel (#69): the videos
    /// ticked added, the whole lists ticked read next, and followed from then on when asked.
    pub(super) fn add_playlist(&mut self, add: PlaylistAdd) {
        if let Some(numbers) = add.numbers_chosen
            && self.settings.list_numbers != numbers
        {
            self.settings.list_numbers = numbers;
            self.dirty = true;
        }
        if let Some(covers) = add.covers {
            self.keep_song_covers(covers);
        }
        if add.follow {
            self.follow_lists(&add);
        }
        let hub = &mut self.lists;
        let batch = hub.store.begin(&add.title);
        hub.contexts.insert(batch, add.context.clone());
        hub.dirty = true;
        hub.asked = true;
        if !add.lists.is_empty() {
            hub.window = Some(ListsWindow);
        }
        for l in add.lists {
            hub.store
                .push(batch, l.page, l.title, l.folder, l.numbers, add.how.clone());
        }
        if !add.videos.is_empty() {
            self.add_list_videos(ListVideos {
                batch,
                videos: add.videos,
                numbers: add.numbers,
                folder: add.folder,
                how: add.how,
                context: add.context,
                by_hand: true,
            });
        }
    }

    /// Videos of a list added once its folder was read beside the window (#743: a sleeping hard
    /// disk, a USB drive or a network folder can take seconds to answer). Not ticked one by one
    /// (`by_hand`), those downloaded already, or on their way, into that folder are left out.
    fn add_list_videos(&mut self, l: ListVideos) {
        let mut there = HashSet::new();
        let mut look = Vec::new();
        if !l.by_hand {
            (there, look) = known_there(
                &self.items,
                &self.lists.store,
                &l.videos,
                &l.folder,
                l.how.sound(),
            );
        }
        let (tx, found) = std::sync::mpsc::channel();
        let (dir, ctx) = (l.folder.clone(), self.ui_ctx.clone());
        // Files being removed there (Delete with its files…) are gone first (`Removing`).
        let waits = self.removals_in(Some(&l.folder), &Writes::Folder);
        crate::launch::blocking(&self.rt, move || {
            for w in waits {
                let _ = w.recv();
            }
            there.extend(
                look.into_iter()
                    .filter(|(_, f)| f.is_file())
                    .map(|(i, _)| i),
            );
            let _ = tx.send(FolderRead {
                names: mdm_engine::naming::names_in(&dir),
                there,
            });
            ctx.request_repaint();
        });
        self.playlist_adds.push(ListAdding {
            batch: l.batch,
            videos: l.videos,
            numbers: l.numbers,
            folder: l.folder,
            how: l.how,
            context: l.context,
            select: l.by_hand,
            found,
        });
    }

    /// The lists whose folders have been read (`add_list_videos`), added in the order they came.
    pub(super) fn poll_playlist_adds(&mut self) {
        if self.playlist_adds.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        for add in std::mem::take(&mut self.playlist_adds) {
            match add.found.try_recv() {
                Ok(read) => ready.push((add, read)),
                Err(TryRecvError::Empty) => self.playlist_adds.push(add),
                // The read ended without an answer: nothing known there.
                Err(TryRecvError::Disconnected) => ready.push((add, FolderRead::default())),
            }
        }
        for (add, read) in ready {
            self.playlist_added(add, &read);
        }
    }

    /// List `add`'s videos added, its folder as `read` beside the window: names picked from
    /// that and the rows as they are now (naming::Stems::among, never the disk), added at once
    /// and saved once, then queued (Download Now starts the main queue, so its "N at the same
    /// time" applies).
    pub(super) fn playlist_added(&mut self, add: ListAdding, read: &FolderRead) {
        let started = Instant::now();
        let mut stems = playlist_stems(&add.folder, &read.names, &self.items);
        self.items.reserve(add.videos.len());
        let mut ids = Vec::with_capacity(add.videos.len());
        for (i, v) in add.videos.into_iter().enumerate() {
            if read.there.contains(&i) {
                continue;
            }
            let dest = stems.pick(&file_name(&v, &add.how.ext, add.numbers));
            let id = self.push_item(
                v.url,
                dest,
                add.how.category,
                String::new(),
                None,
                None,
                add.context.clone(),
                // i18n: where a download came from, in its log: a playlist or channel, by DDM's video helper
                // i18n: how a download was added (its log): one video of a playlist or a channel
                crate::i18n::mark("from a playlist"),
            );
            // push_item adds at the end: no search through the list for each one.
            if let Some(item) = self.items.last_mut() {
                item.video = Some(spec(&add.how, add.batch));
            }
            ids.push(id);
        }
        self.lists
            .store
            .added(add.batch, ids.len() as u64, read.there.len() as u64);
        self.lists.dirty = true;
        let Some(&first) = ids.first() else { return };
        if add.select {
            self.selection.set(first);
        }
        if add.how.start_now {
            self.queues[0].items.extend(ids.iter().copied());
            self.start_queue_for(0, &ids);
        } else if add.select {
            self.queue_later(ids.clone(), self.settings.queue_panel_later);
        } else {
            self.queues[0].items.extend(ids.iter().copied());
        }
        self.dirty = true;
        eprintln!(
            "playlist: {} downloads added in {} ms",
            ids.len(),
            started.elapsed().as_millis()
        ); // not translated: a log line
    }

    /// The lists of `add` followed from now on, what they hold now being downloaded already:
    /// a playlist its own subscription, a channel's videos, Shorts and live streams one.
    fn follow_lists(&mut self, add: &PlaylistAdd) {
        let mut follow: Vec<(String, subs_model::Source, subs_model::Opts, String)> = Vec::new();
        let itself = (!add.videos.is_empty()).then_some((
            &add.page,
            &add.title,
            &add.folder,
            add.numbers.is_some(),
        ));
        let lists = add
            .lists
            .iter()
            .map(|l| (&l.page, &l.title, &l.folder, l.numbers));
        for (page, title, folder, numbers) in itself.into_iter().chain(lists) {
            let (source, tabs) = match subs_model::recognise(page) {
                Some(s) => s,
                None => (subs_model::Source::Auto { url: page.clone() }, None),
            };
            let key = source.key();
            if let Some((_, _, opts, name)) = follow.iter_mut().find(|(_, s, _, _)| s.key() == key)
            {
                // A channel's videos, Shorts and live streams: one subscription to them.
                if let Some(t) = tabs {
                    opts.tabs.videos |= t.videos;
                    opts.tabs.shorts |= t.shorts;
                    opts.tabs.live |= t.live;
                }
                name.clone_from(&add.title);
                continue;
            }
            let name = match &source {
                subs_model::Source::YoutubeChannel { .. } => add.title.clone(),
                _ => title.clone(),
            };
            let opts = follow_opts(&add.how, folder, numbers, tabs);
            follow.push((page.clone(), source, opts, name));
        }
        let now = unix_now();
        for (page, source, opts, name) in follow {
            if self.subs.store.following(&source).is_some() {
                continue;
            }
            let id = self
                .subs
                .store
                .add(&page, source, name.trim(), opts, 0, now);
            tracing::info!("subscription {id} added with its playlist or channel");
            self.subs_check_now(id);
        }
    }

    /// At every frame: the list being read taken once it ended, the next one started; once a
    /// second the downloads that have ended told; the store saved as it changes.
    pub(super) fn lists_tick(&mut self, ctx: &egui::Context) {
        self.read_lists(ctx);
        if self
            .lists
            .last_round
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.lists.last_round = Some(Instant::now());
            self.lists_ended();
        }
        if self.lists.dirty && self.lists.saved_at.elapsed() >= SAVED_EVERY {
            self.lists.save();
        }
        if let Some(Err(e)) = self.lists.saver.outcome() {
            tracing::warn!("playlists: not saved: {e}");
        }
    }

    /// One list read at a time, and the next only once the last one's videos are in the list of
    /// downloads (a video in two of them is then known).
    fn read_lists(&mut self, ctx: &egui::Context) {
        let soon = Duration::from_millis(300);
        if let Some((_, listing)) = &self.lists.reading {
            if !listing.progress().done {
                ctx.request_repaint_after(soon);
                return;
            }
            if let Some((job, listing)) = self.lists.reading.take() {
                self.list_read(job, &listing.entries_from(0), &listing.progress());
            }
        }
        let hub = &self.lists;
        if hub.store.jobs.is_empty() {
            return;
        }
        ctx.request_repaint_after(soon);
        if !self.playlist_adds.is_empty()
            || (!hub.asked && hub.started.elapsed() < FIRST_ROUND)
            || matches!(self.route, mdm_engine::Route::Down { .. })
        {
            return;
        }
        // The video tools as last found; missing, DDM gets them by itself: the lists wait.
        let Some(tool) = crate::videodlg::found_tools(Some(ctx)).and_then(|t| t.1) else {
            return;
        };
        let now = unix_now();
        let Some(job) = self.lists.store.due(now) else {
            return;
        };
        let (id, page, next) = (job.id, job.page.clone(), job.next);
        let context = self.lists.contexts.get(&job.batch);
        let browser = context
            .map(crate::videodlg::from_browser)
            .unwrap_or_default();
        match Listing::start(&tool.exe, &page, &browser, next, None) {
            Ok(listing) => self.lists.reading = Some((id, listing)),
            Err(e) => {
                let why = crate::playlistdlg::stopped_for(&e.to_string());
                self.lists.store.broke_off(id, next, &why, now);
                self.lists.dirty = true;
            }
        }
    }

    /// Job `id`'s list read (or broken off): its videos added, the rest asked for again later.
    fn list_read(&mut self, id: u64, entries: &[Entry], p: &playlist::Progress) {
        let Some(job) = self.lists.store.jobs.iter().find(|j| j.id == id).cloned() else {
            return;
        };
        self.lists.dirty = true;
        let last = entries.last().map(|e| e.index);
        match &p.error {
            Some(e) => {
                let why = crate::playlistdlg::stopped_for(e);
                tracing::info!("a list broke off after {} videos: {why}", entries.len());
                let next = last.map_or(job.next, |i| i + 1);
                self.lists.store.broke_off(id, next, &why, unix_now());
            }
            None if p.capped => {
                let why = crate::playlistdlg::first_only();
                self.lists.store.cut_short(id, why);
            }
            None => self.lists.store.read(id),
        }
        let videos: Vec<ListVideo> = entries
            .iter()
            .filter(|e| !e.unavailable && !e.list)
            .filter_map(ListVideo::of)
            .collect();
        if videos.is_empty() {
            return;
        }
        let context = self.lists.contexts.get(&job.batch).cloned();
        self.add_list_videos(ListVideos {
            batch: job.batch,
            videos,
            numbers: job
                .numbers
                .then(|| p.total.unwrap_or(0).max(last.unwrap_or(0))),
            folder: job.folder,
            how: job.how,
            context: context.unwrap_or_default(),
            by_hand: false,
        });
    }

    /// A download of a list has ended well: remembered, its missing subtitles counted.
    pub(super) fn list_finished(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let Some(v) = &item.video else { return };
        let Some(tag) = &v.list else { return };
        let ext = item.dest.extension().and_then(|e| e.to_str()).unwrap_or("");
        let sound = mdm_tools::resolve::sound_only(&v.selector, ext);
        let key = video_key(item.url.as_str());
        self.lists
            .store
            .downloaded(tag, key, sound, item.dest.clone());
        self.lists.dirty = true;
    }

    /// The playlists and channels whose last video has ended: what came without its subtitles,
    /// or not at all, told once.
    fn lists_ended(&mut self) {
        if self.lists.store.idle() {
            return;
        }
        let (mut open, failed) = still_to_come(&self.items, &self.queues);
        open.extend(self.playlist_adds.iter().map(|a| a.batch));
        for b in self.lists.store.ended(&open) {
            self.lists.contexts.remove(&b.id);
            self.lists.dirty = true;
            tracing::info!(
                "a playlist has ended: {} added, {} there already, {} without subtitles",
                b.added,
                b.there,
                b.missing
            );
            let Some(text) = lists::end_text(&b, failed.get(&b.id).copied().unwrap_or(0)) else {
                continue;
            };
            if self.headless {
                continue;
            }
            // i18n: title of the message (or notification) once a whole playlist or channel is downloaded, when something is missing
            let title = crate::i18n::mark("Playlist downloaded");
            if self.settings.show_complete {
                dialogs::tell(title, text);
                continue;
            }
            let title = crate::i18n::t(title);
            match &self.tray {
                Some(t) => t.notify(title, &text),
                #[cfg(not(windows))]
                None => crate::unix::notify(title, &text),
                #[cfg(windows)]
                None => {}
            }
        }
    }

    /// "Adding the videos", while a channel's lists are read: Stop ends the reading, Hide
    /// leaves it to go on alone. Closed by itself once every list is read.
    pub(super) fn lists_window(&mut self, ctx: &egui::Context) {
        let hub = &mut self.lists;
        let Some(w) = &mut hub.window else { return };
        let Some(first) = hub.store.jobs.first() else {
            if self.playlist_adds.is_empty() {
                hub.window = None;
            }
            return;
        };
        let now = unix_now();
        let reading = hub.reading.as_ref().and_then(|(id, l)| {
            let job = hub.store.jobs.iter().find(|j| j.id == *id)?;
            Some((job.title.clone(), l.progress().listed as u64))
        });
        let batch = hub.store.batch(first.batch);
        let shown = Now {
            title: batch.map(|b| b.title.clone()).unwrap_or_default(),
            lists: hub.store.jobs.len(),
            added: batch.map_or(0, |b| b.added),
            again_in: hub
                .store
                .next_at()
                .filter(|at| reading.is_none() && *at > now)
                .map(|at| (at - now).unsigned_abs()),
            reading,
        };
        match w.show(ctx, &shown) {
            Outcome::Open => {}
            Outcome::Closed => hub.window = None,
            Outcome::Done(()) => {
                hub.window = None;
                if let Some((_, listing)) = hub.reading.take() {
                    listing.cancel();
                }
                hub.store.stop();
                hub.dirty = true;
            }
        }
    }

    /// Lists are still to be read: Tasks offers the window that shows how far it is.
    pub(super) fn lists_under_way(&self) -> bool {
        !self.lists.store.jobs.is_empty()
    }

    /// Tasks → Adding the videos...
    pub(super) fn show_lists_window(&mut self) {
        self.lists.window = Some(ListsWindow);
    }

    /// Where videos of lists were downloaded, for the Download video window: those it lists
    /// that are there already are shown so, unticked.
    pub(super) fn downloaded_videos(&self) -> Downloaded {
        let mut files = self.lists.store.all();
        for i in &self.items {
            if let Some(v) = &i.video
                && i.status == Status::Complete
            {
                let ext = i.dest.extension().and_then(|e| e.to_str()).unwrap_or("");
                let sound = mdm_tools::resolve::sound_only(&v.selector, ext);
                files
                    .entry(video_key(i.url.as_str()))
                    .or_default()
                    .push((sound, i.dest.clone()));
            }
        }
        std::sync::Arc::new(files)
    }
}

/// Which of `videos` are on their way into `folder` (or a folder in it) by the list of
/// downloads, and the files others were downloaded to there, to be looked for beside the
/// window (they may be gone since).
fn known_there(
    items: &[Item],
    store: &lists::Store,
    videos: &[ListVideo],
    folder: &std::path::Path,
    sound: bool,
) -> (HashSet<usize>, Vec<(usize, PathBuf)>) {
    let mut listed: HashMap<String, (bool, &std::path::Path)> = HashMap::new();
    for i in items {
        let Some(v) = &i.video else { continue };
        let ext = i.dest.extension().and_then(|e| e.to_str()).unwrap_or("");
        if i.dest.starts_with(folder) && mdm_tools::resolve::sound_only(&v.selector, ext) == sound {
            listed.insert(
                video_key(i.url.as_str()),
                (i.status == Status::Complete, &i.dest),
            );
        }
    }
    let mut there = HashSet::new();
    let mut look = Vec::new();
    for (n, v) in videos.iter().enumerate() {
        let key = video_key(v.url.as_str());
        match listed.get(&key) {
            Some((false, _)) => {
                there.insert(n);
                continue;
            }
            Some((true, file)) => look.push((n, (*file).to_owned())),
            None => {}
        }
        look.extend(
            (store.files(&key, sound))
                .filter(|f| f.starts_with(folder))
                .map(|f| (n, f.to_owned())),
        );
    }
    (there, look)
}

/// The playlists and channels (by their number, `lists::Batch::id`) with videos still to come
/// among `items`, and how many of each's failed for good: one a running queue tries again is
/// still to come.
fn still_to_come(items: &[Item], queues: &[Queue]) -> (HashSet<u64>, HashMap<u64, u64>) {
    let tried_again = |id: u64| queues.iter().any(|q| q.running && q.items.contains(&id));
    let mut open = HashSet::new();
    let mut failed: HashMap<u64, u64> = HashMap::new();
    for i in items {
        let Some(tag) = i.video.as_ref().and_then(|v| v.list.as_ref()) else {
            continue;
        };
        match i.status {
            Status::Complete => {}
            Status::Error if !tried_again(i.id) => *failed.entry(tag.batch).or_default() += 1,
            _ => {
                open.insert(tag.batch);
            }
        }
    }
    (open, failed)
}

/// Videos of a list to be added ([`App::add_list_videos`]).
struct ListVideos {
    batch: u64,
    videos: Vec<ListVideo>,
    numbers: Option<u64>,
    folder: PathBuf,
    how: How,
    context: ipc::Command,
    by_hand: bool,
}

/// A subscription that goes on with a list as it was downloaded: into the same folder, the same
/// quality and subtitles. A new video's place in the list isn't known when it comes: a list
/// with numbered files gets the new ones by their date.
pub(super) fn follow_opts(
    how: &How,
    folder: &std::path::Path,
    numbers: bool,
    tabs: Option<subs_model::Tabs>,
) -> subs_model::Opts {
    use subs_model::{Format, Opts, Quality};
    let quality = Quality::ALL
        .into_iter()
        .find(|q| {
            q.height()
                .is_some_and(|h| how.selector.contains(&format!("[height<={h}]")))
        })
        .unwrap_or_default();
    let format = match (how.sound(), how.ext.as_str()) {
        (false, _) => Format::Video,
        (true, "mp3") => Format::Mp3,
        (true, _) => Format::M4a,
    };
    let mut opts = Opts {
        folder: folder.display().to_string(),
        quality,
        format,
        subtitles: !how.subs.none(),
        subs: Some(how.subs.clone()).filter(|s| !s.none()),
        start_now: how.start_now,
        ..Default::default()
    };
    if !numbers {
        opts.pattern = "{title}".into();
    }
    if let Some(t) = tabs {
        opts.tabs = t;
    }
    opts
}

/// The name of a list's video `v`: its title, after its place in a list of `numbers` videos.
fn file_name(v: &ListVideo, ext: &str, numbers: Option<u64>) -> String {
    let title = mdm_engine::naming::nice_title(&v.title, Some(v.url.as_str()));
    match numbers {
        Some(total) => format!("{}.{ext}", lists::numbered(v.place, total, &title)),
        None => format!("{title}.{ext}"),
    }
}

/// What each video of list download `batch` is asked for: the quality and the subtitles chosen
/// for all of them.
fn spec(how: &How, batch: u64) -> model::VideoSpec {
    model::VideoSpec {
        selector: how.selector.clone(),
        subs: how.subs.clone(),
        list: Some(Tag {
            batch,
            missing: Vec::new(),
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_tools::video::Subs;
    use std::path::Path;

    fn how(selector: &str, ext: &str) -> How {
        How {
            selector: selector.into(),
            ext: ext.into(),
            category: Category::Video,
            subs: Subs::wanted(&["hr".into(), "de".into()], true, false),
            start_now: true,
        }
    }

    fn row(id: u64, page: &str, dest: &Path, status: Status, batch: u64) -> Item {
        let mut i = Item::new(id, page.parse().unwrap(), dest.to_owned(), Category::Video);
        i.status = status;
        i.video = Some(model::VideoSpec {
            selector: "bv*+ba/b".into(),
            list: Some(Tag {
                batch,
                missing: Vec::new(),
            }),
            ..Default::default()
        });
        i
    }

    fn video(id: &str, place: u64) -> ListVideo {
        ListVideo {
            url: format!("https://www.youtube.com/watch?v={id}")
                .parse()
                .unwrap(),
            title: id.into(),
            place,
        }
    }

    /// The quality and the subtitles chosen for a list go with each of its videos, numbered by
    /// their places, and are kept with the row (a download started after DDM was closed).
    #[test]
    fn a_lists_choices_go_with_each_video() {
        let how = how("bv*[height<=720]+ba/b[height<=720]", "mp4");
        let spec = spec(&how, 7);
        assert_eq!(spec.selector, how.selector);
        assert!(spec.subs.wanted && spec.subs.automatic);
        assert_eq!(spec.subs.langs, ["hr", "de"]);
        assert_eq!(spec.list.as_ref().map(|t| t.batch), Some(7));
        let saved = serde_json::to_string(&spec).unwrap();
        let back: model::VideoSpec = serde_json::from_str(&saved).unwrap();
        assert_eq!((&back.subs, &back.list), (&spec.subs, &spec.list));

        let v = video("First film", 3);
        assert_eq!(file_name(&v, "mp4", Some(120)), "003 - First film.mp4");
        assert_eq!(file_name(&v, "mp4", None), "First film.mp4");
    }

    /// A list downloaded again takes only what isn't there: what is on its way into its folder
    /// is left out at once, what was downloaded there is looked for beside the window; the same
    /// video in another folder, or only its sound, isn't it.
    #[test]
    fn what_is_there_already_is_left_out() {
        let dir = PathBuf::from("Videos").join("Channel");
        let other = PathBuf::from("Elsewhere");
        let items = [
            row(
                1,
                "https://youtu.be/aaaaaaaaaaa",
                &dir.join("Course").join("01 - a.mp4"),
                Status::Downloading,
                1,
            ),
            row(
                2,
                "https://www.youtube.com/watch?v=bbbbbbbbbbb",
                &dir.join("b.mp4"),
                Status::Complete,
                1,
            ),
            row(
                3,
                "https://www.youtube.com/watch?v=ccccccccccc",
                &other.join("c.mp4"),
                Status::Complete,
                1,
            ),
        ];
        let mut store = lists::Store::default();
        store.downloaded(
            &Tag::default(),
            "youtube:ddddddddddd".into(),
            false,
            dir.join("d.mp4"),
        );
        store.downloaded(
            &Tag::default(),
            "youtube:eeeeeeeeeee".into(),
            true,
            dir.join("e.mp3"),
        );
        let videos: Vec<ListVideo> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .zip(1..)
            .map(|(c, n)| video(&c.repeat(11), n))
            .collect();
        let (there, look) = known_there(&items, &store, &videos, &dir, false);
        assert_eq!(there, HashSet::from([0]));
        assert_eq!(look, [(1, dir.join("b.mp4")), (3, dir.join("d.mp4"))]);
        let (there, look) = known_there(&items, &store, &videos, &dir, true);
        assert!(there.is_empty());
        assert_eq!(look, [(4, dir.join("e.mp3"))]);
    }

    /// A list has ended once none of its videos is still to come; a failed one a running queue
    /// tries again is.
    #[test]
    fn a_list_ends_with_its_last_video() {
        let dest = Path::new("a.mp4");
        let page = "https://www.youtube.com/watch?v=aaaaaaaaaaa";
        let mut items = vec![
            row(1, page, dest, Status::Complete, 7),
            row(2, page, dest, Status::Error, 7),
            row(3, page, dest, Status::Downloading, 8),
        ];
        let mut q = Queue::new("Main", false);
        q.items = vec![2];
        q.running = true;
        let (open, failed) = still_to_come(&items, std::slice::from_ref(&q));
        assert_eq!(open, HashSet::from([7, 8]));
        assert!(failed.is_empty());
        q.running = false;
        items[2].status = Status::Complete;
        let (open, failed) = still_to_come(&items, &[q]);
        assert!(open.is_empty());
        assert_eq!(failed, HashMap::from([(7, 1)]));
    }

    /// "Keep it up to date": new videos come as the list's did, into its folder, at its
    /// quality, with its subtitles.
    #[test]
    fn a_list_followed_goes_on_as_it_was_downloaded() {
        use crate::subscriptions::{DEFAULT_PATTERN, Format, Quality};
        let dir = Path::new("Course");
        let o = follow_opts(
            &how("bv*[height<=720]+ba/b[height<=720]", "mp4"),
            dir,
            false,
            None,
        );
        assert_eq!((o.quality, o.format), (Quality::P720, Format::Video));
        assert_eq!(
            (o.folder.as_str(), o.pattern.as_str()),
            ("Course", "{title}")
        );
        assert!(
            o.subtitles
                && o.subs
                    .as_ref()
                    .is_some_and(|s| s.wanted && s.langs.len() == 2)
        );
        let sound = How {
            subs: Subs::default(),
            ..how("mp3:320", "mp3")
        };
        let o = follow_opts(&sound, dir, true, None);
        assert_eq!((o.quality, o.format), (Quality::Best, Format::Mp3));
        assert!(!o.subtitles && o.subs.is_none());
        assert_eq!(o.pattern, DEFAULT_PATTERN);
    }
}
