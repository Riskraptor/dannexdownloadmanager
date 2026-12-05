//! The Library's own thread: the window hands it the finished downloads when they change and
//! says when the player's memory did; it scans only the downloads that are new or changed,
//! looks whether their files are still there (again every half minute while the Library shows),
//! writes the watched marks, and hands back a new [`Snapshot`] each time. The window never waits
//! for it. Thousands of files are read on a few threads at once (each file's header and size is
//! a wait on the disk, and on the antivirus that looks at each file opened): the Library's first
//! look at 5,000 files took 1.5 s on one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use super::media::Media;
use super::scan::{Disk, RealDisk, Source, scan};
use super::shelves::{Snapshot, build};
use crate::app::player::memory::Memory;

/// What the window asks of the thread.
pub enum Job {
    /// The finished downloads as they are now (each one's stamp tells what changed).
    Sources(Vec<Source>),
    /// The player's memory changed: read again.
    Memory,
    /// Whether the Library shows (its files are looked at again while it does).
    Shown(bool),
    /// A file was found gone (Play): look at every file again now.
    Recheck,
    /// `key` watched or not, or its place forgotten (Remove from Continue watching).
    Watched(String, bool),
    Forget(String),
}

/// How often the files are looked at again while the Library shows.
const RECHECK: Duration = Duration::from_secs(30);

/// The thread's state.
pub struct Worker {
    /// The player's folder (its memory), None without a data folder.
    dir: Option<PathBuf>,
    disk: Box<dyn Disk + Send + Sync>,
    /// Each download's files as last scanned, with the stamp they were scanned at.
    items: HashMap<u64, (u64, Vec<Media>)>,
    memory: Memory,
    /// The files found gone at the last look.
    gone: HashSet<PathBuf>,
    /// The files' sizes, as the last look found them.
    sizes: HashMap<PathBuf, u64>,
    shown: bool,
    looked: Option<Instant>,
}

impl Worker {
    pub fn new(dir: Option<PathBuf>, disk: Box<dyn Disk + Send + Sync>) -> Worker {
        let memory = dir.as_deref().map(Memory::load).unwrap_or_default();
        Worker {
            dir,
            disk,
            items: HashMap::new(),
            memory,
            gone: HashSet::new(),
            sizes: HashMap::new(),
            shown: false,
            looked: None,
        }
    }

    /// Take `job`; true when the Library changed.
    pub fn take(&mut self, job: Job) -> bool {
        match job {
            Job::Sources(sources) => self.sources(sources),
            Job::Memory => {
                if let Some(dir) = &self.dir {
                    self.memory = Memory::load(dir);
                }
                true
            }
            Job::Shown(on) => {
                let was = self.shown;
                self.shown = on;
                // Shown again after a while: its files looked at now.
                on && !was && self.looked.is_none_or(|t| t.elapsed() >= RECHECK) && self.look()
            }
            Job::Recheck => self.look(),
            Job::Watched(key, on) => self.edit(|m| {
                if on {
                    m.watch(&key, super::unix_now());
                } else {
                    m.unwatch(&key);
                }
            }),
            Job::Forget(key) => self.edit(|m| {
                m.places.remove(&key);
            }),
        }
    }

    /// The memory changed by hand, written (the player's own changes are kept: one writer at a
    /// time, each reading it first).
    fn edit(&mut self, change: impl FnOnce(&mut Memory)) -> bool {
        let Some(dir) = &self.dir else {
            change(&mut self.memory);
            return true;
        };
        match Memory::edit(dir, change) {
            Ok(m) => self.memory = m,
            Err(e) => tracing::warn!("library: the mark couldn't be kept: {e}"),
        }
        true
    }

    /// The downloads now: the new and changed ones scanned, the gone ones dropped.
    fn sources(&mut self, sources: Vec<Source>) -> bool {
        let wanted: HashSet<u64> = sources.iter().map(|s| s.item).collect();
        let before = self.items.len();
        self.items.retain(|id, _| wanted.contains(id));
        let changed = self.items.len() != before;
        let todo: Vec<(Source, u64)> = sources
            .into_iter()
            .map(|s| {
                let stamp = s.stamp();
                (s, stamp)
            })
            .filter(|(s, stamp)| !self.items.get(&s.item).is_some_and(|(st, _)| st == stamp))
            .collect();
        if todo.is_empty() {
            return changed;
        }
        let disk = self.disk.as_ref();
        let found = on_threads(&todo, |(s, _)| scan(s, disk));
        let mut scanned = Vec::new();
        for ((s, stamp), found) in todo.into_iter().zip(found) {
            scanned.extend(found.iter().map(|m| m.path.clone()));
            self.items.insert(s.item, (stamp, found));
        }
        // The new files looked at now (the others at the next look).
        self.look_at_all(scanned);
        true
    }

    /// Whether each of `paths` is there (and its size), asked on a few threads, noted; true
    /// when one went or came back.
    fn look_at_all(&mut self, paths: Vec<PathBuf>) -> bool {
        let disk = self.disk.as_ref();
        let sizes = on_threads(&paths, |p| disk.size(p));
        let mut changed = false;
        for (p, size) in paths.iter().zip(sizes) {
            changed |= self.noted(p, size);
        }
        changed
    }

    /// Whether `path` is there (`size`), noted; true when it went or came back.
    fn noted(&mut self, path: &Path, size: Option<u64>) -> bool {
        let was_gone = self.gone.contains(path);
        match size {
            Some(len) => {
                self.gone.remove(path);
                self.sizes.insert(path.to_owned(), len);
            }
            None => {
                self.gone.insert(path.to_owned());
            }
        }
        was_gone != size.is_none()
    }

    /// Every file looked at again; true when one went or came back.
    fn look(&mut self) -> bool {
        self.looked = Some(Instant::now());
        let paths: Vec<PathBuf> = self
            .items
            .values()
            .flat_map(|(_, m)| m.iter().map(|m| m.path.clone()))
            .collect();
        self.look_at_all(paths)
    }

    /// Whether a look is due (the Library shows, the last one long enough ago).
    pub fn due(&self) -> bool {
        self.shown && self.looked.is_none_or(|t| t.elapsed() >= RECHECK)
    }

    /// The Library as it is now.
    pub fn snapshot(&self) -> Snapshot {
        let mut there = Vec::new();
        let mut gone = 0;
        for (_, list) in self.items.values() {
            for m in list {
                if self.gone.contains(&m.path) {
                    gone += 1;
                    continue;
                }
                let mut m = m.clone();
                if m.size == 0 {
                    m.size = self.sizes.get(&m.path).copied().unwrap_or(0);
                }
                there.push(m);
            }
        }
        build(there, self.memory.clone(), gone)
    }

    /// Run until the window lets go of `jobs`: each batch of jobs, then a new snapshot sent.
    pub fn run(mut self, jobs: Receiver<Job>, out: Sender<Arc<Snapshot>>, ctx: egui::Context) {
        loop {
            let first = match jobs.recv_timeout(RECHECK) {
                Ok(job) => Some(job),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut changed = match first {
                Some(job) => self.take(job),
                None => false,
            };
            // Whatever else came meanwhile, in one go.
            while let Ok(job) = jobs.try_recv() {
                changed |= self.take(job);
            }
            if self.due() {
                changed |= self.look();
            }
            if changed {
                let started = Instant::now();
                let snap = self.snapshot();
                tracing::info!(
                    "library: {} file(s) from {} download(s), {} gone, made in {:?}",
                    snap.media.len(),
                    snap.downloads,
                    snap.gone,
                    started.elapsed()
                );
                if out.send(Arc::new(snap)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    }
}

/// `work` done for each of `items`, in their order: on a few threads when there are many (a
/// file's header or size is a wait on the disk, not work for the processor).
fn on_threads<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    const EACH: usize = 64;
    const MOST: usize = 8;
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MOST)
        .min(items.len().div_ceil(EACH));
    if threads <= 1 {
        return items.iter().map(&work).collect();
    }
    let chunk = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let work = &work;
        let parts: Vec<_> = items
            .chunks(chunk)
            .map(|part| {
                std::thread::Builder::new()
                    .name("ddm-library-read".into())
                    .spawn_scoped(scope, move || part.iter().map(work).collect::<Vec<R>>())
                    .map_err(|_| part)
            })
            .collect();
        // A part whose thread couldn't start is done here.
        parts
            .into_iter()
            .flat_map(|h| match h {
                Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                Err(part) => part.iter().map(work).collect(),
            })
            .collect()
    })
}

/// Start the Library's thread: its jobs' sender and its snapshots' receiver.
pub fn start(ctx: &egui::Context) -> (Sender<Job>, Receiver<Arc<Snapshot>>) {
    let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    crate::launch::spawn("library", move || {
        #[cfg(windows)]
        crate::win32::background_thread();
        #[cfg(unix)]
        crate::unix::background_thread();
        let worker = Worker::new(crate::app::player::memory::folder(), Box::new(RealDisk));
        worker.run(jobs_rx, out_tx, ctx);
    });
    (jobs_tx, out_rx)
}
