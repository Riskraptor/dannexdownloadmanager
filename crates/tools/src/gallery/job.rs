//! A gallery download as the app holds it: started, watched, its speed limit changed, stopped.

use super::*;

/// How far a gallery is, by its files (#769): the progress window's line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// Saved this run, or found already there.
    pub done: u64,
    /// The files gallery-dl listed so far; None when it downloads them all itself without
    /// listing them (started without DDM's engine, or a gallery-dl that can't list them).
    pub listed: Option<u64>,
    /// gallery-dl is still listing them.
    pub listing: bool,
    /// Of those listed, the files gallery-dl downloads itself (a video it hands to yt-dlp, a
    /// text, a file DDM's engine was refused).
    pub by_gallery_dl: u64,
}

impl Default for Progress {
    fn default() -> Self {
        Progress {
            state: State::Running,
            downloaded: 0,
            total: None,
            exact: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            missing: None,
            engine: None,
            helper: None,
            place: None,
            finishing: false,
            failure: None,
            saved: None,
            waits: None,
        }
    }
}

/// A gallery downloading into a folder.
pub struct GalleryJob {
    shared: Arc<Mutex<Shared>>,
    /// gallery-dl while it runs (listing, or downloading itself).
    child: Arc<Mutex<Option<Spawned>>>,
    stop: Arc<AtomicBool>,
    /// The gallery's own speed limit, one for all its files (#769).
    limit: Arc<Limiter>,
}

impl GalleryJob {
    /// Download `url`'s files into `folder`, the gallery's own: listed by gallery-dl and
    /// downloaded by DDM's `engine` (#769; its options' `speed_limit` is the whole gallery's),
    /// those it can't download by gallery-dl, at most `ask.rate` bytes/s; without an engine,
    /// every file by gallery-dl, as before. The folder is made, and everything else that looks
    /// at the disk done, on the job's own thread (#743): the job runs from now.
    pub fn start(
        tool: &Installed,
        url: &str,
        folder: &Path,
        ask: &Ask,
        browser: &FromBrowser,
        engine: Option<crate::streams::Engine>,
    ) -> Result<GalleryJob, ProcError> {
        proc::safe(url)?;
        // The browser's cookies and User-Agent (gallery-dl has no Referer option: left out),
        // their file written on the job's thread (#743).
        let prepared = browser.prepare(url)?;
        let agent = browser
            .user_agent
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .unwrap_or(USER_AGENT)
            .to_owned();
        let rate = match &engine {
            Some(e) => e.opts.speed_limit,
            None => ask.rate,
        };
        let job = GalleryJob {
            shared: Default::default(),
            child: Default::default(),
            stop: Default::default(),
            limit: Arc::new(Limiter::new(rate)),
        };
        let mut run = Run {
            tool: tool.clone(),
            url: url.to_owned(),
            folder: folder.to_owned(),
            ask: ask.clone(),
            theirs: Vec::new(),
            agent,
            engine,
            shared: job.shared.clone(),
            child: job.child.clone(),
            stop: job.stop.clone(),
            limit: job.limit.clone(),
        };
        let (shared, child) = (job.shared.clone(), job.child.clone());
        std::thread::spawn(move || {
            // The cookie file, written here, lives as long as the run.
            let _cookies = match prepared.write() {
                Ok((theirs, cookies)) => {
                    run.theirs = theirs;
                    cookies
                }
                Err(e) => {
                    let mut sh = shared.lock().unwrap_or_else(|p| p.into_inner());
                    sh.progress.speed = 0.0;
                    sh.progress.state = State::Failed(e.to_string());
                    return;
                }
            };
            // A panic must not leave the gallery "running" forever, nor gallery-dl behind (#79).
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || run.run())).is_err() {
                if let Some(mut s) = child.lock().unwrap_or_else(|p| p.into_inner()).take() {
                    s.kill();
                }
                let mut sh = shared.lock().unwrap_or_else(|p| p.into_inner());
                if sh.progress.state == State::Running {
                    sh.progress.speed = 0.0;
                    sh.progress.state =
                        State::Failed("the gallery download stopped on an internal error".into());
                }
            }
        });
        Ok(job)
    }

    /// DDM's engine's part alone (#769), over files listed already as gallery-dl's listing gives
    /// them, with no gallery-dl to run: for the tests of what shows a gallery (the app's rows
    /// and progress window), which have none. A file left for gallery-dl stays undownloaded.
    #[doc(hidden)]
    pub fn start_listed(
        page: &str,
        folder: &Path,
        listed: Vec<Listed>,
        engine: crate::streams::Engine,
    ) -> GalleryJob {
        let job = GalleryJob {
            shared: Default::default(),
            child: Default::default(),
            stop: Default::default(),
            limit: Arc::new(Limiter::new(engine.opts.speed_limit)),
        };
        let run = Run {
            tool: Installed {
                version: String::new(),
                exe: PathBuf::new(),
            },
            url: page.to_owned(),
            folder: folder.to_owned(),
            ask: Ask::default(),
            theirs: Vec::new(),
            agent: USER_AGENT.to_owned(),
            engine: None,
            shared: job.shared.clone(),
            child: job.child.clone(),
            stop: job.stop.clone(),
            limit: job.limit.clone(),
        };
        let (tx, rx) = mpsc::channel();
        for l in listed {
            let _ = tx.send(Line::Listed(l));
        }
        drop(tx);
        std::thread::spawn(move || {
            if let Err(e) = std::fs::create_dir_all(&run.folder) {
                return run.end_failed(format!("Cannot make the gallery's folder: {e}"));
            }
            let Ok(page) = Url::parse(&run.url) else {
                return run.end_failed("not a web address".into());
            };
            match run.fetch_listed(&engine, &page, rx) {
                None => run.end_stopped(),
                Some(_) => {
                    run.shared.lock().unwrap().listed_note();
                    run.end(true, None);
                }
            }
        });
        job
    }

    /// Its progress. Stopped only once the engine's downloads have saved where they stopped: a
    /// start again before then would find their files still held.
    pub fn progress(&self) -> Progress {
        self.shared.lock().unwrap().progress.clone()
    }

    /// How far it is by its files (#769).
    pub fn files(&self) -> Files {
        self.shared.lock().unwrap().files.clone()
    }

    /// The files saved so far this run (asked once, at the end: not every frame).
    pub fn saved(&self) -> Vec<PathBuf> {
        self.shared.lock().unwrap().files_saved.clone()
    }

    /// Every file of this gallery seen this run: saved, already there, or begun when it was
    /// stopped.
    pub fn known_files(&self) -> Vec<PathBuf> {
        self.shared.lock().unwrap().known.clone()
    }

    /// Stop: each file DDM's engine was downloading keeps where it got to (its part file and
    /// resume state: a start again continues it), gallery-dl ends with all it started; what was
    /// saved stays.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(mut s) = self.child.lock().unwrap().take() {
            s.kill();
        }
    }

    /// A new speed limit for the whole gallery (bytes/s): the engine's downloads take it at once
    /// (#769). gallery-dl downloading by itself took its limit as it started.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        self.limit.set(rate);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.limit.get()
    }

    /// gallery-dl downloads files itself now (all of them, or those DDM's engine left it): a new
    /// speed limit then takes starting it again (#708).
    pub fn helper_running(&self) -> bool {
        self.shared.lock().unwrap().helper
    }
}

impl Drop for GalleryJob {
    fn drop(&mut self) {
        self.stop();
    }
}
