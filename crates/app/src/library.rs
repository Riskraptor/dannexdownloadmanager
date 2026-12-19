//! The Library (beyond IDM): the finished videos and music DDM downloaded (plain downloads,
//! videos, torrents' files), sorted by what they really are (a song in a video's container is
//! a song: each file's header is read) and shown in one All view: Continue watching (started,
//! not finished, the most recent first, how far along), then every file once, with a filter
//! (Movies, Series, Music, Videos, Podcasts), an order, a search, a show's episodes and an
//! album's songs on one tile. One click plays in the Dannex Player from where it was left, with
//! what follows (its show's episodes, its album).
//!
//! Its node sits in the Categories tree (with how many wait in Continue watching, and those in
//! its right-click menu); its view takes the list's place. Built off the window's thread
//! ([`worker`]): the downloads are looked at every few seconds by a cheap signature, and only
//! those new or changed are scanned; the player's memory (where each file was left, which were
//! played to their end) is read again whenever it is written. Files moved or deleted are left
//! out. Thumbnails ([`grab`], [`thumbs`]) are frames ffmpeg takes in the background, kept in the
//! data folder; a tile shows its file type's icon until then, or without ffmpeg.
//!
//! Parts: `naming` (names from file names), `probe` (what a file's header says it holds),
//! `media` (one file, what it is), `scan` (a download's files), `shelves` (the grouping),
//! `filter` (the All view's list), `worker` (the thread), `grab` and `thumbs`, `layout` (where
//! each block of a page goes), `view`, `header`, `detail` and `tile` (drawing), `menu`
//! (commands and right-click menus), `words`, `sample`.

mod detail;
mod filter;
mod grab;
pub(crate) mod header;
mod layout;
mod media;
mod menu;
pub(crate) mod naming;
pub(crate) mod probe;
mod sample;
mod scan;
mod shelves;
mod thumbs;
pub mod tile;
mod view;
pub(crate) mod words;
mod worker;

#[cfg(test)]
mod tests;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

pub use filter::Filter;
pub use layout::Page;
pub use media::{Media, What as MediaWhat, classify as what_of};
pub use menu::LibCmd;
pub use shelves::Snapshot;

use crate::app::player::memory;
use crate::model::{Item, Status};

/// Without the Library shown, its thread starts this long after DDM (the tree's count needs it;
/// DDM's start doesn't wait for it).
const START_AFTER: Duration = Duration::from_secs(15);

/// How often the downloads are looked at for changes: often while the Library shows.
const LOOK_SHOWN: Duration = Duration::from_secs(2);
const LOOK_HIDDEN: Duration = Duration::from_secs(10);

/// The longest a look at the downloads holds the window up at a time, and how many rows are
/// looked at between two looks at the clock.
const LOOK_AT_ONCE: Duration = Duration::from_millis(2);
const LOOK_ROWS: usize = 256;

/// When the Library's thread couldn't start (the system out of memory), how long until it is
/// tried again.
const START_AGAIN: Duration = Duration::from_secs(30);

/// Whether the file at `path` has a picture to show ([`Library::paint_picture`]), by its name.
pub fn has_picture(path: &std::path::Path) -> bool {
    use mdm_torrent::media::{Kind, kind};
    matches!(kind(path), Kind::Video | Kind::Audio)
}

/// Seconds since 1970.
pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The Library on the window's side: the thread's last snapshot, its view and thumbnails.
pub struct Library {
    worker: Option<(Sender<worker::Job>, Receiver<Arc<Snapshot>>)>,
    /// The thread didn't start or ended then: not tried again before [`START_AGAIN`] has passed.
    failed: Option<Instant>,
    snap: Arc<Snapshot>,
    born: Instant,
    /// The downloads' signature as last sent, and when they were last looked at.
    sig: Option<u64>,
    looked: Option<Instant>,
    /// The look under way.
    look: Option<Look>,
    /// The player's memory's generation as last read.
    generation: Option<u64>,
    shown: bool,
    /// Made-up entries (`/show library:sample`): the thread's snapshots aren't taken.
    sample: bool,
    thumbs: thumbs::Thumbs,
    view: view::ViewState,
}

impl Default for Library {
    fn default() -> Self {
        Library {
            worker: None,
            failed: None,
            snap: Arc::default(),
            born: Instant::now(),
            sig: None,
            looked: None,
            look: None,
            generation: None,
            shown: false,
            sample: false,
            thumbs: Default::default(),
            view: Default::default(),
        }
    }
}

/// A look at the downloads, a part at a time ([`LOOK_AT_ONCE`]): a list of tens of thousands
/// takes several ticks and no frame waits for it. A download that changes behind it is seen by
/// the next look.
#[derive(Default)]
struct Look {
    /// The rows before it were looked at.
    at: usize,
    seen: DefaultHasher,
}

impl Look {
    /// Goes on while `more` answers so; the downloads' signature once it has seen every row.
    fn go_on(&mut self, items: &[Item], mut more: impl FnMut() -> bool) -> Option<u64> {
        loop {
            // The list may have become shorter since.
            let rest = items.get(self.at..).unwrap_or_default();
            let now = &rest[..rest.len().min(LOOK_ROWS)];
            sign(now, &mut self.seen);
            self.at += now.len();
            if now.len() == rest.len() {
                return Some(self.seen.finish());
            }
            if !more() {
                return None;
            }
        }
    }
}

/// What a look at the downloads compares: each finished download's id, place and what it
/// holds (hashed as bytes: no path is parsed).
fn sign(items: &[Item], h: &mut DefaultHasher) {
    for i in items
        .iter()
        .filter(|i| i.status == Status::Complete && i.listed() && !i.only_watched())
    {
        i.id.hash(h);
        i.dest.as_os_str().hash(h);
        i.missing.hash(h);
        (i.gallery.is_some(), i.remote.is_some()).hash(h);
        if let Some(t) = &i.torrent {
            t.folder.as_os_str().hash(h);
            t.files.hash(h);
        }
        i.written_files.as_ref().map(Vec::len).hash(h);
        i.log.last().map(|(at, _)| *at).hash(h);
    }
}

impl Library {
    /// At every tick: the thread started when due, its snapshot taken, the downloads looked at
    /// when due (sent when they changed), the player's memory read again when it was written.
    /// `shown`: the Library is what the window shows.
    pub fn tick(&mut self, ctx: &egui::Context, items: &[Item], shown: bool) {
        if self.sample {
            return;
        }
        if self.worker.is_none() {
            if (!shown && self.born.elapsed() < START_AFTER)
                || self.failed.is_some_and(|t| t.elapsed() < START_AGAIN)
            {
                return;
            }
            self.worker = Some(worker::start(ctx));
        }
        let Some((_, rx)) = &self.worker else {
            return;
        };
        let gone = loop {
            match rx.try_recv() {
                Ok(snap) => self.snap = snap,
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        // The system never gave its thread (out of memory), or it ended: started again later,
        // told everything again.
        if gone {
            self.worker = None;
            self.failed = Some(Instant::now());
            (self.sig, self.looked, self.look) = (None, None, None);
            (self.generation, self.shown) = (None, false);
            return;
        }
        let Some((tx, _)) = &self.worker else {
            return;
        };
        if shown != self.shown {
            self.shown = shown;
            let _ = tx.send(worker::Job::Shown(shown));
            if shown {
                self.looked = None;
            }
        }
        let generation = memory::generation();
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            let _ = tx.send(worker::Job::Memory);
        }
        let every = if shown { LOOK_SHOWN } else { LOOK_HIDDEN };
        if self.look.is_none() && self.looked.is_none_or(|t| t.elapsed() >= every) {
            self.looked = Some(Instant::now());
            self.look = Some(Look::default());
        }
        let until = Instant::now() + LOOK_AT_ONCE;
        let seen = self
            .look
            .as_mut()
            .map(|l| l.go_on(items, || Instant::now() < until));
        match seen {
            Some(Some(sig)) => {
                self.look = None;
                if self.sig != Some(sig) {
                    self.sig = Some(sig);
                    let sources = items.iter().filter_map(scan::Source::of).collect();
                    let _ = tx.send(worker::Job::Sources(sources));
                }
            }
            // The rest at the next frame; while the Library is hidden, whenever that comes.
            Some(None) if shown => ctx.request_repaint(),
            _ => {}
        }
    }

    /// The picture of the finished video or song at `path`, as its tile shows it, in `rc` on
    /// screen: for the list's details pane. Made beside the window the first time.
    pub fn paint_picture(&mut self, ui: &egui::Ui, path: &std::path::Path, rc: egui::Rect) {
        self.thumbs.take(ui.ctx());
        let facts = media::Facts::default();
        let m = Media::new(0, memory::file_key(path), path.to_owned(), &facts);
        let made = self.thumbs.picture(ui, &m);
        let look = tile::Look {
            texture: made.texture,
            file: &m.name(),
            progress: None,
            watched: false,
            hovered: false,
            waiting: made.waiting,
            shown: made.shown,
            starting: false,
        };
        tile::picture(ui, ui.painter(), rc, &look);
    }

    /// The Library as last made.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.snap.clone()
    }

    /// How many wait in Continue watching.
    pub fn resume_count(&self) -> usize {
        self.snap.shelves.resume.len()
    }

    /// Made-up entries from now on (screenshots, checks): the thread's are left alone.
    pub fn show_sample(&mut self) {
        self.sample = true;
        self.thumbs.sample = true;
        self.snap = Arc::new(sample::snapshot(unix_now()));
    }

    /// A loading state, made up (`/show library:looking`, `thumbs`, `starting`; screenshots):
    /// before the first look (the empty snapshot, no thread), the sample with every thumbnail on
    /// its way, or the sample with the player starting its first file of Continue watching.
    pub fn show_loading(&mut self, which: &str) {
        self.show_sample();
        match which {
            "looking" => self.snap = Arc::default(),
            "thumbs" => self.thumbs.sample_waiting = true,
            _ => {
                if let Some(m) = self
                    .snap
                    .shelves
                    .resume
                    .first()
                    .map(|&i| &self.snap.media[i])
                {
                    crate::app::player::show_starting(m.item);
                    self.view.played = Some(m.id);
                }
            }
        }
    }

    /// Show `page` (`/show library:resume`...).
    pub fn go(&mut self, page: Page) {
        self.view.go(page);
    }

    /// The All view with only `f` (`/show library:movies`...).
    pub fn filter(&mut self, f: Filter) {
        self.view.query.filter = f;
        self.view.go(Page::Home);
    }

    /// Draw the Library in `rect` (English coordinates): what it asks.
    pub fn paint(&mut self, ui: &mut egui::Ui, rect: egui::Rect) -> Option<LibCmd> {
        let snap = self.snap.clone();
        view::show(ui, rect, &snap, &mut self.thumbs, &mut self.view).cmd
    }

    /// The Library node's right-click menu (`wrap` makes each an app command).
    pub fn node_entries<C: Clone>(
        &self,
        wrap: impl Fn(LibCmd) -> C,
    ) -> Vec<crate::chrome::MenuEntry<C>> {
        menu::node_entries(&self.snap, wrap)
    }

    /// `key` marked watched (true) or not.
    pub fn mark(&mut self, key: &str, watched: bool) {
        self.send(worker::Job::Watched(key.to_owned(), watched));
    }

    /// `key` off Continue watching (its place forgotten).
    pub fn forget(&mut self, key: &str) {
        self.send(worker::Job::Forget(key.to_owned()));
    }

    /// A file was found gone: every file looked at again.
    pub fn recheck(&self) {
        if let Some((tx, _)) = &self.worker {
            let _ = tx.send(worker::Job::Recheck);
        }
    }

    fn send(&mut self, job: worker::Job) {
        match &self.worker {
            Some((tx, _)) if !self.sample => {
                let _ = tx.send(job);
            }
            // The made-up Library: its marks change it here, never the player's memory.
            _ if self.sample => {
                let mut snap = (*self.snap).clone();
                let now = unix_now();
                let memory = Arc::make_mut(&mut snap.memory);
                match job {
                    worker::Job::Watched(k, true) => memory.watch(&k, now),
                    worker::Job::Watched(k, false) => memory.unwatch(&k),
                    worker::Job::Forget(k) => {
                        memory.places.remove(&k);
                    }
                    _ => {}
                }
                self.snap = Arc::new(shelves::build(snap.media, snap.memory, snap.gone));
            }
            _ => {}
        }
    }
}
