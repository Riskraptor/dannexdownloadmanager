//! The checks of finished downloads, one at a time on a thread of their own at low priority
//! (Windows' background mode lowers its disk priority too): the mark looked at again, the
//! file's first bytes read for what it really is, then its SHA-256. Their answers go to the
//! window as [`Update`]s; the live progress of a hash is in [`progress`].

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

use super::hash::{self, End, Midstate, Stamp};
use super::sniff::{self, Content, Mismatch};
use super::{Inner, risk};

/// One finished download to check.
pub struct Job {
    pub id: u64,
    /// Its file, or its folder (a torrent's, a gallery's).
    pub path: PathBuf,
    /// Marked from this address (found on this page) when it isn't yet: a file the engine
    /// downloaded (videos, galleries and torrents are marked on their own way).
    pub mark: Option<(url::Url, Option<String>)>,
    /// Its SHA-256 as the engine verified it (Verify checksum, a Metalink): not read again.
    pub known: Option<String>,
    /// A hash cut short, to go on with when the file is the same.
    pub resume: Option<(Midstate, Stamp)>,
    pub cancel: Arc<AtomicBool>,
}

/// What a check found.
pub enum Update {
    /// What the file's bytes say it is, and whether that isn't what its name says.
    Sniffed {
        id: u64,
        content: Option<Content>,
        mismatch: Option<Mismatch>,
    },
    /// A hash under way: its state to keep (DDM may close before it ends).
    Partial {
        id: u64,
        state: Midstate,
        stamp: Stamp,
    },
    Hashed {
        id: u64,
        sha256: String,
        stamp: Stamp,
    },
    /// A folder's programs and archives, hashed, and the first file in it whose content isn't
    /// what its name says.
    Folder {
        id: u64,
        inner: Vec<Inner>,
        mismatch: Option<Mismatch>,
    },
    /// Cancelled (its download went, or started again), or its file couldn't be read.
    Ended { id: u64 },
}

/// The downloads whose check waits or runs.
static QUEUED: Mutex<Option<std::collections::HashSet<u64>>> = Mutex::new(None);

/// Whether download `id`'s check waits or runs.
pub fn queued(id: u64) -> bool {
    QUEUED
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|q| q.contains(&id))
}

fn set_queued(id: u64, on: bool) {
    let mut g = QUEUED.lock().unwrap();
    let q = g.get_or_insert_with(Default::default);
    if on {
        q.insert(id);
    } else {
        q.remove(&id);
    }
}

/// download id → (bytes hashed, of) while its hash runs.
static PROGRESS: Mutex<Option<HashMap<u64, (u64, u64)>>> = Mutex::new(None);

/// How far download `id`'s hash is: (bytes read, of), while it runs.
pub fn progress(id: u64) -> Option<(u64, u64)> {
    PROGRESS.lock().unwrap().as_ref()?.get(&id).copied()
}

fn set_progress(id: u64, p: Option<(u64, u64)>) {
    let mut g = PROGRESS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    match p {
        Some(p) => {
            m.insert(id, p);
        }
        None => {
            m.remove(&id);
        }
    }
}

/// The most files of a folder download that are hashed (and so looked up): its programs and
/// archives, a torrent's installer among its videos.
const FOLDER_HASHES: usize = 8;
/// The most entries of a folder download that are looked at.
const FOLDER_ENTRIES: usize = 10_000;

#[derive(Clone)]
pub struct Worker {
    queue: Arc<(Mutex<VecDeque<Job>>, Condvar)>,
}

impl Worker {
    pub fn start(updates: Sender<Update>, wake: impl Fn() + Send + 'static) -> Worker {
        let queue: Arc<(Mutex<VecDeque<Job>>, Condvar)> = Arc::default();
        let q = queue.clone();
        let _ = std::thread::Builder::new()
            .name("safety".into())
            .spawn(move || {
                super::lower_priority();
                loop {
                    let job = {
                        let (m, cv) = &*q;
                        let mut jobs = m.lock().unwrap();
                        loop {
                            if let Some(j) = jobs.pop_front() {
                                break j;
                            }
                            jobs = cv.wait(jobs).unwrap();
                        }
                    };
                    let id = job.id;
                    if job.path.is_dir() {
                        folder(&job, &updates);
                    } else {
                        file(&job, &updates, &wake);
                    }
                    set_progress(id, None);
                    // Pushed again meanwhile: still waiting.
                    if !q.0.lock().unwrap().iter().any(|j| j.id == id) {
                        set_queued(id, false);
                    }
                    wake();
                }
            });
        Worker { queue }
    }

    pub fn push(&self, job: Job) {
        set_queued(job.id, true);
        let (m, cv) = &*self.queue;
        m.lock().unwrap().push_back(job);
        cv.notify_one();
    }
}

fn file(job: &Job, out: &Sender<Update>, wake: &dyn Fn()) {
    let id = job.id;
    if job.cancel.load(Ordering::Relaxed) {
        let _ = out.send(Update::Ended { id });
        return;
    }
    if let Some((url, referrer)) = &job.mark {
        super::motw::ensure(&job.path, url, referrer.as_deref());
    }
    let name = job
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Ok(head) = sniff::head_of(&job.path) else {
        let _ = out.send(Update::Ended { id });
        return;
    };
    let _ = out.send(Update::Sniffed {
        id,
        content: sniff::sniff(&head),
        mismatch: sniff::check(&name, &head),
    });
    wake();
    let Some(stamp) = Stamp::of(&job.path) else {
        let _ = out.send(Update::Ended { id });
        return;
    };
    if let Some(sha256) = job.known.clone() {
        let _ = out.send(Update::Hashed { id, sha256, stamp });
        return;
    }
    let resume = job
        .resume
        .as_ref()
        .filter(|(_, s)| *s == stamp)
        .map(|(m, _)| m);
    set_progress(id, Some((resume.map_or(0, |m| m.done), stamp.len)));
    let started = std::time::Instant::now();
    let mut progress = |done: u64, total: u64, state: Option<Midstate>| {
        set_progress(id, Some((done, total)));
        if let Some(state) = state {
            let _ = out.send(Update::Partial { id, state, stamp });
        }
    };
    match hash::file(&job.path, resume, &job.cancel, &mut progress) {
        Ok(End::Done(digest)) => {
            tracing::info!(
                "safety: download {id} hashed ({} MB in {:.1} s)",
                stamp.len >> 20,
                started.elapsed().as_secs_f64()
            );
            let _ = out.send(Update::Hashed {
                id,
                sha256: hash::hex(&digest),
                stamp,
            });
        }
        Ok(End::Cut(state)) => {
            if let Some(state) = state {
                let _ = out.send(Update::Partial { id, state, stamp });
            }
            let _ = out.send(Update::Ended { id });
        }
        Err(e) => {
            tracing::info!("safety: download {id} not hashed: {e}");
            let _ = out.send(Update::Ended { id });
        }
    }
}

/// A folder download: each file's first bytes looked at (the first program in disguise is told,
/// else the first web page saved as something else), and its programs and archives hashed.
fn folder(job: &Job, out: &Sender<Update>) {
    let id = job.id;
    let mut files = Vec::new();
    walk(&job.path, &mut files);
    let (mut danger, mut notice) = (None, None);
    let mut inner = Vec::new();
    for path in files {
        if job.cancel.load(Ordering::Relaxed) {
            let _ = out.send(Update::Ended { id });
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(head) = sniff::head_of(&path) else {
            continue;
        };
        let rel = path.strip_prefix(&job.path).unwrap_or(&path).to_path_buf();
        if let Some(mut m) = sniff::check(&name, &head) {
            m.file = Some(rel.clone());
            let slot = if m.is_danger() {
                &mut danger
            } else {
                &mut notice
            };
            if slot.is_none() {
                *slot = Some(m);
            }
        }
        if inner.len() < FOLDER_HASHES && risk::worth_asking(&name, sniff::sniff(&head)) {
            let mut quiet = |_: u64, _: u64, _: Option<Midstate>| {};
            if let Ok(End::Done(d)) = hash::file(&path, None, &job.cancel, &mut quiet) {
                inner.push(Inner {
                    path: rel,
                    sha256: hash::hex(&d),
                    vt: None,
                });
            }
        }
    }
    let _ = out.send(Update::Folder {
        id,
        inner,
        mismatch: danger.or(notice),
    });
}

/// The files under `dir`, breadth first, up to `FOLDER_ENTRIES` entries looked at.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut dirs = VecDeque::from([(dir.to_path_buf(), 0u32)]);
    let mut seen = 0;
    while let Some((d, depth)) = dirs.pop_front() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            seen += 1;
            if seen > FOLDER_ENTRIES {
                return;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && depth < 16 {
                dirs.push_back((e.path(), depth + 1));
            } else if t.is_file() {
                out.push(e.path());
            }
        }
    }
}
