//! The Library's own thread: the window hands it the finished downloads when they change and
//! says when the player's memory did; it scans only the downloads that are new or changed,
//! looks whether their files are still there (again every half minute while the Library shows),
//! writes the watched marks, and hands back a new [`Snapshot`] each time. The window never waits
//! for it. Thousands of files are read on a few threads at once (each file's header and size is
//! a wait on the disk, and on the antivirus that looks at each file opened): the Library's first
//! look at 5,000 files took 1.5 s on one.
//!
//! Only those reads run in the system's background mode, each pass's reads within a time limit
//! (what is left waits for the next pass); the rest of a pass (the player's memory, the marks,
//! the snapshot) runs at the thread's normal priority. A thread in background mode the whole
//! time has its memory taken first when the system runs short of it, and read back from the disk
//! at the lowest priority behind everything else: on 2026-12-05 a pass with no file at all took
//! 344 s to make its empty snapshot so. A pass longer than a few seconds logs where its time went.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// How long one pass may spend reading files (a folder on a network share that stopped
/// answering, a disk waking up): what is left is read at the next pass, moments later.
const READ_BUDGET: Duration = Duration::from_secs(20);

/// A pass at least this long logs where its time went.
const SLOW: Duration = Duration::from_secs(3);

/// The thread's state.
pub struct Worker {
    /// The player's folder (its memory), None without a data folder.
    dir: Option<PathBuf>,
    disk: Box<dyn Disk + Send + Sync>,
    /// Each download's files as last scanned, with the stamp they were scanned at.
    items: HashMap<u64, (u64, Vec<Media>)>,
    /// Shared with each snapshot made (never copied for one).
    memory: Arc<Memory>,
    /// The files found gone at the last look.
    gone: HashSet<PathBuf>,
    /// The files' sizes, as the last look found them.
    sizes: HashMap<PathBuf, u64>,
    shown: bool,
    looked: Option<Instant>,
    /// Downloads new or changed, not scanned yet (a pass ran out of time): the next pass's.
    todo: Vec<(Source, u64)>,
    /// How long one pass may read files ([`READ_BUDGET`]; shorter in the tests).
    budget: Duration,
    /// What the pass under way spent its time on.
    steps: Steps,
}

impl Worker {
    pub fn new(dir: Option<PathBuf>, disk: Box<dyn Disk + Send + Sync>) -> Worker {
        let memory = Arc::new(dir.as_deref().map(Memory::load).unwrap_or_default());
        Worker {
            dir,
            disk,
            items: HashMap::new(),
            memory,
            gone: HashSet::new(),
            sizes: HashMap::new(),
            shown: false,
            looked: None,
            todo: Vec::new(),
            budget: READ_BUDGET,
            steps: Steps::default(),
        }
    }

    /// Take `job`; true when the Library changed.
    pub fn take(&mut self, job: Job) -> bool {
        match job {
            Job::Sources(sources) => self.sources(sources),
            Job::Memory => {
                if let Some(dir) = &self.dir {
                    let read = self
                        .steps
                        .time("reading the player's memory", || Memory::load(dir));
                    self.memory = Arc::new(read);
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
            change(Arc::make_mut(&mut self.memory));
            return true;
        };
        match self
            .steps
            .time("writing a mark", || Memory::edit(dir, change))
        {
            Ok(m) => self.memory = Arc::new(m),
            Err(e) => tracing::warn!("library: the mark couldn't be kept: {e}"),
        }
        true
    }

    /// The downloads now: the gone ones dropped, the new and changed ones scanned (within this
    /// pass's time; the rest at the next pass).
    fn sources(&mut self, sources: Vec<Source>) -> bool {
        let wanted: HashSet<u64> = sources.iter().map(|s| s.item).collect();
        let before = self.items.len();
        self.items.retain(|id, _| wanted.contains(id));
        let changed = self.items.len() != before;
        // This list replaces what an earlier one left to scan.
        self.todo = sources
            .into_iter()
            .map(|s| {
                let stamp = s.stamp();
                (s, stamp)
            })
            .filter(|(s, stamp)| !self.items.get(&s.item).is_some_and(|(st, _)| st == stamp))
            .collect();
        self.scan_todo() || changed
    }

    /// Downloads are waiting to be scanned (a pass ran out of time).
    pub fn behind(&self) -> bool {
        !self.todo.is_empty()
    }

    /// The downloads waiting, scanned within this pass's time; those left wait for the next.
    /// True when one was scanned.
    fn scan_todo(&mut self) -> bool {
        if self.todo.is_empty() {
            return false;
        }
        let todo = std::mem::take(&mut self.todo);
        let disk = self.disk.as_ref();
        let deadline = Instant::now() + self.budget;
        let found = self.steps.time("reading the downloads' files", || {
            on_threads(&todo, deadline, |(s, _)| scan(s, disk))
        });
        let mut scanned = Vec::new();
        let mut any = false;
        for ((s, stamp), found) in todo.into_iter().zip(found) {
            match found {
                Some(found) => {
                    scanned.extend(found.iter().map(|m| m.path.clone()));
                    self.items.insert(s.item, (stamp, found));
                    any = true;
                }
                None => self.todo.push((s, stamp)),
            }
        }
        if !self.todo.is_empty() {
            tracing::info!(
                "library: {} download(s) left for the next pass (reading took its time)",
                self.todo.len()
            );
        }
        // The new files looked at now (the others at the next look).
        self.look_at_all(scanned);
        any
    }

    /// Whether each of `paths` is there (and its size), asked on a few threads within this
    /// pass's time, noted (one not asked in time is as it was); true when one went or came back.
    fn look_at_all(&mut self, paths: Vec<PathBuf>) -> bool {
        let disk = self.disk.as_ref();
        let deadline = Instant::now() + self.budget;
        let sizes = self.steps.time("looking at the files", || {
            on_threads(&paths, deadline, |p| disk.size(p))
        });
        let mut changed = false;
        for (p, size) in paths.iter().zip(sizes) {
            if let Some(size) = size {
                changed |= self.noted(p, size);
            }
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

    /// One pass: `batch` (the jobs that came together) taken, the downloads left from the last
    /// pass scanned, the files looked at when due; the new snapshot when the Library changed.
    /// A slow pass logs where its time went.
    pub fn pass(&mut self, batch: Vec<Job>) -> Option<Snapshot> {
        let started = Instant::now();
        let usage = own_usage();
        let mut changed = false;
        // A new list of downloads is scanned as it is taken: no second scan in the same pass.
        let listed = batch.iter().any(|j| matches!(j, Job::Sources(_)));
        for job in coalesce(batch) {
            changed |= self.take(job);
        }
        if !listed {
            changed |= self.scan_todo();
        }
        if self.due() {
            changed |= self.look();
        }
        let snap = changed.then(|| {
            let t = Instant::now();
            let snap = self.snapshot();
            self.steps.add("making the snapshot", t.elapsed());
            snap
        });
        if let Some(snap) = &snap {
            tracing::info!(
                "library: {} file(s) from {} download(s), {} gone, made in {:?}",
                snap.media.len(),
                snap.downloads,
                snap.gone,
                started.elapsed()
            );
        }
        let took = started.elapsed();
        if took >= SLOW {
            let ran = usage.zip(own_usage()).map(|(before, after)| Ran {
                cpu_ms: after.cpu_ms.saturating_sub(before.cpu_ms),
                faults: before
                    .faults
                    .zip(after.faults)
                    .map(|(b, a)| a.saturating_sub(b)),
            });
            let memory = crate::lowmem::now(None)
                .map(|m| mdm_crash::memory::describe(&m, crate::lowmem::OS));
            tracing::warn!("{}", self.steps.slow_pass(took, ran, memory.as_deref()));
        }
        self.steps.clear();
        snap
    }

    /// Run until the window lets go of `jobs`: each batch of jobs, then a new snapshot sent.
    pub fn run(mut self, jobs: Receiver<Job>, out: Sender<Arc<Snapshot>>, ctx: egui::Context) {
        loop {
            // Downloads left from a pass that ran out of time: the next pass at once.
            let wait = if self.behind() {
                Duration::ZERO
            } else {
                RECHECK
            };
            let mut batch = Vec::new();
            match jobs.recv_timeout(wait) {
                Ok(job) => batch.push(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Whatever else came meanwhile, in one go.
            while let Ok(job) = jobs.try_recv() {
                batch.push(job);
            }
            if let Some(snap) = self.pass(batch) {
                if out.send(Arc::new(snap)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    }
}

/// The jobs of one batch with what a later one makes moot dropped: only the last list of
/// downloads is scanned (one that came while a slow pass ran is stale), the player's memory is
/// read once, the files looked at once; the marks and the Library's showing kept in order.
pub fn coalesce(batch: Vec<Job>) -> Vec<Job> {
    let mut sources = None;
    let (mut memory, mut recheck) = (false, false);
    let mut out = Vec::new();
    for job in batch {
        match job {
            Job::Sources(s) => sources = Some(s),
            Job::Memory if memory => {}
            Job::Memory => {
                memory = true;
                out.push(Job::Memory);
            }
            Job::Recheck if recheck => {}
            Job::Recheck => {
                recheck = true;
                out.push(Job::Recheck);
            }
            other => out.push(other),
        }
    }
    if let Some(s) = sources {
        out.insert(0, Job::Sources(s));
    }
    out
}

/// The Library thread's processor time and the page faults counted so far (crash.rs's
/// measure: the process's faults on Windows, the thread's from disk on Linux; none on macOS).
fn own_usage() -> Option<crate::crash::Usage> {
    #[cfg(windows)]
    return crate::win32::thread_usage(crate::win32::thread_id());
    #[cfg(unix)]
    return crate::unix::thread_usage(crate::unix::thread_id());
}

/// What a slow pass's thread got meanwhile: processor time, and page faults (see `own_usage`).
#[derive(Clone, Copy, Debug)]
pub struct Ran {
    pub cpu_ms: u64,
    pub faults: Option<u64>,
}

/// What one pass spent its time on, step by step, for the log when it was slow.
#[derive(Default)]
pub struct Steps(Vec<(&'static str, Duration)>);

impl Steps {
    /// `work` done, its time added to step `name`.
    pub fn time<R>(&mut self, name: &'static str, work: impl FnOnce() -> R) -> R {
        let t = Instant::now();
        let r = work();
        self.add(name, t.elapsed());
        r
    }

    pub fn add(&mut self, name: &'static str, took: Duration) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some((_, d)) => *d += took,
            None => self.0.push((name, took)),
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The step that took longest.
    pub fn slowest(&self) -> Option<(&'static str, Duration)> {
        self.0.iter().copied().max_by_key(|(_, d)| *d)
    }

    /// The log's line for a pass that took `took`: where its time went, what its thread got
    /// meanwhile, the system's memory.
    pub fn slow_pass(&self, took: Duration, ran: Option<Ran>, memory: Option<&str>) -> String {
        let secs = |d: Duration| format!("{:.1} s", d.as_secs_f64());
        let mut s = format!("library: a pass took {}", secs(took));
        match self.slowest() {
            Some((name, d)) => s += &format!(", most of it {name} ({})", secs(d)),
            None => s += ", in none of its steps (waiting for the system)",
        }
        if let Some(r) = ran {
            s += &format!("; its thread ran {} ms of it", r.cpu_ms);
            if let Some(f) = r.faults {
                s += &format!(", {f} page faults meanwhile");
            }
        }
        if let Some(m) = memory {
            s += &format!("; memory: {m}");
        }
        s
    }
}

/// `work` done for each of `items`, in their order, until `deadline` (those not started by then
/// are None, but one is always done: a computer too busy to start in time still gets on): on a
/// few threads when there are many (a file's header or size is a wait on the
/// disk, not work for the processor), each in the system's background mode while it reads.
fn on_threads<T: Sync, R: Send>(
    items: &[T],
    deadline: Instant,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<Option<R>> {
    const EACH: usize = 64;
    const MOST: usize = 8;
    let begun = AtomicBool::new(false);
    let part_of = |part: &[T]| -> Vec<Option<R>> {
        in_background(|| {
            part.iter()
                .map(|i| {
                    let first = !begun.swap(true, Ordering::Relaxed);
                    (first || Instant::now() < deadline).then(|| work(i))
                })
                .collect()
        })
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MOST)
        .min(items.len().div_ceil(EACH));
    if threads <= 1 {
        return part_of(items);
    }
    let chunk = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let part_of = &part_of;
        let parts: Vec<_> = items
            .chunks(chunk)
            .map(|part| {
                std::thread::Builder::new()
                    .name("ddm-library-read".into())
                    .spawn_scoped(scope, move || part_of(part))
                    .map_err(|_| part)
            })
            .collect();
        // A part whose thread couldn't start (memory short) is done here.
        parts
            .into_iter()
            .flat_map(|h| match h {
                Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                Err(part) => part_of(part),
            })
            .collect()
    })
}

/// `work` in the system's background mode (win32.rs, unix.rs), the thread as it was after.
fn in_background<R>(work: impl FnOnce() -> R) -> R {
    #[cfg(windows)]
    return crate::win32::in_background(work);
    #[cfg(unix)]
    return crate::unix::in_background(work);
}

/// Start the Library's thread, beside the window's (#11: starting it there held the window for
/// more than 8 s): its jobs' sender and its snapshots' receiver. A thread the system never gives
/// (it is out of memory) drops their other ends, which the window sees: asked again later.
pub fn start(ctx: &egui::Context) -> (Sender<Job>, Receiver<Arc<Snapshot>>) {
    let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    crate::launch::spawn("library", move || {
        // Linux keeps a nice per thread, and it can't be raised back without privilege: this
        // thread's processor share stays lowered (its reads' priority is the disk's own).
        #[cfg(target_os = "linux")]
        crate::unix::background_thread();
        let worker = Worker::new(crate::app::player::memory::folder(), Box::new(RealDisk));
        worker.run(jobs_rx, out_tx, ctx);
    });
    (jobs_tx, out_rx)
}

#[cfg(test)]
impl Worker {
    /// Reads limited to `budget` a pass (a slow disk in the tests).
    pub fn with_budget(mut self, budget: Duration) -> Worker {
        self.budget = budget;
        self
    }

    /// The memory the worker holds (each snapshot shares it).
    pub fn memory(&self) -> &Arc<Memory> {
        &self.memory
    }
}
