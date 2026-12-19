//! A live broadcast recorded (take.rs): how long it has recorded, how much is on the disk so far,
//! and Stop keeping what came as a file that plays. yt-dlp records a live broadcast into
//! `<stem>.<ext>.part` (an MPEG transport stream: ffmpeg writes a live HLS one so, playable as it
//! grows) or, from its start, a picture's and a sound's parts (`<stem>.f<id>.<ext>.part`) it
//! merges at the end. Stopped, yt-dlp never gets there: DDM makes the file itself, as it does of
//! what several runs recorded (recorded.rs).

use super::recorded::{ARGS, Holds, Kept, Runs, bytes, keep, put_aside, unconverted};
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
    /// What it was kept as. Held while that is made: the end of the broadcast and a Stop at the
    /// same moment make it once.
    kept: Mutex<Option<Kept>>,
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

    /// Before a run of yt-dlp with `ours`: what an earlier one recorded is put aside
    /// ([`put_aside`]). The arguments for this one, whose file DDM finishes ([`ARGS`],
    /// [`unconverted`]; not without ffmpeg).
    pub(super) fn begin_run(&self, ours: Vec<String>) -> Result<Vec<String>, String> {
        if let Some((dir, stem)) = self.place()
            && put_aside(&dir, &stem)? > 0
        {
            note(
                &self.progress,
                "What was recorded before is kept, and joined with the rest at the end".into(),
            );
        }
        if self.ffmpeg.is_none() {
            return Ok(ours);
        }
        let mut ours = unconverted(ours);
        ours.extend(ARGS.map(String::from));
        Ok(ours)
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
                let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
                if p.state != State::Running {
                    return;
                }
                if let Some(n) = on_disk
                    && n > p.downloaded
                {
                    p.downloaded = n;
                }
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
                        "; kept as it was"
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
