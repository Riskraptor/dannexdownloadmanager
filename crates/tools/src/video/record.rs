//! A live broadcast recorded (take.rs): how long it has recorded, how much is on the disk so far,
//! and Stop keeping what came as a file that plays. yt-dlp records a live broadcast into
//! `<stem>.<ext>.part` (an MPEG transport stream: ffmpeg writes a live HLS one so, playable as it
//! grows) or, from its start, a picture's and a sound's parts (`<stem>.f<id>.<ext>.part`) it
//! merges at the end. Stopped, yt-dlp never gets there: DDM makes the file itself, as it does of
//! what several runs recorded (recorded.rs).

use super::recorded::{
    ARGS, Holds, Kept, Runs, bytes, finished_aside, keep, put_aside, unconverted,
};
use super::*;

/// A job as the recording of a live broadcast: from its start when one was asked for
/// ([`Take::live`]), or once its page turns out to be one.
pub(super) struct Recording {
    /// It is one.
    on: AtomicBool,
    progress: Arc<Mutex<Progress>>,
    since: Mutex<Instant>,
    ffmpeg: Option<PathBuf>,
    /// What its choice saves: all of it, or the sound alone.
    holds: Mutex<Holds>,
    /// Where it goes (folder, stem), once known.
    place: Mutex<Option<(PathBuf, String)>>,
    /// Stop asked to keep it: the file is being made.
    pub(super) keeping: AtomicBool,
    /// The job's run is over (its thread let go of [`Ran`]): nothing more of it can touch the
    /// download's state, so keeping may begin.
    over: Arc<AtomicBool>,
    /// Its file is on the disk, if still empty: it records.
    begun: AtomicBool,
    /// The last run holds all of the broadcast: recorded from its start, or put online whole once
    /// it was over.
    holds_all: AtomicBool,
    /// DDM went on with it by itself after a run ended ([`on_air`]).
    went_on: AtomicBool,
    /// The file the last run finished though nothing says yet that the broadcast is over, and the
    /// subtitles that didn't come with it.
    finished: Mutex<Option<PathBuf>>,
    problems: Mutex<Vec<SubProblem>>,
    /// The formats the last run recorded (`137+251 1920x1080`).
    took: Mutex<String>,
    /// When the last run began, and how much was recorded by then.
    run: Mutex<Option<(Instant, u64)>>,
    /// Broken off: since when, and how much was recorded by then. None once more comes.
    broken: Mutex<Option<(Instant, u64)>>,
    /// How much is recorded, and since when it is that much.
    grew: Mutex<(u64, Instant)>,
    /// The last run was ended for nothing more coming of it ([`on_air::still`]).
    stood: AtomicBool,
    /// The helper that records, for ending it then.
    child: Child,
    /// How often it broke off and went on.
    gaps: std::sync::atomic::AtomicU32,
    /// What it was kept as. Held while that is made: the end of the broadcast and a Stop at the
    /// same moment make it once.
    kept: Mutex<Option<Kept>>,
}

/// How a live broadcast's recording goes ([`VideoJob::on_air`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnAir {
    /// How often it broke off and went on.
    pub gaps: u32,
    /// It waits for the broadcast to be back.
    pub waiting: bool,
}

/// Held by a job's run thread: dropped (however the run ends), the run is over.
pub(super) struct Ran(Arc<AtomicBool>);

impl Drop for Ran {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Recording {
    /// `from`: a live broadcast was asked for, recorded from there; `selector`: the choice made.
    pub(super) fn new(
        ffmpeg: Option<&Path>,
        selector: &str,
        from: Option<LiveFrom>,
        progress: Arc<Mutex<Progress>>,
        child: Child,
    ) -> Arc<Recording> {
        let rec = Arc::new(Recording {
            on: AtomicBool::new(false),
            progress,
            since: Mutex::new(Instant::now()),
            ffmpeg: ffmpeg.map(Path::to_owned),
            holds: Mutex::new(Holds::of(selector, "")),
            place: Mutex::new(None),
            keeping: AtomicBool::new(false),
            over: Arc::new(AtomicBool::new(false)),
            begun: AtomicBool::new(false),
            holds_all: AtomicBool::new(from == Some(LiveFrom::Start)),
            went_on: AtomicBool::new(false),
            finished: Mutex::new(None),
            problems: Mutex::default(),
            took: Mutex::default(),
            run: Mutex::new(None),
            broken: Mutex::new(None),
            grew: Mutex::new((0, Instant::now())),
            stood: AtomicBool::new(false),
            child,
            gaps: Default::default(),
            kept: Mutex::new(None),
        });
        if from.is_some() {
            rec.turn_on();
        }
        rec
    }

    /// Whether the download is a live broadcast's recording.
    pub(super) fn on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    /// The download is a live broadcast: Stop keeps what came from now on.
    pub(super) fn turn_on(self: &Arc<Self>) {
        if !self.on.swap(true, Ordering::SeqCst) {
            let mut p = self.progress.lock().unwrap_or_else(|p| p.into_inner());
            p.helper = Some(crate::streams::Helper::Live);
            drop(p);
            self.follow();
        }
    }

    /// For how long it has recorded. None: nothing on the disk yet.
    pub(super) fn running_for(&self) -> Option<Duration> {
        let since = *self.since.lock().unwrap_or_else(|p| p.into_inner());
        self.begun.load(Ordering::SeqCst).then(|| since.elapsed())
    }

    /// For the job's run thread to hold while it runs.
    pub(super) fn ran(&self) -> Ran {
        Ran(self.over.clone())
    }

    /// It goes to `dir/<stem>.<ext>` (`ext` empty: not said).
    pub(super) fn set_place(&self, dir: &Path, stem: &str, ext: &str) {
        let mut holds = self.holds.lock().unwrap_or_else(|p| p.into_inner());
        if *holds == Holds::All {
            *holds = Holds::of("", ext);
        }
        drop(holds);
        *self.place.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((dir.to_owned(), stem.to_owned()));
    }

    /// Before a run of yt-dlp with `ours` on the page `info`: what an earlier one recorded is put
    /// aside ([`put_aside`], [`finished_aside`]). The arguments for this one: it doesn't hang on
    /// a request ([`on_air::steady`]), and DDM finishes its file ([`ARGS`], [`unconverted`]; not
    /// without ffmpeg). None: stopped while its page was looked up, and its parts are being made
    /// into its file, or were.
    pub(super) fn begin_run(
        &self,
        ours: Vec<String>,
        info: &Value,
    ) -> Result<Option<Vec<String>>, String> {
        if self.progress.lock().unwrap().state != State::Running {
            return Ok(None);
        }
        // What is put aside isn't taken for more recorded ([`Recording::follow`]).
        let mut broken = locked(&self.broken);
        if let Some((dir, stem)) = self.place() {
            let mut finished = locked(&self.finished);
            let mut aside = 0;
            if let Some(file) = finished.as_ref().filter(|f| f.is_file()) {
                finished_aside(&dir, &stem, file)?;
                aside += 1;
            }
            *finished = None;
            drop(finished);
            aside += put_aside(&dir, &stem)?;
            if aside > 0 {
                note(
                    &self.progress,
                    "What was recorded before is kept, and joined with the rest at the end".into(),
                );
            }
        }
        let held = self.held();
        if let Some((_, had)) = broken.as_mut() {
            *had = held;
        }
        drop(broken);
        self.stood.store(false, Ordering::SeqCst);
        *locked(&self.run) = Some((Instant::now(), held));
        let mut ours = ours;
        ours.extend(on_air::steady(info));
        if self.ffmpeg.is_none() {
            return Ok(Some(ours));
        }
        let mut ours = unconverted(ours);
        ours.extend(ARGS.map(String::from));
        Ok(Some(ours))
    }

    /// All that is recorded so far, in bytes.
    fn held(&self) -> u64 {
        let parts = self.place().and_then(|(dir, stem)| bytes(&dir, &stem));
        let finished = locked(&self.finished)
            .as_ref()
            .and_then(|f| std::fs::metadata(f).ok());
        parts.unwrap_or(0) + finished.map_or(0, |m| m.len())
    }

    /// A run ended well, its file `file`: kept as it is until the page says whether the
    /// broadcast is over.
    pub(super) fn finished(&self, file: PathBuf, problems: Vec<SubProblem>) {
        *locked(&self.finished) = Some(file);
        locked(&self.problems).extend(problems);
    }

    /// The subtitles that didn't come with it.
    pub(super) fn problems(&self) -> Vec<SubProblem> {
        locked(&self.problems).clone()
    }

    /// The formats a run recorded.
    pub(super) fn took(&self, formats: Option<&str>) {
        if let Some(f) = formats {
            *locked(&self.took) = f.to_owned();
        }
    }

    /// For how long the last run recorded (zero: nothing came), and whether anything is
    /// recorded, by it or before.
    pub(super) fn last_run(&self) -> (Duration, bool) {
        let held = self.held();
        let grew = *locked(&self.grew);
        let ran = locked(&self.run)
            .take()
            .filter(|(_, had)| held > *had)
            .map_or(Duration::ZERO, |(began, _)| match grew.0 == held {
                // Not the time it stood still.
                true => grew.1.saturating_duration_since(began),
                false => began.elapsed(),
            });
        (ran, held > 0)
    }

    /// Why the last run ended: its own `error`, or that DDM ended it ([`Recording::watch`]).
    pub(super) fn why(&self, error: String) -> String {
        if self.stood.swap(false, Ordering::SeqCst) {
            return format!("{} {} s", on_air::NOTHING_CAME, on_air::still().as_secs());
        }
        error
    }

    /// `held` is recorded now. A run nothing more comes of, though its broadcast is on the air
    /// (its pieces refused one after another, a connection that hangs where the helper has no
    /// time-out for it), is ended, and the broadcast looked up again as after any other trouble.
    /// Not one recorded from its start: it waits for pieces while the broadcast ends.
    fn watch(&self, held: u64, finishing: bool) {
        let since = {
            let mut grew = locked(&self.grew);
            if grew.0 != held {
                *grew = (held, Instant::now());
            }
            grew.1
        };
        let Some((began, _)) = *locked(&self.run) else {
            return;
        };
        if finishing || self.holds_all() || since.max(began).elapsed() < on_air::still() {
            return;
        }
        if let Some(run) = locked(&self.child).as_mut()
            && !self.stood.swap(true, Ordering::SeqCst)
        {
            run.kill();
        }
    }

    /// Its broadcast broke off, and DDM goes on with it by itself.
    pub(super) fn broke_off(&self) {
        self.went_on.store(true, Ordering::SeqCst);
        let held = self.held();
        let grew = *locked(&self.grew);
        let since = if grew.0 == held {
            grew.1
        } else {
            Instant::now()
        };
        locked(&self.broken).get_or_insert((since, held));
    }

    /// Whether DDM went on with it by itself.
    pub(super) fn went_on(&self) -> bool {
        self.went_on.load(Ordering::SeqCst)
    }

    /// Whether the last run holds all of the broadcast ([`Runs::LastHoldsAll`]).
    pub(super) fn holds_all(&self) -> bool {
        self.holds_all.load(Ordering::SeqCst)
    }

    /// How it goes.
    pub(super) fn on_air(&self) -> OnAir {
        OnAir {
            gaps: self.gaps.load(Ordering::SeqCst),
            waiting: locked(&self.broken).is_some(),
        }
    }

    /// Whether a broadcast DDM goes on with by itself is over after all: its page `info` says so,
    /// or the list of pieces recorded does ([`on_air::closed`]). What it put online then is
    /// another download, not the rest of this one.
    pub(super) fn is_over(&self, info: &Value, engine: Option<&crate::streams::Engine>) -> bool {
        if !self.went_on() || self.holds_all() {
            return false;
        }
        let took = locked(&self.took).clone();
        !crate::streams::is_live(info) || engine.is_some_and(|e| on_air::closed(info, &took, e))
    }

    /// The page as this run looked it up: a broadcast on the air is recorded however the download
    /// was started; one that is over is there whole, if at all.
    pub(super) fn page(self: &Arc<Self>, info: &serde_json::Value) {
        let live = info.get("is_live").and_then(|l| l.as_bool());
        let status = info.get("live_status").and_then(|s| s.as_str());
        let part = self.progress.lock().unwrap().helper == Some(crate::streams::Helper::Section);
        if (live == Some(true) || status == Some("is_live")) && !part {
            self.turn_on();
        } else if live == Some(false)
            || matches!(status, Some("was_live" | "post_live" | "not_live"))
        {
            self.holds_all.store(true, Ordering::SeqCst);
        }
    }

    /// What was recorded made into its file ([`keep`]); `ended`: the one yt-dlp made as the
    /// broadcast ended.
    pub(super) fn keep(&self, ended: Option<PathBuf>) -> Result<Kept, String> {
        let mut made = self.kept.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(kept) = made.clone() {
            return Ok(kept);
        }
        let Some((dir, stem)) = self.place() else {
            return Err("nothing was recorded".to_owned());
        };
        let how = if self.holds_all.load(Ordering::SeqCst) {
            Runs::LastHoldsAll
        } else {
            Runs::Follow
        };
        let holds = self.holds.lock().unwrap_or_else(|p| p.into_inner()).clone();
        // The file a run finished, not recorded on since.
        let ended = ended.or_else(|| locked(&self.finished).clone().filter(|f| f.is_file()));
        let kept = keep(&dir, &stem, self.ffmpeg.as_deref(), ended, how, &holds)?;
        *made = Some(kept.clone());
        Ok(kept)
    }

    fn place(&self) -> Option<(PathBuf, String)> {
        self.place.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// While it records: the recorded bytes on the disk as the download's progress, yt-dlp's own
    /// count being ffmpeg's (often none). Ends with the run.
    fn follow(self: &Arc<Self>) {
        let (rec, progress) = (self.clone(), self.progress.clone());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(700));
                if rec.keeping.load(Ordering::SeqCst) {
                    return;
                }
                let on_disk = rec.place().and_then(|(dir, stem)| bytes(&dir, &stem));
                if on_disk.is_some() && !rec.begun.swap(true, Ordering::SeqCst) {
                    *rec.since.lock().unwrap_or_else(|p| p.into_inner()) = Instant::now();
                }
                // Broken off, and more comes again. (Counted under the lock: what a new run puts
                // aside meanwhile isn't more.)
                let (held, back) = {
                    let mut broken = locked(&rec.broken);
                    let held = rec.held();
                    let back = broken.filter(|(_, had)| held > *had);
                    let gap = back.filter(|(_, had)| *had > 0);
                    if gap.is_some() {
                        rec.gaps.fetch_add(1, Ordering::SeqCst);
                    }
                    if back.is_some() {
                        *broken = None;
                    }
                    (held, gap)
                };
                let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
                if p.state != State::Running {
                    return;
                }
                if let Some((since, _)) = back {
                    p.events.push((
                        std::time::SystemTime::now(),
                        format!(
                            "Recording again after {} s: some of that time may be missing there, or a few seconds be there twice",
                            since.elapsed().as_secs().max(1)
                        ),
                    ));
                }
                if let Some(n) = on_disk
                    && n > p.downloaded
                {
                    p.downloaded = n;
                }
                let finishing = p.finishing;
                drop(p);
                rec.watch(held, finishing);
            }
        });
    }

    /// Stop: yt-dlp is ended (by the caller), then the parts it recorded become one file that
    /// plays ([`keep`]), on a thread of its own: the download ends Done with it, or Failed when
    /// nothing came. Its progress says "finishing" meanwhile (`VideoJob::progress`).
    pub(super) fn keep_on_stop(self: &Arc<Self>, child: Child) {
        self.keeping.store(true, Ordering::SeqCst);
        let (rec, progress) = (self.clone(), self.progress.clone());
        std::thread::spawn(move || {
            // The run sees the stop and ends first: it must not take the download's end for a
            // failure of its own. Then yt-dlp and the ffmpeg it started let go of the parts.
            let end = Instant::now() + Duration::from_secs(20);
            while Instant::now() < end && !rec.over.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end
                && child
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                    .is_some_and(|s| matches!(s.child.try_wait(), Ok(None)))
            {
                std::thread::sleep(Duration::from_millis(100));
            }
            let kept = rec.keep(None);
            let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
            p.speed = 0.0;
            p.finishing = false;
            match kept {
                Ok(kept) => {
                    let after =
                        crate::video::clock(rec.running_for().unwrap_or_default().as_secs());
                    let how = if kept.as_it_was {
                        "; in the broadcast's own quality"
                    } else {
                        ""
                    };
                    p.events.push((
                        std::time::SystemTime::now(),
                        format!("Recording stopped after {after}{how}"),
                    ));
                    done(&mut p, kept);
                }
                Err(e) => {
                    p.events
                        .push((std::time::SystemTime::now(), format!("Failed: {e}")));
                    p.failure = Some(failure_of(&e));
                    p.state = State::Failed(e);
                }
            }
            rec.keeping.store(false, Ordering::SeqCst);
        });
    }
}

/// What a lock holds, whatever became of the thread that held it.
fn locked<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|p| p.into_inner())
}

/// A broadcast recorded from its start that ended by itself, saved by yt-dlp as `file`: checked,
/// and what earlier runs recorded kept beside it.
pub(super) fn ended(
    rec: &Recording,
    file: PathBuf,
    problems: Vec<SubProblem>,
    progress: &Mutex<Progress>,
) {
    progress.lock().unwrap().finishing = true;
    let kept = rec.keep(Some(file.clone())).unwrap_or_else(|e| {
        note(progress, e);
        Kept {
            file,
            ..Default::default()
        }
    });
    let mut p = progress.lock().unwrap();
    if p.state != State::Stopped {
        p.sub_problems = problems;
        done(&mut p, kept);
    }
}

/// The recording `rec` is over (`last`: why): what was recorded is the download, not a failure.
/// Whether there was something.
pub(super) fn over(rec: &Recording, last: &str, progress: &Mutex<Progress>) -> bool {
    let over = super::recorded::broadcast_over(last);
    if !over && !rec.went_on() {
        return false;
    }
    {
        let mut p = progress.lock().unwrap();
        if p.state == State::Stopped {
            return true;
        }
        p.finishing = true;
    }
    let Ok(kept) = rec.keep(None) else {
        return false;
    };
    let why = match (over, last) {
        (true, on_air::OVER) => "The broadcast is over".to_owned(),
        (true, _) => format!("The broadcast is over: {last}"),
        _ => format!("The recording ended early, the broadcast didn't come back: {last}"),
    };
    note(progress, why);
    let mut p = progress.lock().unwrap();
    if p.state != State::Stopped {
        p.sub_problems = rec.problems();
        done(&mut p, kept);
    }
    true
}

/// The download ends with the recording it `kept`.
pub(super) fn done(p: &mut Progress, kept: Kept) {
    let now = std::time::SystemTime::now();
    p.events.extend(kept.notes.into_iter().map(|n| (now, n)));
    let len = std::fs::metadata(&kept.file).map_or(p.downloaded, |m| m.len());
    p.speed = 0.0;
    p.finishing = false;
    p.total = Some(len);
    p.exact = Some(true);
    p.downloaded = len;
    p.side_files = side_files(&kept.file);
    p.side_files.extend(kept.beside);
    p.state = State::Done(kept.file);
}
