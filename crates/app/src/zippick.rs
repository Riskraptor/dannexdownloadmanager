//! Only some of a ZIP's files (Download File Info's Preview, their boxes ticked): one download
//! whose files come out of the archive on its server, each fetched by its own bytes there
//! (`mdm_engine::remote`), unpacked and checked as an extraction's are (`mdm_extract::pick`),
//! into a folder named after the archive. A stop keeps the files that are whole: the next start
//! goes on with the others.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mdm_engine::download::{ConnStatus, ConnView, SegmentView, State};
use mdm_engine::limiter::Limiter;
use mdm_engine::remote::{Reading, RemoteFile};
use mdm_engine::{Error, Options, Snapshot};
use mdm_extract::{Step, Wanted};
use serde::{Deserialize, Serialize};
use url::Url;

/// The files ticked, kept with their download.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipPick {
    pub files: Vec<Ticked>,
    /// The archive's size when its list was read: another one isn't the archive listed.
    pub archive: u64,
}

/// One of them, where the archive's list had it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticked {
    /// Its path in the archive, `/`-separated.
    pub name: String,
    pub at: u64,
    pub size: u64,
    /// What it takes in the archive: what is downloaded for it.
    pub packed: u64,
    /// Where it was put, once whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<PathBuf>,
}

impl ZipPick {
    /// What is downloaded for them.
    pub fn packed(&self) -> u64 {
        self.files.iter().fold(0, |t, f| t.saturating_add(f.packed))
    }

    /// What they take unpacked.
    fn unpacked(&self) -> u64 {
        self.files.iter().fold(0, |t, f| t.saturating_add(f.size))
    }

    /// Those of `saved` ([`Run::take_saved`]) are whole, where they were put.
    pub fn keep(&mut self, saved: Vec<(usize, PathBuf)>) {
        for (k, path) in saved {
            if let Some(f) = self.files.get_mut(k) {
                f.saved = Some(path);
            }
        }
    }

    /// The folder `from` they were put in is `to` now.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        for f in &mut self.files {
            if let Some(p) = &mut f.saved
                && let Ok(rel) = p.strip_prefix(from)
            {
                *p = to.join(rel);
            }
        }
    }
}

/// Their download, under way.
pub struct Run {
    view: Arc<Mutex<Snapshot>>,
    stop: Arc<AtomicBool>,
    cancel: tokio_util::sync::CancellationToken,
    limiter: Arc<Limiter>,
    saved: Arc<Mutex<Vec<(usize, PathBuf)>>>,
}

/// What a download of them is started with.
pub struct Ask {
    pub url: Url,
    pub headers: reqwest::header::HeaderMap,
    pub opts: Options,
    pub pick: ZipPick,
    /// The folder they go into; a new download's (`fresh`) is made under that name or the next
    /// free numbered one, so that it is theirs alone.
    pub folder: PathBuf,
    pub fresh: bool,
    /// Told the folder's parent before it is made: DDM removes again what it made.
    pub making: Box<dyn Fn(&Path) + Send>,
}

impl Run {
    /// Start on a thread of its own: unpacking and the disk are waited for there.
    pub fn start(rt: tokio::runtime::Handle, ask: Ask, ctx: egui::Context) -> Run {
        let size = ask.pick.packed();
        let view = Arc::new(Mutex::new(Snapshot {
            state: State::Probing,
            url: ask.url.clone(),
            file: None,
            size: Some(size),
            downloaded: 0,
            resumable: Some(true),
            segments: Vec::new(),
            connections: Vec::new(),
            error: None,
            failure: None,
            events: Vec::new(),
            at_service: None,
            server: None,
        }));
        let run = Run {
            view: view.clone(),
            stop: Arc::default(),
            cancel: Default::default(),
            limiter: Arc::new(Limiter::new(ask.opts.speed_limit)),
            saved: Arc::default(),
        };
        let work = Work {
            view: view.clone(),
            stop: run.stop.clone(),
            cancel: run.cancel.clone(),
            limiter: run.limiter.clone(),
            saved: run.saved.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name("zip files".into())
            .spawn(move || {
                let out =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work.go(rt, ask)))
                        .unwrap_or_else(|_| {
                            Err(Error::Io(Arc::new(std::io::Error::other("stopped"))))
                        });
                work.end(out);
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            let mut v = view.lock().unwrap();
            v.state = State::Failed;
            v.error = Some(e.to_string());
            v.failure = Some(Error::Io(Arc::new(e)));
        }
        run
    }

    pub fn snapshot(&self) -> Snapshot {
        self.view.lock().unwrap().clone()
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.cancel.cancel();
    }

    pub fn set_speed_limit(&self, rate: Option<u64>) {
        self.limiter.set(rate);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.limiter.get()
    }

    /// The files that became whole since this was last asked: which of [`ZipPick::files`], and
    /// where it is.
    pub fn take_saved(&self) -> Vec<(usize, PathBuf)> {
        std::mem::take(&mut *self.saved.lock().unwrap())
    }
}

/// [`Run`]'s side on its thread.
struct Work {
    view: Arc<Mutex<Snapshot>>,
    stop: Arc<AtomicBool>,
    cancel: tokio_util::sync::CancellationToken,
    limiter: Arc<Limiter>,
    saved: Arc<Mutex<Vec<(usize, PathBuf)>>>,
}

/// Make the folder `wanted`, or the first of `wanted (1)`, `wanted (2)`... that isn't there:
/// made here, it is nobody else's.
fn make_folder(wanted: &Path) -> std::io::Result<PathBuf> {
    if let Some(parent) = wanted.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut folder = wanted.to_path_buf();
    let mut n = 0;
    loop {
        match std::fs::create_dir(&folder) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                n += 1;
                let mut name = wanted.file_name().unwrap_or_default().to_owned();
                name.push(format!(" ({n})"));
                folder = wanted.with_file_name(name);
            }
            made => return made.map(|()| folder),
        }
    }
}

impl Work {
    fn go(&self, rt: tokio::runtime::Handle, mut ask: Ask) -> Result<(), Error> {
        if ask.fresh {
            if let Some(parent) = ask.folder.parent() {
                (ask.making)(parent);
            }
            ask.folder = make_folder(&ask.folder).map_err(|e| Error::Io(Arc::new(e)))?;
            self.view.lock().unwrap().file = Some(ask.folder.clone());
        }
        let folder = ask.folder.clone();
        let out = self.fetch(rt, ask);
        if out.is_err() {
            // Nothing came: no empty folder is left (one with anything in it stays).
            let _ = std::fs::remove_dir(&folder);
        }
        out
    }

    fn fetch(&self, rt: tokio::runtime::Handle, ask: Ask) -> Result<(), Error> {
        // Those an earlier run saved, still there (one deleted since comes again).
        let have: Vec<bool> = ask
            .pick
            .files
            .iter()
            .map(|f| f.saved.as_deref().is_some_and(Path::is_file))
            .collect();
        let size = ask.pick.packed();
        let there = |what: fn(&Ticked) -> u64| -> u64 {
            (ask.pick.files.iter().zip(&have))
                .filter(|(_, have)| **have)
                .map(|(f, _)| what(f))
                .sum()
        };
        let before = there(|f| f.packed);
        self.came(before, size, ConnStatus::Connecting);
        let todo: Vec<(usize, Wanted)> = (ask.pick.files.iter().enumerate())
            .filter(|(k, _)| !have[*k])
            .map(|(k, f)| {
                let wanted = Wanted {
                    name: f.name.clone(),
                    at: f.at,
                    size: f.size,
                };
                (k, wanted)
            })
            .collect();
        if todo.is_empty() {
            return Ok(());
        }
        let needed = ask.pick.unpacked().saturating_sub(there(|f| f.size));
        if let Some(v) = mdm_engine::disk::volume_of(&ask.folder)
            && v.free < needed.saturating_add(mdm_engine::disk::MARGIN)
        {
            return Err(Error::NoSpace {
                needed,
                free: v.free,
            });
        }
        // The mark of a file from the internet, as a download's own file gets it.
        let mark = ask.opts.on_file_created.clone();
        let file = RemoteFile::open(
            rt,
            ask.url,
            ask.headers,
            ask.opts,
            self.limiter.clone(),
            self.cancel.clone(),
        )?;
        if file.size() != ask.pick.archive {
            return Err(Error::FileChanged);
        }
        let reading = file.reading();
        // The archive's list, at most as long as the Preview reads one.
        reading.allow(Some(crate::dialogs::MAX_ZIP_LIST));
        let wanted: Vec<Wanted> = todo.iter().map(|(_, w)| w.clone()).collect();
        let packed: Vec<u64> = todo
            .iter()
            .map(|(k, _)| ask.pick.files[*k].packed)
            .collect();
        // What came for the files before this one, and the figure as this one began.
        let (mut done, mut from) = (before, 0);
        let mut this = 0;
        let mut on = |step: Step<'_>| match step {
            Step::Reading { which, until } => {
                reading.allow(None);
                reading.expect_until(until);
                (from, this) = (reading.came(), packed[which]);
            }
            Step::Unpacked(_) => {
                let came = (reading.came() - from).min(this);
                self.came(done + came, size, ConnStatus::Receiving);
            }
            Step::Placed { which, path } => {
                done += this;
                self.came(done, size, ConnStatus::Receiving);
                if let Some(h) = &mark {
                    (h.0)(path);
                }
                self.saved
                    .lock()
                    .unwrap()
                    .push((todo[which].0, path.to_path_buf()));
            }
        };
        mdm_extract::pick(file, &wanted, &ask.folder, Some(&self.stop), &mut on)
            .map_err(|e| why(e, &reading))
    }

    /// The figures: `done` of `size` bytes downloaded.
    fn came(&self, done: u64, size: u64, status: ConnStatus) {
        let mut v = self.view.lock().unwrap();
        v.state = State::Downloading;
        v.downloaded = done;
        v.segments = vec![SegmentView {
            start: 0,
            cursor: done.min(size),
            end: size,
        }];
        v.connections = vec![ConnView {
            id: 0,
            downloaded: done,
            status,
            speed: 0,
        }];
    }

    fn end(&self, out: Result<(), Error>) {
        let mut v = self.view.lock().unwrap();
        for c in &mut v.connections {
            c.status = ConnStatus::Finished;
        }
        match out {
            Ok(()) => {
                v.state = State::Done;
                v.downloaded = v.size.unwrap_or(v.downloaded);
            }
            Err(Error::Cancelled) => v.state = State::Cancelled,
            Err(e) => {
                v.state = State::Failed;
                v.error = Some(e.to_string());
                v.failure = Some(e);
            }
        }
    }
}

/// Why they didn't come: the network's reason when that was it, else the archive's.
fn why(e: mdm_extract::Error, reading: &Reading) -> Error {
    use mdm_extract::Error as E;
    if let Some(e) = reading.take_failure() {
        return e;
    }
    match e {
        E::Cancelled => Error::Cancelled,
        E::Io(e) => Error::Io(Arc::new(e)),
        // Listed, and not there as it was listed: another archive, or a damaged one.
        e => {
            tracing::info!("zip files: {e}");
            Error::FileChanged
        }
    }
}
