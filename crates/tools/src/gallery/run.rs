//! A gallery download's own thread: gallery-dl's listing and DDM's engine's downloads of it, then
//! gallery-dl for what is left, and the run's end.

use super::*;

/// How often the engine's downloads of a gallery's files are looked at.
const TICK: Duration = Duration::from_millis(150);

/// A gallery download's own thread: what it was asked for, and what it shares with its
/// [`GalleryJob`].
pub(super) struct Run {
    pub(super) tool: Installed,
    pub(super) url: String,
    pub(super) folder: PathBuf,
    pub(super) ask: Ask,
    /// The browser's arguments for gallery-dl (`FromBrowser::args`).
    pub(super) theirs: Vec<String>,
    /// The User-Agent gallery-dl asks with (the browser's, else DDM's): the engine's too.
    pub(super) agent: String,
    pub(super) engine: Option<crate::streams::Engine>,
    pub(super) shared: Arc<Mutex<Shared>>,
    pub(super) child: Arc<Mutex<Option<Spawned>>>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) limit: Arc<Limiter>,
}

/// How gallery-dl's listing, and the engine's downloads of what it listed, ended (#769).
enum Listing {
    /// Listed: the files left for gallery-dl (`Shared::left`), and what gallery-dl said when it
    /// couldn't list every file.
    Done {
        left: usize,
        failure: Option<String>,
    },
    /// This gallery-dl can't list the files for the engine (why, for the log; empty when it
    /// wasn't asked): it downloads them all itself.
    Unable(String),
    Stopped,
    Failed(String),
}

/// What the engine's part saw of gallery-dl's listing (#769, `Run::fetch_listed`).
#[derive(Default)]
pub(super) struct Seen {
    /// A file came with its address (gallery-dl can list them for the engine).
    listed_any: bool,
    /// Files it printed as it would save them, without their listing.
    unlisted: usize,
}

/// How a run of gallery-dl downloading by itself ended.
enum Pass {
    /// It ended: whether it said all went well, and what it said.
    Ended {
        ok: bool,
        failure: String,
    },
    Stopped,
    Failed(String),
}

impl Run {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn note(&self, text: String) {
        self.shared.lock().unwrap().note(text);
    }

    pub(super) fn run(self) {
        if let Err(e) = std::fs::create_dir_all(&self.folder) {
            return self.end_failed(format!("Cannot make the gallery's folder: {e}"));
        }
        let listing = match &self.engine {
            Some(engine) if Accepts::of(&self.tool.version).listing => self.list_and_fetch(engine),
            _ => Listing::Unable(String::new()),
        };
        let (listed, failure) = match listing {
            Listing::Stopped => return self.end_stopped(),
            Listing::Failed(e) => return self.end_failed(e),
            Listing::Done { left: 0, failure } => return self.end(true, failure),
            Listing::Done { failure, .. } => (true, failure),
            Listing::Unable(why) => {
                if !why.is_empty() {
                    self.note(why);
                }
                (false, None)
            }
        };
        // The rate it was started with (#708: the lower of the gallery's limit and its share of
        // the limit for all downloads), unless the gallery's own limit is lower now.
        let rate = match (self.ask.rate, self.limit.get()) {
            (Some(a), Some(l)) => Some(a.min(l)),
            (a, l) => a.or(l),
        };
        match self.gallery_dl_downloads(rate, listed) {
            Pass::Stopped => self.end_stopped(),
            // Not started: what DDM's engine saved stays saved, and is said so.
            Pass::Failed(e) => self.end(listed, Some(e)),
            Pass::Ended { ok, failure: said } => {
                self.end(listed, failure.or_else(|| (!ok).then_some(said)))
            }
        }
    }

    /// gallery-dl just started: held where Stop finds it, its output for the caller. None when
    /// Stop came meanwhile (it is ended).
    fn hold(&self, mut spawned: Spawned) -> Option<impl std::io::Read + Send + use<>> {
        let stdout = spawned.child.stdout.take().expect("piped");
        let mut slot = self.child.lock().unwrap();
        if self.stopped() {
            spawned.kill();
            return None;
        }
        *slot = Some(spawned);
        Some(proc::reading(stdout, proc::has_ended(&self.child)))
    }

    /// gallery-dl's end: its exit code and what it said. None when Stop ended it. Polled with
    /// the lock free in between, so Stop never waits on it.
    fn exit(&self) -> Option<(Option<i32>, String)> {
        loop {
            let mut slot = self.child.lock().unwrap();
            let s = slot.as_mut()?;
            match s.child.try_wait() {
                Ok(Some(st)) => {
                    let s = slot.take()?;
                    drop(slot);
                    return Some((st.code(), s.failure().to_string()));
                }
                Ok(None) => {}
                Err(e) => {
                    slot.take();
                    return Some((None, e.to_string()));
                }
            }
            drop(slot);
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Listed file `path` is gallery-dl's to download (#769), and why: said in the log for the
    /// first few.
    pub(super) fn leave(&self, path: PathBuf, why: Why) {
        let mut sh = self.shared.lock().unwrap();
        sh.files.by_gallery_dl += 1;
        if sh.left.len() < NOTED {
            sh.note(format!(
                "{}: the helper program downloads it itself ({})",
                file_name(&path),
                why.english()
            ));
        }
        sh.left.push(path);
    }

    /// gallery-dl lists the gallery's files, and DDM's engine downloads them as they come,
    /// several at once (#769); a file the engine can't download is left to gallery-dl.
    fn list_and_fetch(&self, engine: &crate::streams::Engine) -> Listing {
        let Ok(page) = Url::parse(&self.url) else {
            return Listing::Failed("not a web address".into());
        };
        let accepts = Accepts::of(&self.tool.version);
        let mut ours = listing_args(&self.folder, &self.ask);
        ours.extend(browser_args(self.theirs.clone(), accepts));
        let spawned = match proc::gallery_dl(&self.tool, &ours, &self.url)
            .and_then(|cmd| proc::spawn(cmd, "gallery-dl"))
        {
            Ok(s) => s,
            Err(e) => return Listing::Failed(e.to_string()),
        };
        let Some(stdout) = self.hold(spawned) else {
            return Listing::Stopped;
        };
        let (tx, rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            lines(stdout, |l| {
                let _ = tx.send(l);
            })
        });
        let seen = self.fetch_listed(engine, &page, rx);
        let _ = reader.join();
        let ended = self.exit();
        let (Some(seen), Some((code, said)), false) = (seen, ended, self.stopped()) else {
            return Listing::Stopped;
        };
        let mut sh = self.shared.lock().unwrap();
        let n = sh.files.listed.unwrap_or(0);
        // argparse's exit code: an option this release doesn't know (`--print` before 1.27.7).
        if !seen.listed_any && code == Some(2) {
            sh.files = Files::default();
            sh.left.clear();
            return Listing::Unable(format!(
                "The files can't be listed for DDM's downloader ({said}): the helper program downloads them itself"
            ));
        }
        // It printed the files it would save, but none's address: it downloads them itself.
        if !seen.listed_any && seen.unlisted > 0 {
            sh.files = Files::default();
            sh.left.clear();
            return Listing::Unable(
                "No address was listed for DDM's downloader: the helper program downloads the files itself"
                    .into(),
            );
        }
        if n == 0 && code != Some(0) {
            return Listing::Failed(said);
        }
        let left = sh.listed_note();
        let failure = (code != Some(0)).then(|| {
            sh.note(format!("Not every file could be listed: {said}"));
            said
        });
        Listing::Done { left, failure }
    }

    /// DDM's engine downloads the files gallery-dl lists (`rx`, its lines as it prints them)
    /// into the gallery's folder, as they come, several at once, until they are all in (#769):
    /// a file already there is counted, one the engine can't download left to gallery-dl. What
    /// it saw of the listing; None when Stop came (each file under way keeps where it got to).
    pub(super) fn fetch_listed(
        &self,
        engine: &crate::streams::Engine,
        page: &Url,
        rx: mpsc::Receiver<Line>,
    ) -> Option<Seen> {
        self.shared.lock().unwrap().files = Files {
            listed: Some(0),
            listing: true,
            ..Files::default()
        };
        let mut fetch = Fetch::new(engine, &self.limit, &self.agent);
        let mut queue: VecDeque<EngineFile> = VecDeque::new();
        // The places listed (`key`), and the path of the file listed last: the line gallery-dl
        // prints for it once "saved" follows its listing.
        let mut places: HashSet<String> = HashSet::new();
        let mut last: Option<PathBuf> = None;
        let mut seen = Seen::default();
        let mut reading = true;
        loop {
            while reading {
                let line = match rx.try_recv() {
                    Ok(line) => line,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        reading = false;
                        self.shared.lock().unwrap().files.listing = false;
                        break;
                    }
                };
                match line {
                    Line::Listed(l) => {
                        seen.listed_any = true;
                        last = Some(l.path.clone());
                        let file = classify(&l, &self.folder, page);
                        let place = file
                            .as_ref()
                            .map_or_else(|_| key(&l.path), |f| key(&f.dest));
                        // Listed twice: gallery-dl would find the first there by then.
                        if !places.insert(place) {
                            continue;
                        }
                        if let Some(n) = self.shared.lock().unwrap().files.listed.as_mut() {
                            *n += 1;
                        }
                        match file {
                            Ok(f) => queue.push_back(f),
                            Err(why) => self.leave(l.path, why),
                        }
                    }
                    Line::There(p) => {
                        if places.insert(key(&p)) {
                            let mut sh = self.shared.lock().unwrap();
                            if let Some(n) = sh.files.listed.as_mut() {
                                *n += 1;
                            }
                            sh.there(p);
                        }
                    }
                    // The file listed last, as gallery-dl says it "saved" it; else one it
                    // printed without its listing (`--print` failed for it).
                    Line::Saved(p) if last.as_ref() == Some(&p) => last = None,
                    Line::Saved(p) => {
                        if places.insert(key(&p)) {
                            seen.unlisted += 1;
                            if let Some(n) = self.shared.lock().unwrap().files.listed.as_mut() {
                                *n += 1;
                            }
                            self.leave(p, Why::Unlisted);
                        }
                    }
                }
            }
            if self.stopped() {
                let stopped = fetch.stop();
                self.shared.lock().unwrap().known.extend(stopped);
                return None;
            }
            fetch.start_more(&mut queue, self);
            fetch.poll(self);
            fetch.report(&self.shared);
            if !reading && queue.is_empty() && fetch.running.is_empty() {
                break;
            }
            std::thread::sleep(TICK);
        }
        let mut sh = self.shared.lock().unwrap();
        sh.progress.speed = 0.0;
        sh.progress.engine = None;
        Some(seen)
    }

    /// gallery-dl downloads the gallery's files itself, at most `rate` bytes/s: all of them, or
    /// those DDM's engine left it (`listed`), skipping every file already there. After a
    /// listing, only its lines naming a file left to it are counted: the others are DDM's,
    /// counted already, and a line naming one in a way DDM doesn't know (a release writing the
    /// console's code page) is left to the look on the disk at the end (`end`).
    fn gallery_dl_downloads(&self, rate: Option<u64>, listed: bool) -> Pass {
        let mut ours = download_args(&self.folder, &self.ask, rate);
        ours.extend(browser_args(
            self.theirs.clone(),
            Accepts::of(&self.tool.version),
        ));
        let spawned = match proc::gallery_dl(&self.tool, &ours, &self.url)
            .and_then(|cmd| proc::spawn(cmd, "gallery-dl"))
        {
            Ok(s) => s,
            Err(e) => return Pass::Failed(e.to_string()),
        };
        let base = {
            let mut sh = self.shared.lock().unwrap();
            sh.helper = true;
            sh.progress.engine = None;
            sh.bytes
        };
        let Some(stdout) = self.hold(spawned) else {
            return Pass::Stopped;
        };
        let started = Instant::now();
        let only: Option<HashSet<String>> = listed.then(|| {
            self.shared
                .lock()
                .unwrap()
                .left
                .iter()
                .map(|p| key(p))
                .collect()
        });
        lines(stdout, |line| {
            if let (Some(only), Line::Saved(p) | Line::There(p)) = (&only, &line)
                && !only.contains(&key(p))
            {
                return;
            }
            // The disk asked before the lock is taken (the window reads the progress under it).
            let size = match &line {
                Line::Saved(p) => std::fs::metadata(p).map_or(0, |m| m.len()),
                _ => 0,
            };
            let mut sh = self.shared.lock().unwrap();
            match line {
                Line::Saved(p) => sh.saved(p, size, true),
                Line::There(p) => sh.there(p),
                Line::Listed(_) => {}
            }
            sh.progress.downloaded = sh.bytes;
            let secs = started.elapsed().as_secs_f64().max(0.5);
            sh.progress.speed = (sh.bytes - base) as f64 / secs;
        });
        let ended = self.exit();
        if self.stopped() {
            return Pass::Stopped;
        }
        match ended {
            Some((code, failure)) => Pass::Ended {
                ok: code == Some(0),
                failure,
            },
            None => Pass::Stopped,
        }
    }

    /// The run's end: what was saved said in the log, and its state: done (when files failed,
    /// the others are saved, and said so; starting it again tries those only), else failed.
    pub(super) fn end(&self, listed: bool, failure: Option<String>) {
        // The files left to gallery-dl that its lines didn't name as listed (a release older
        // than 1.25.0 writes the console's code page, `?` for a name in another script): looked
        // for on the disk, outside the lock, and counted as saved when there.
        let unnamed: Vec<PathBuf> = {
            let sh = self.shared.lock().unwrap();
            sh.left
                .iter()
                .filter(|p| !sh.counted.contains(&key(p)))
                .cloned()
                .collect()
        };
        let found: Vec<(PathBuf, u64)> = unnamed
            .into_iter()
            .filter_map(|p| {
                let m = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
                Some((p, m.len()))
            })
            .collect();
        let mut sh = self.shared.lock().unwrap();
        for (p, size) in found {
            sh.saved(p, size, true);
        }
        sh.progress.speed = 0.0;
        sh.progress.engine = None;
        sh.helper = false;
        sh.files.listing = false;
        let (saved, there, by_helper) = (sh.saved, sh.there, sh.by_helper);
        let missing = sh
            .left
            .iter()
            .filter(|p| !sh.counted.contains(&key(p)))
            .count();
        let line = if listed && by_helper > 0 {
            format!(
                "Saved {saved} files ({there} already there); the helper program downloaded {by_helper} of them itself"
            )
        } else if listed {
            format!("Saved {saved} files ({there} already there)")
        } else {
            format!("The helper program saved {saved} files ({there} already there)")
        };
        sh.note(line);
        let failure = failure
            .or_else(|| (missing > 0).then(|| format!("{missing} files couldn't be downloaded")));
        sh.progress.state = match failure {
            None => State::Done(self.folder.clone()),
            Some(f) if saved + there > 0 => {
                sh.note(format!("Some files failed: {f}"));
                State::Done(self.folder.clone())
            }
            Some(f) => State::Failed(f),
        };
    }

    pub(super) fn end_stopped(&self) {
        let mut sh = self.shared.lock().unwrap();
        sh.progress.speed = 0.0;
        sh.progress.engine = None;
        sh.helper = false;
        sh.files.listing = false;
        sh.progress.state = State::Stopped;
    }

    pub(super) fn end_failed(&self, why: String) {
        let mut sh = self.shared.lock().unwrap();
        sh.progress.speed = 0.0;
        sh.progress.engine = None;
        sh.helper = false;
        sh.files.listing = false;
        sh.progress.state = State::Failed(why);
    }
}
