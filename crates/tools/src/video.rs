//! A video download run by yt-dlp under supervision: our file name, progress read from a fixed
//! `--progress-template`, the final path from `--print after_move`. Stopping kills it; starting
//! again continues (`--continue`). Each run takes the page as looked up (`-J`), points links at
//! servers that answer ([`crate::servers`]) and downloads from that list (`--load-info-json`),
//! so a run reads the page once. A run looks the page up afresh, except the first run of a
//! download chosen in the browser's quality menu, which takes the look-up the menu was made from
//! ([`Preloaded`]): the page is then read once for the menu and the download together.
//!
//! The bytes come down through DDM's engine (#769, [`crate::streams`]): DDM chooses the formats
//! on the page at hand as yt-dlp would (`choice`, yt-dlp only for what DDM can't decide the same
//! way), with no process between the pick and the first bytes; the media servers are checked
//! beside the engine's first connections (`watch`); the engine downloads each stream into the
//! file yt-dlp looks for; then DDM joins a picture and its sound itself when nothing more is asked
//! (`finish`), else yt-dlp merges them, saves the subtitles and the metadata as after its own
//! download. What the engine can't
//! download (a live stream, RTMP…) yt-dlp downloads itself, as before; so does a part of a video,
//! and a live broadcast recorded from its start or from now ([`Take`]), which Stop keeps.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::proc::{self, ProcError};
use crate::resolve::relaxed;
use crate::servers;

mod by_engine;
mod captions;
mod choice;
mod direct_run;
mod extras;
mod failure;
mod files;
mod finish;
mod indexed;
mod lookup;
mod meter;
mod on_air;
mod pace;
mod parts;
mod record;
mod recorded;
mod settle;
mod subtitles;
mod supervise;
mod take;
mod watch;

pub use self::direct_run::DirectStart;
pub use self::extras::{Extras, covers};
pub use self::failure::*;
pub use self::files::*;
use self::indexed::rewritten;
pub(crate) use self::indexed::with_index;
pub use self::lookup::*;
pub use self::record::OnAir;
pub use self::subtitles::*;
pub use self::supervise::*;
pub use self::take::*;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::by_engine::*;
use self::choice::*;
use self::direct_run::kept_first;
use self::extras::*;
use self::finish::*;
use self::meter::*;
use self::record::*;
use self::settle::*;
use self::watch::*;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    Done(PathBuf),
    Failed(String),
    Stopped,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub state: State,
    pub downloaded: u64,
    pub total: Option<u64>,
    /// Whether `total` is the real size (#2): `Some(true)` once every stream's size is the site's
    /// own count (or the saved file's, at the end), `Some(false)` while any is an estimate,
    /// `None` until the run knows (the size the choice said stands until then).
    pub exact: Option<bool>,
    /// Bytes/s.
    pub speed: f64,
    /// Notes for the download's log, oldest first (a server swapped for another).
    pub events: Vec<(std::time::SystemTime, String)>,
    /// Saved beside the video once it is done: its subtitle files (#68).
    pub side_files: Vec<PathBuf>,
    /// Subtitles that didn't come with the video, once it is done (#68): the video is saved all
    /// the same.
    pub sub_problems: Vec<SubProblem>,
    /// The video is saved without some of it, which its site doesn't have any more: that many
    /// milliseconds (0: not known).
    pub missing: Option<u64>,
    /// While DDM's engine downloads the streams (#769): its segments, connections and server.
    pub engine: Option<crate::streams::View>,
    /// Why yt-dlp downloads this one itself (#769), once a run has found out.
    pub helper: Option<crate::streams::Helper>,
    /// The file the run goes to (`dir/<stem>.<ext>`), once [`VideoJob::begin`]'s look on the
    /// job's own thread has said it (#743); None from `start_with`, whose place was given.
    pub place: Option<PathBuf>,
    /// Its streams are all in: joined, merged or made the file asked for now (an MP3), no byte
    /// more to come. Its share and its time left mean nothing then.
    pub finishing: bool,
    /// Why it failed, for the person (`State::Failed` holds the English words, with details).
    pub failure: Option<Failure>,
    /// Its streams as this run takes them (`crate::direct::Saved`): the app keeps them with the
    /// download, and a later run goes on with them (`VideoJob::begin_saved`).
    pub saved: Option<crate::direct::Saved>,
    /// The site gives its stream out only from this moment on (seconds since 1970), waited for.
    pub waits: Option<u64>,
}

pub struct VideoJob {
    /// yt-dlp once the page is looked up (`None` before).
    child: Arc<Mutex<Option<proc::Spawned>>>,
    progress: Arc<Mutex<Progress>>,
    /// The engine's download of a stream, while one is under way (#769).
    current: Arc<crate::streams::Current>,
    /// Set by [`VideoJob::stop`]: ffmpeg's joining and converting stop with it.
    stop: Arc<AtomicBool>,
    /// Whether it records a live broadcast, and how: Stop keeps what came then.
    recording: Arc<Recording>,
}

impl VideoJob {
    /// Download `url` in format `selector` to `dir/<stem>.<ext>`; when yt-dlp downloads it by
    /// itself, at most `rate` bytes/s ([`limit_args`]). `ffmpeg` (its exe) merges separate video and audio into an MP4. `expected`: the size the
    /// choice was shown with (every stream), so the progress starts from the whole. `browser`:
    /// what the browser's request for the page carried (proc::FromBrowser). `subs`: the
    /// subtitles to save with it (#68; none for a sound alone, which has no picture to put them
    /// on). `engine`: DDM's engine, which downloads the streams yt-dlp finds (#769; its options'
    /// speed limit is the download's); without it, or for what it can't download, yt-dlp does.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        exe: &Path,
        url: &str,
        selector: &str,
        dir: &Path,
        stem: &str,
        rate: Option<u64>,
        ffmpeg: Option<&Path>,
        expected: Option<u64>,
        browser: &proc::FromBrowser,
        subs: &Subs,
        engine: Option<crate::streams::Engine>,
    ) -> Result<VideoJob, ProcError> {
        Self::start_with(
            exe,
            url,
            selector,
            dir,
            stem,
            rate,
            ffmpeg,
            expected,
            browser,
            subs,
            None,
            engine,
            &Take::default(),
        )
    }

    /// [`VideoJob::start`], the first run taking the quality menu's look-up (`preloaded`) when
    /// it is for this very choice; `take`: the whole video, a part of it, or a live broadcast
    /// recorded (yt-dlp's to download then, not the engine's).
    #[allow(clippy::too_many_arguments)]
    pub fn start_with(
        exe: &Path,
        url: &str,
        selector: &str,
        dir: &Path,
        stem: &str,
        rate: Option<u64>,
        ffmpeg: Option<&Path>,
        expected: Option<u64>,
        browser: &proc::FromBrowser,
        subs: &Subs,
        preloaded: Option<Preloaded>,
        engine: Option<crate::streams::Engine>,
        take: &Take,
    ) -> Result<VideoJob, ProcError> {
        let born = Instant::now();
        proc::safe(url)?;
        let preloaded = preloaded.filter(|p| p.selector == selector);
        let (theirs, cookies) = browser.args(url)?;
        let own = engine.clone();
        // A part or a live broadcast: yt-dlp's to download (the engine takes whole streams); so
        // are the subtitles alone.
        let engine =
            engine.filter(|_| take.is_whole() && !crate::resolve::subtitles_alone(selector));
        let mut plan = Plan::new(
            selector,
            dir,
            stem,
            rate,
            ffmpeg,
            expected,
            subs,
            &theirs,
            engine.is_some(),
            take,
        )?;
        let job = VideoJob::running(cookies.is_none(), engine.as_ref(), selector, take, ffmpeg);
        job.recording.set_place(dir, stem, "");
        plan.recording = Some(job.recording.clone());
        plan.after = After {
            ffmpeg: ffmpeg.map(Path::to_owned),
            engine: own,
            stop: job.stop.clone(),
            section: take.section,
            per_chapter: take.per_chapter,
        };
        let (exe, url) = (exe.to_owned(), url.to_owned());
        let convert = crate::resolve::audio_conversion(selector).map(|_| selector.to_owned());
        let by_engine = engine.map(|engine| ByEngine {
            engine,
            choose: plan.choose.clone(),
            pick: plan.pick.clone(),
            born,
            current: job.current.clone(),
            convert,
        });
        let (progress, child) = (job.progress.clone(), job.child.clone());
        let ran = job.recording.ran();
        std::thread::spawn(move || {
            // A recording is kept once this run is over (`Recording::keep_on_stop`).
            let _ran = ran;
            // The cookie file lives as long as the run.
            let _cookies = cookies;
            run_job(
                &exe, &url, &plan, &theirs, &progress, &child, preloaded, by_engine,
            );
        });
        Ok(job)
    }

    /// [`VideoJob::start_with`] where the file it goes to (`place`: `dir/<stem>.<ext>`) is the
    /// caller's look at the disk, run on the job's own thread as it starts, and its folder made
    /// there (#743: a sleeping hard disk, a USB drive or a network folder can take seconds to
    /// answer). The job runs from now (shown, stopped by [`VideoJob::stop`]); where it went is
    /// [`Progress::place`] once known. What is made from the place, and found wrong, ends the
    /// run with the reason ([`State::Failed`]), as `start_with` would have refused it.
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        exe: &Path,
        url: &str,
        selector: &str,
        place: impl FnOnce() -> PathBuf + Send + 'static,
        rate: Option<u64>,
        ffmpeg: Option<&Path>,
        expected: Option<u64>,
        browser: &proc::FromBrowser,
        subs: &Subs,
        preloaded: Option<Preloaded>,
        engine: Option<crate::streams::Engine>,
    ) -> Result<VideoJob, ProcError> {
        Self::begin_saved(
            exe,
            url,
            selector,
            place,
            rate,
            ffmpeg,
            expected,
            browser,
            subs,
            preloaded,
            engine,
            None,
            &Take::default(),
        )
    }

    /// [`VideoJob::begin`], going on first with what an earlier run kept (`saved`, its streams
    /// begun in pieces on the disk) without looking the page up (`kept_first`): the page is asked
    /// again only when the streams' addresses are dead. `take`: as [`VideoJob::start_with`]'s.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_saved(
        exe: &Path,
        url: &str,
        selector: &str,
        place: impl FnOnce() -> PathBuf + Send + 'static,
        rate: Option<u64>,
        ffmpeg: Option<&Path>,
        expected: Option<u64>,
        browser: &proc::FromBrowser,
        subs: &Subs,
        preloaded: Option<Preloaded>,
        engine: Option<crate::streams::Engine>,
        saved: Option<crate::direct::Saved>,
        take: &Take,
    ) -> Result<VideoJob, ProcError> {
        let born = Instant::now();
        proc::safe(url)?;
        let preloaded = preloaded.filter(|p| p.selector == selector);
        // The browser's cookie file is written on the job's own thread too (#743).
        let prepared = browser.prepare(url)?;
        let own = engine.clone();
        // A part or a live broadcast: yt-dlp's to download (the engine takes whole streams); so
        // are the subtitles alone.
        let engine =
            engine.filter(|_| take.is_whole() && !crate::resolve::subtitles_alone(selector));
        let job = VideoJob::running(
            !prepared.has_cookies(),
            engine.as_ref(),
            selector,
            take,
            ffmpeg,
        );
        let (take, recording) = (take.clone(), job.recording.clone());
        let (exe, url, selector) = (exe.to_owned(), url.to_owned(), selector.to_owned());
        let (ffmpeg, subs) = (ffmpeg.map(Path::to_owned), subs.clone());
        let (progress, child, current, stop) = (
            job.progress.clone(),
            job.child.clone(),
            job.current.clone(),
            job.stop.clone(),
        );
        let convert = crate::resolve::audio_conversion(&selector).map(|_| selector.clone());
        let ran = recording.ran();
        std::thread::spawn(move || {
            // A recording is kept once this run is over (`Recording::keep_on_stop`).
            let _ran = ran;
            // Kept as long as the run.
            let (theirs, _cookies) = match prepared.write() {
                Ok(written) => written,
                Err(e) => {
                    progress.lock().unwrap_or_else(|p| p.into_inner()).state =
                        State::Failed(e.to_string());
                    return;
                }
            };
            // A panic in the look must not leave the download "running" forever either (#79).
            let Ok(dest) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(place)) else {
                progress.lock().unwrap_or_else(|p| p.into_inner()).state =
                    State::Failed("the video download stopped on an internal error".into());
                return;
            };
            if progress.lock().unwrap_or_else(|p| p.into_inner()).state != State::Running {
                // Stopped while its place was looked for: nothing started, nothing written.
                return;
            }
            let dir = dest.parent().map(Path::to_owned).unwrap_or_default();
            let stem = dest
                .file_stem()
                .map_or_else(|| "video".to_owned(), |s| s.to_string_lossy().into_owned());
            let ext = dest
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default();
            progress.lock().unwrap_or_else(|p| p.into_inner()).place = Some(dest);
            recording.set_place(&dir, &stem, &ext);
            let _ = std::fs::create_dir_all(&dir);
            let mut plan = match Plan::new(
                &selector,
                &dir,
                &stem,
                rate,
                ffmpeg.as_deref(),
                expected,
                &subs,
                &theirs,
                engine.is_some(),
                &take,
            ) {
                Ok(plan) => plan,
                Err(e) => {
                    progress.lock().unwrap_or_else(|p| p.into_inner()).state =
                        State::Failed(e.to_string());
                    return;
                }
            };
            plan.recording = Some(recording);
            plan.after = After {
                ffmpeg: ffmpeg.clone(),
                engine: own,
                stop: stop.clone(),
                section: take.section,
                per_chapter: take.per_chapter,
            };
            let by_engine = engine.map(|engine| ByEngine {
                engine,
                choose: plan.choose.clone(),
                pick: plan.pick.clone(),
                born,
                current,
                convert,
            });
            // What an earlier run began in pieces: gone on with first, the page not asked. Not
            // with subtitles to come: they are the page's, and going on without it lost them.
            if let (Some(k), Some(b)) = (&saved, &by_engine)
                && plan.subs.retry.is_none()
                && kept_first(
                    k,
                    &dir.join(format!("{stem}.mp4")),
                    &exe,
                    &url,
                    &theirs,
                    &plan.choose,
                    b,
                    &progress,
                    &plan.after,
                )
            {
                return;
            }
            run_job(
                &exe, &url, &plan, &theirs, &progress, &child, preloaded, by_engine,
            );
        });
        Ok(job)
    }

    /// A job just started: running, nothing come yet; the log says whose cookies yt-dlp reads
    /// when the browser gave it none (`given_none`, #229), and what of the video it takes.
    fn running(
        given_none: bool,
        engine: Option<&crate::streams::Engine>,
        selector: &str,
        take: &Take,
        ffmpeg: Option<&Path>,
    ) -> VideoJob {
        // Whose cookies yt-dlp has, for the log (#229): the browser's name only, never a
        // cookie or the profile (a folder may name the person).
        let events = match proc::browser_cookies() {
            Some(b) if given_none => vec![(
                std::time::SystemTime::now(),
                format!(
                    "Cookies read from {} on this computer (Options → Sites Logins)",
                    b.browser
                ),
            )],
            _ => Vec::new(),
        };
        let mut events = events;
        let now = std::time::SystemTime::now();
        if let Some(s) = take.section {
            let to = s.end.map_or_else(|| "the end".to_owned(), clock);
            let how = if take.exact {
                "cut exactly"
            } else {
                "cut at the nearest keyframes"
            };
            events.push((
                now,
                format!("Only the part from {} to {to}, {how}", clock(s.start)),
            ));
        }
        match take.live {
            Some(LiveFrom::Start) => {
                events.push((now, "Recording the live broadcast from its start".into()))
            }
            Some(LiveFrom::Now) => {
                events.push((now, "Recording the live broadcast from now".into()))
            }
            None => {}
        }
        // yt-dlp downloads it: said from the start (the window shows a recording as one).
        let helper = if take.live.is_some() {
            Some(crate::streams::Helper::Live)
        } else {
            take.section.map(|_| crate::streams::Helper::Section)
        };
        let progress = Arc::new(Mutex::new(Progress {
            state: State::Running,
            downloaded: 0,
            total: None,
            exact: None,
            speed: 0.0,
            events,
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            missing: None,
            engine: None,
            helper,
            place: None,
            finishing: false,
            failure: None,
            saved: None,
            waits: None,
        }));
        let child: Child = Arc::new(Mutex::new(None));
        VideoJob {
            recording: Recording::new(ffmpeg, selector, take.live, progress.clone(), child.clone()),
            child,
            progress,
            current: Arc::new(crate::streams::Current::new(
                engine.and_then(|e| e.opts.speed_limit),
            )),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Its progress. Stopped only once the engine's download has saved where it stopped: a
    /// start again before then would find the stream still held. A recording stopped is
    /// finishing until its file is made (then Done).
    pub fn progress(&self) -> Progress {
        let mut p = self.progress.lock().unwrap().clone();
        let keeping = self.recording.keeping.load(Ordering::SeqCst);
        if p.state == State::Stopped && (self.current.busy() || keeping) {
            p.state = State::Running;
            p.speed = 0.0;
            p.finishing |= keeping;
        }
        p
    }

    /// It records a live broadcast: stopped, it ends, kept as it is; never
    /// started again for a new speed limit (that would end the recording).
    pub fn is_recording(&self) -> bool {
        self.recording.on()
    }

    /// A live broadcast being recorded: for how long so far, once its file is on the disk (None
    /// for any other download, and once it has ended or is being kept).
    pub fn recording_for(&self) -> Option<Duration> {
        let for_ = self.recording.on().then(|| self.recording.running_for())?;
        let p = self.progress.lock().unwrap();
        for_.filter(|_| p.state == State::Running && !p.finishing)
    }

    /// How a live broadcast's recording goes: the gaps in it, and whether it waits for the
    /// broadcast to be back (nothing of either for any other download).
    pub fn on_air(&self) -> OnAir {
        self.recording.on_air()
    }

    /// How long the site still has it wait before it gives the stream out.
    pub fn waits_for(&self) -> Option<Duration> {
        let p = self.progress.lock().unwrap();
        crate::streams::left(p.waits).filter(|_| p.state == State::Running)
    }

    /// Its streams as this run takes them ([`Progress::saved`]), for the download to keep.
    pub fn saved(&self) -> Option<crate::direct::Saved> {
        self.progress.lock().unwrap().saved.clone()
    }

    /// Whether its total is the real size ([`Progress::exact`]), read without copying its
    /// progress.
    pub fn size_exact(&self) -> Option<bool> {
        self.progress.lock().unwrap().exact
    }

    /// Stop (the partial file stays; starting again continues it). A live broadcast being
    /// recorded ends instead, what came kept as a file that plays (Done with it).
    pub fn stop(&self) {
        let running = {
            let mut p = self.progress.lock().unwrap();
            let running = p.state == State::Running;
            p.state = State::Stopped;
            running
        };
        self.stop.store(true, Ordering::SeqCst);
        self.current.cancel();
        if let Some(s) = self.child.lock().unwrap().as_mut() {
            s.kill();
        }
        if running && self.recording.on() {
            self.recording.keep_on_stop(self.child.clone());
        }
    }

    /// A new speed limit (bytes/s): the engine's download takes it at once (#769). yt-dlp
    /// downloading by itself took its limit as it started.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        self.current.set_limit(rate);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.current.limit()
    }

    /// Why yt-dlp downloads this one itself (#769: a live stream, RTMP…), as far as known: a new
    /// speed limit then takes starting it again.
    pub fn helper(&self) -> Option<crate::streams::Helper> {
        self.progress.lock().unwrap().helper.clone()
    }
}

#[cfg(test)]
mod tests;
