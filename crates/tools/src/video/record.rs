//! A live broadcast recorded (take.rs): how long it has recorded, how much is on the disk so far,
//! and Stop keeping what came as a file that plays. yt-dlp records a live broadcast into
//! `<stem>.<ext>.part` (an MPEG transport stream: ffmpeg writes a live HLS one so, playable as it
//! grows) or, from its start, a picture's and a sound's parts (`<stem>.f<id>.<ext>.part`) it
//! merges at the end. Stopped, yt-dlp never gets there: DDM makes the file itself, ffmpeg putting
//! the parts in an MP4 without encoding anything; without ffmpeg, the largest part is kept, named
//! for what it holds.

use super::*;

/// A recording under way.
pub(super) struct Recording {
    pub(super) since: Instant,
    pub(super) ffmpeg: Option<PathBuf>,
    /// Where it goes (folder, stem), once known.
    pub(super) place: Mutex<Option<(PathBuf, String)>>,
    /// Stop asked to keep it: the file is being made.
    pub(super) keeping: AtomicBool,
    /// The job's run is over (its thread let go of [`Ran`]): nothing more of it can touch the
    /// download's state, so keeping may begin.
    over: Arc<AtomicBool>,
}

/// Held by a job's run thread: dropped (however the run ends), the run is over.
pub(super) struct Ran(Arc<AtomicBool>);

impl Drop for Ran {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Recording {
    pub(super) fn new(ffmpeg: Option<&Path>) -> Arc<Recording> {
        Arc::new(Recording {
            since: Instant::now(),
            ffmpeg: ffmpeg.map(Path::to_owned),
            place: Mutex::new(None),
            keeping: AtomicBool::new(false),
            over: Arc::new(AtomicBool::new(false)),
        })
    }

    /// For the job's run thread to hold while it runs.
    pub(super) fn ran(&self) -> Ran {
        Ran(self.over.clone())
    }

    pub(super) fn set_place(&self, dir: &Path, stem: &str) {
        *self.place.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((dir.to_owned(), stem.to_owned()));
    }

    fn place(&self) -> Option<(PathBuf, String)> {
        self.place.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// While it records: the recorded bytes on the disk as the download's progress, yt-dlp's own
    /// count being ffmpeg's (often none). Ends with the run.
    pub(super) fn follow(self: &Arc<Self>, progress: Arc<Mutex<Progress>>) {
        let rec = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(700));
                if rec.keeping.load(Ordering::SeqCst) {
                    return;
                }
                let on_disk = rec
                    .place()
                    .map(|(dir, stem)| recorded(&dir, &stem).iter().map(|(_, n)| n).sum::<u64>());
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
    pub(super) fn keep_on_stop(self: &Arc<Self>, progress: Arc<Mutex<Progress>>, child: Child) {
        self.keeping.store(true, Ordering::SeqCst);
        let rec = self.clone();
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
            let kept = match rec.place() {
                Some((dir, stem)) => keep(&dir, &stem, rec.ffmpeg.as_deref()),
                None => Err("nothing was recorded".to_owned()),
            };
            let mut p = progress.lock().unwrap_or_else(|e| e.into_inner());
            p.speed = 0.0;
            p.finishing = false;
            match kept {
                Ok(f) => {
                    let len = std::fs::metadata(&f).map_or(p.downloaded, |m| m.len());
                    p.events.push((
                        std::time::SystemTime::now(),
                        format!(
                            "Recording stopped after {}; kept as it was",
                            crate::video::clock(rec.since.elapsed().as_secs())
                        ),
                    ));
                    p.total = Some(len);
                    p.exact = Some(true);
                    p.downloaded = len;
                    p.side_files = side_files(&f);
                    p.state = State::Done(f);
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

/// The parts yt-dlp is recording (or recorded) for `<stem>` in `dir`, with their sizes, largest
/// first: its `.part` files of a media type, not a piece being fetched (`.part-Frag<N>`), its
/// resume notes, or DDM's own files.
pub(super) fn recorded(dir: &Path, stem: &str) -> Vec<(PathBuf, u64)> {
    let mut parts: Vec<(PathBuf, u64)> = own_files(dir, stem, false)
        .into_iter()
        .filter(|p| {
            let name = p.to_string_lossy().to_lowercase();
            name.ends_with(".part") && !name.contains(".part-frag") && !name.contains(".ddm.")
        })
        .filter_map(|p| {
            let len = std::fs::metadata(&p).ok()?.len();
            (len > 0).then_some((p, len))
        })
        .collect();
    parts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    parts
}

/// A name in `dir` no file has: `<stem>.<ext>`, else `<stem> (2).<ext>`…
fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    (1..1000)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.{ext}")),
            n => dir.join(format!("{stem} ({n}).{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}.recorded.{ext}")))
}

/// What a stopped recording of `<stem>` in `dir` left, made into one file that plays: with
/// `ffmpeg`, its parts (a picture's and a sound's, or one stream) put in an MP4 as they are;
/// without it (or if ffmpeg fails on them), the largest part renamed for what it holds. Its
/// pieces still being fetched are removed.
pub(super) fn keep(dir: &Path, stem: &str, ffmpeg: Option<&Path>) -> Result<PathBuf, String> {
    let parts = recorded(dir, stem);
    if parts.is_empty() {
        return Err("nothing was recorded".into());
    }
    let pieces: Vec<PathBuf> = own_files(dir, stem, false)
        .into_iter()
        .filter(|p| {
            let n = p.to_string_lossy().to_lowercase();
            n.contains(".part-frag") || n.ends_with(".ytdl")
        })
        .collect();
    let tidy = || {
        for p in &pieces {
            let _ = std::fs::remove_file(p);
        }
    };
    if let Some(ffmpeg) = ffmpeg {
        let temp = dir.join(format!("{stem}.ddm-recording.mp4"));
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.stdin(std::process::Stdio::null());
        cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"]);
        for (p, _) in &parts {
            cmd.arg("-i").arg(p);
        }
        for i in 0..parts.len() {
            cmd.args(["-map", &i.to_string()]);
        }
        // A transport stream's ADTS sound in an MP4 (ffmpeg would refuse it otherwise).
        cmd.args(["-c", "copy", "-bsf:a", "aac_adtstoasc"])
            .arg(&temp);
        let made = proc::output(cmd, "ffmpeg", Duration::from_secs(3600))
            .is_ok_and(|_| std::fs::metadata(&temp).is_ok_and(|m| m.len() > 0));
        if made {
            let to = free_name(dir, stem, "mp4");
            if std::fs::rename(&temp, &to).is_ok() {
                for (p, _) in &parts {
                    let _ = std::fs::remove_file(p);
                }
                tidy();
                return Ok(to);
            }
        }
        let _ = std::fs::remove_file(&temp);
    }
    // The largest part (the picture's, when there are two) under its own name, `.part` taken off;
    // a transport stream named as one (`named_for_content`).
    let (biggest, _) = &parts[0];
    let name = biggest
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let inner = name.strip_suffix(".part").unwrap_or(&name);
    let ext = inner
        .rsplit_once('.')
        .map_or("mp4", |(_, e)| e)
        .to_ascii_lowercase();
    let to = free_name(dir, stem, &ext);
    // Windows: a part still held a moment after its program ended.
    let mut renamed = Err(std::io::Error::other("not tried"));
    for _ in 0..20 {
        renamed = std::fs::rename(biggest, &to);
        if renamed.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    renamed.map_err(|e| format!("Cannot keep the recording: {e}"))?;
    tidy();
    Ok(named_for_content(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without ffmpeg, a recording from its start (a picture's and a sound's parts) keeps the
    /// picture's, named for what it holds; the piece being fetched goes, another stem's files
    /// and a finished file of the same name stay.
    #[test]
    fn a_stopped_recording_keeps_its_largest_part() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut ts = vec![0u8; 188 * 4];
        for i in 0..4 {
            ts[i * 188] = 0x47;
        }
        std::fs::write(d.join("Live.f299.mp4.part"), &ts).unwrap();
        std::fs::write(d.join("Live.f140.m4a.part"), [1u8; 100]).unwrap();
        std::fs::write(d.join("Live.f299.mp4.part-Frag12"), [2u8; 10]).unwrap();
        std::fs::write(d.join("Other.mp4.part"), [3u8; 999]).unwrap();
        std::fs::write(d.join("Live.mp4"), [4u8; 5]).unwrap();
        assert_eq!(
            recorded(d, "Live")
                .iter()
                .map(|(p, n)| (p.file_name().unwrap().to_string_lossy().into_owned(), *n))
                .collect::<Vec<_>>(),
            [
                ("Live.f299.mp4.part".to_owned(), 752),
                ("Live.f140.m4a.part".to_owned(), 100)
            ]
        );
        let kept = keep(d, "Live", None).unwrap();
        assert_eq!(kept.file_name().unwrap(), "Live (2).ts");
        assert_eq!(std::fs::read(&kept).unwrap(), ts);
        assert!(!d.join("Live.f299.mp4.part-Frag12").exists());
        assert!(d.join("Other.mp4.part").exists());
        assert_eq!(std::fs::read(d.join("Live.mp4")).unwrap(), [4u8; 5]);
        // Nothing recorded yet: said so.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            keep(empty.path(), "Live", None),
            Err("nothing was recorded".to_owned())
        );
    }
}
