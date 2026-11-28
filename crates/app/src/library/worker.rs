//! The Library's own thread: the window hands it the finished downloads when they change and
//! says when the player's memory did; it scans only the downloads that are new or changed,
//! looks whether their files are still there (again every half minute while the Library shows),
//! writes the watched marks, and hands back a new [`Snapshot`] each time. The window never waits
//! for it.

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
    disk: Box<dyn Disk + Send>,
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
    pub fn new(dir: Option<PathBuf>, disk: Box<dyn Disk + Send>) -> Worker {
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
        let mut changed = self.items.len() != before;
        let mut scanned = Vec::new();
        for s in sources {
            let stamp = s.stamp();
            if self.items.get(&s.item).is_some_and(|(st, _)| *st == stamp) {
                continue;
            }
            let found = scan(&s, self.disk.as_ref());
            scanned.extend(found.iter().map(|m| m.path.clone()));
            self.items.insert(s.item, (stamp, found));
            changed = true;
        }
        // The new files looked at now (the others at the next look).
        for p in scanned {
            self.look_at(&p);
        }
        changed
    }

    /// Whether `path` is there (and its size), noted.
    fn look_at(&mut self, path: &Path) -> bool {
        let was_gone = self.gone.contains(path);
        let size = self.disk.size(path);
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
        let mut changed = false;
        for p in paths {
            changed |= self.look_at(&p);
        }
        changed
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
