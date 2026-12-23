//! A running download: its speed measurement, what came over the network, and the row following
//! it at each frame (`Item::poll`).

use super::*;
use std::collections::VecDeque;
use std::time::Duration;

/// A running download and its speed measurement.
pub struct Live {
    pub dl: Job,
    pub(super) speed: Speed,
    /// The engine's last event already copied into the item's log.
    seen: u64,
    /// What its figures say came over the network (`Item::arrived`).
    arrivals: Arrivals,
    /// When it started from nothing, until its first bytes came (then logged, #3: the time to
    /// them); none for a download that goes on.
    started: Option<(Instant, u64)>,
    /// When its time at work was last counted (`Item::spent`), and whether this run starts it over:
    /// its time starts over too.
    worked: Instant,
    afresh: bool,
}

impl Live {
    pub fn new(dl: Job, downloaded: u64) -> Self {
        let arrivals = if matches!(dl, Job::File(_)) {
            Arrivals::of_file(downloaded)
        } else {
            Arrivals::new(downloaded)
        };
        Live {
            dl,
            seen: 0,
            speed: Speed::new(Instant::now(), downloaded),
            arrivals,
            started: (downloaded == 0).then(|| (Instant::now(), downloaded)),
            worked: Instant::now(),
            afresh: downloaded == 0,
        }
    }
}

/// How far back a download's speed looks: the time left follows it, and over less both jumped
/// about with every pause of a connection.
const SPEED_OVER: Duration = Duration::from_secs(5);

/// Its figures are looked at no more often than this.
const SPEED_LOOK: Duration = Duration::from_millis(500);

/// A running download's speed: how far its figure came over the last [`SPEED_OVER`] (over less
/// while it started less long ago).
pub(crate) struct Speed {
    /// Its figure at each look, the oldest first; never empty.
    looks: VecDeque<(Instant, u64)>,
    /// Bytes a second.
    pub(super) rate: f64,
}

impl Speed {
    pub(crate) fn new(now: Instant, downloaded: u64) -> Self {
        Speed {
            looks: [(now, downloaded)].into(),
            rate: 0.0,
        }
    }

    /// The figure `downloaded` in `state`, read at `now`. Nothing while it probes or checks (a
    /// torrent's check counts the bytes it reads, gigabytes in seconds, and its figure after it
    /// is what is really there): the measurement starts again from the figure after it, like
    /// [`Arrivals`]; and from a figure that went back (started over).
    pub(crate) fn take(&mut self, state: State, downloaded: u64, now: Instant) {
        let last = self.looks.back().copied();
        if matches!(state, State::Probing | State::Verifying)
            || last.is_none_or(|(_, d)| downloaded < d)
        {
            *self = Speed::new(now, downloaded);
            return;
        }
        if last.is_some_and(|(at, _)| now.saturating_duration_since(at) < SPEED_LOOK) {
            return;
        }
        self.looks.push_back((now, downloaded));
        // One look from before the stretch stays, to measure all of it.
        while self.looks.len() > 2 && now.saturating_duration_since(self.looks[1].0) >= SPEED_OVER {
            self.looks.pop_front();
        }
        let (at, from) = self.looks[0];
        let secs = now.saturating_duration_since(at).as_secs_f64();
        self.rate = downloaded.saturating_sub(from) as f64 / secs;
    }
}

/// The bytes a running download's figures say came over the network (statistics and the speed
/// graphs, beyond IDM): what goes past the most they have said, from what was there when it
/// started. Not while it probes (its figure isn't its start yet), nor what a torrent's check
/// reads (the figure after it is the start again); one that goes back counts again once past what
/// it had, a file started over from its first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Arrivals {
    counted: u64,
    /// A check ran: the next figure is the start again.
    recount: bool,
    /// A file the engine downloads: its figures are its own state's, not an estimate.
    file: bool,
    /// A file's first figure hasn't come yet.
    first: bool,
}

impl Arrivals {
    pub(super) fn new(start: u64) -> Self {
        Arrivals {
            counted: start,
            recount: false,
            file: false,
            first: false,
        }
    }

    /// A file's: it goes on from its own saved state, which can be behind the list's figure
    /// (`start`) after DDM was ended by force or the power went. Counted from the list's, its
    /// speed graph showed nothing until it had caught up.
    pub(super) fn of_file(start: u64) -> Self {
        Arrivals {
            file: true,
            first: true,
            ..Arrivals::new(start)
        }
    }

    /// What the figure `downloaded`, in `state`, adds.
    pub(super) fn take(&mut self, state: State, downloaded: u64) -> u64 {
        match state {
            State::Probing => 0,
            State::Verifying => {
                self.recount = true;
                0
            }
            _ if std::mem::take(&mut self.recount) => {
                self.counted = downloaded;
                0
            }
            _ => {
                if std::mem::take(&mut self.first) || (self.file && downloaded == 0) {
                    self.counted = self.counted.min(downloaded);
                }
                let new = downloaded.saturating_sub(self.counted);
                self.counted = self.counted.max(downloaded);
                new
            }
        }
    }
}

/// The whole milliseconds since `last`, which moves on by as much (the rest of a millisecond
/// counts at the next look: at 60 looks a second, dropping it lost one in twenty-five). A gap of
/// more than ten seconds is the computer asleep, not a download at work: it counts as nothing.
fn worked_ms(last: &mut Instant, now: Instant) -> u64 {
    const GAP: u64 = 10_000;
    let ms = now.saturating_duration_since(*last).as_millis() as u64;
    if ms > GAP {
        *last = now;
        return 0;
    }
    *last += std::time::Duration::from_millis(ms);
    ms
}

/// Entries kept in an item's event log.
pub const LOG: usize = 50;

pub(super) fn push_log(log: &mut Vec<(i64, String)>, at: i64, text: String) {
    if log.len() >= LOG {
        log.remove(0);
    }
    log.push((at, text));
}

/// The size a row shows after a snapshot: the server's when it said one, else what was known. A
/// download that ended without one is as long as what came down, not what the browser announced
/// for the file it was going to fetch (#374).
pub(super) fn size_after(
    state: State,
    server: Option<u64>,
    downloaded: u64,
    known: Option<u64>,
) -> Option<u64> {
    match server {
        None if state == State::Done => Some(downloaded),
        server => server.or(known),
    }
}

/// What can't be vouched for in a finished file, as the Download complete window says it.
fn doubt_notice(doubt: Doubt) -> String {
    match doubt {
        // i18n: the Download complete window and the event log: the file is saved, but may be cut short; DDM can't tell
        Doubt::Size => crate::i18n::t(
            "The server didn't say how long the file is, so DDM can't tell whether all of it came.",
        ),
        // i18n: the Download complete window and the event log: the file is saved, but the server sent a checksum with it that belongs to other contents
        Doubt::Checksum => crate::i18n::t(
            "The checksum the server sent isn't the file's. Servers sometimes get it wrong; if the file doesn't open, download it again.",
        ),
    }
    .to_owned()
}

impl Item {
    /// Pull the engine's snapshot into the row. Returns true when the download just ended.
    pub fn poll(&mut self) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        let s = live.dl.snapshot();
        // What came since the last look (statistics, speed graphs).
        let came = live.arrivals.take(s.state, s.downloaded);
        self.arrived += came;
        if std::mem::take(&mut live.afresh) {
            self.spent = Default::default();
            self.length_s = None;
        }
        // Its last bytes come with its end: counted with the time since the look before.
        let ms = worked_ms(&mut live.worked, Instant::now());
        if s.state == State::Downloading || came > 0 {
            self.spent.add(ms, came);
        }
        // Its first bytes since it started (#3), once.
        if let Some((at, from)) = live.started
            && s.downloaded > from
        {
            live.started = None;
            tracing::info!(
                "start time: download {}: first bytes {} ms after it started",
                self.id,
                crate::starttime::ms(at)
            );
        }
        // A video's streams as its run takes them, kept with it: a later run goes on with them
        // (from the pieces on the disk, asking nothing again until their addresses are dead).
        if let (Job::Video { job, .. }, Some(spec)) = (&live.dl, self.video.as_mut())
            && let Some(saved) = job.saved()
            && spec.saved.as_ref() != Some(&saved)
        {
            spec.saved = Some(saved);
        }
        // The files of a ZIP that are whole: a later run leaves them, and Delete with its files
        // takes them.
        if let (Job::Zip(run), Some(zip)) = (&live.dl, self.zip.as_mut()) {
            let saved = run.take_saved();
            let list = self.written_files.get_or_insert_with(Vec::new);
            list.extend(saved.iter().map(|(_, p)| p.clone()));
            zip.keep(saved);
        }
        // The service's id for a torrent sent to it (#44), kept to continue after a restart.
        if let (Job::Remote(r), Some(spec)) = (&live.dl, self.remote.as_mut()) {
            spec.transfer = r.transfer().or(spec.transfer.take());
            if let Some(w) = r.written(spec.written.as_deref()) {
                spec.written = Some(w);
            }
        }
        if let Some(server) = &s.server {
            self.server = Some(crate::whereis::Seen::from(server));
        }
        self.downloaded = s.downloaded;
        self.size = size_after(s.state, s.size, s.downloaded, self.size);
        // A video's size is an estimate until its run knows the real one (#2).
        if let Job::Video { job, .. } = &live.dl
            && let Some(exact) = job.size_exact()
        {
            self.size_approx = !exact && self.size.is_some();
        }
        self.resumable = s.resumable.or(self.resumable);
        if let Some(f) = &s.file {
            // Named now: a later start from scratch keeps this name, and its file is its own.
            let guessed = std::mem::take(&mut self.name_from_url);
            self.number_at_start = false;
            if *f != self.dest {
                // The file as saved (a video's real extension, a numbered duplicate, the name
                // the server gave).
                self.dest = f.clone();
                if let Some(name) = f.file_name() {
                    self.file_name = name.to_string_lossy().into_owned();
                }
                // The guess's category was the address's: the real name's now (the file stays
                // in the folder it was started in).
                if guessed {
                    let from = [self.context.referer.as_deref(), Some(self.url.as_str())];
                    self.category = Category::of_download(&self.file_name, &from);
                }
            }
        }
        live.speed.take(s.state, s.downloaded, Instant::now());
        let seen = live.seen;
        for e in s.events.iter().filter(|e| e.seq > seen) {
            let at =
                e.at.duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
            live.seen = e.seq;
            push_log(&mut self.log, at, e.text.clone());
        }
        self.snap = Some(s.clone());
        let ended = match s.state {
            State::Probing | State::Downloading | State::Verifying | State::Completing => None,
            State::Done => Some(Status::Complete),
            State::Cancelled => Some(Status::Stopped),
            State::Failed => Some(Status::Error),
        };
        match ended {
            Some(status) => {
                self.status = status;
                if status == Status::Error {
                    tracing::warn!(
                        "download {} failed ({}): {}",
                        self.id,
                        self.url.host_str().unwrap_or("no server"),
                        mdm_crash::private::line(s.error.as_deref().unwrap_or("no reason given"))
                    );
                }
                // In the interface language; the engine's English when it gave no failure.
                self.error = s
                    .failure
                    .as_ref()
                    .map(crate::errors::describe_download)
                    .or(s.error);
                // The site's bot check (#376): "Download with the browser" is offered. A stop
                // leaves the mark as it was (it shows only on a failed row anyway).
                if status != Status::Stopped {
                    self.bot_check = crate::handback::after_run(
                        self.bot_check.take(),
                        s.failure.as_ref(),
                        &self.context,
                    );
                    // An expired link: Refresh download address is offered on it (crate::refresh).
                    self.link_expired = crate::refresh::expired(
                        s.failure.as_ref(),
                        &self.url,
                        chrono::Utc::now().timestamp(),
                    );
                }
                if status == Status::Complete {
                    self.downloaded = self.size.unwrap_or(self.downloaded);
                    // A Metalink's piece hashes served the download; the list doesn't keep
                    // them (a large file's are hundreds of KB). Its whole-file hash stays.
                    self.pieces = None;
                    // A redownload's new copy is in its place: nothing left to replace.
                    self.replaces = None;
                }
                // A video and its subtitles (#68), marked as downloaded from the web once
                // yt-dlp has saved them (and after any deferred rename in `App::poll`).
                let mut notices = Vec::new();
                if status == Status::Complete
                    && let Some(Live {
                        dl: Job::Video { job, url },
                        ..
                    }) = &self.live
                    && matches!(url.scheme(), "http" | "https")
                {
                    let done = job.progress();
                    // What the site no longer has of it, and the subtitles it wouldn't give:
                    // said in the log and the Download complete window (the video is saved all
                    // the same).
                    let site = url.host_str().unwrap_or("").trim_start_matches("www.");
                    let subs = done.sub_problems.iter().map(|p| sub_notice(p, site));
                    notices = done
                        .missing
                        .map(gap_notice)
                        .into_iter()
                        .chain(subs)
                        .collect();
                    // A whole playlist says it once, at its end (one that came beside the
                    // video is there).
                    if let Some(tag) = self.video.as_mut().and_then(|v| v.list.as_mut()) {
                        tag.missing = done
                            .sub_problems
                            .iter()
                            .filter(|p| !p.beside)
                            .map(|p| p.name.clone())
                            .collect();
                    }
                    self.pending_mark = Some(PendingMark {
                        main_file: s.file.clone(),
                        side_files: done.side_files,
                        gallery_files: Vec::new(),
                        url: url.to_string(),
                        referer: self.context.referer.clone(),
                    });
                }
                // A gallery's files (#58), kept however the run ended (Delete with its files
                // takes them too); those of this run are marked as downloaded from the web after
                // any deferred folder rename in `App::poll`.
                if let Some(Live {
                    dl: Job::Gallery { job, url },
                    ..
                }) = &self.live
                {
                    let known = job.known_files();
                    let list = self.written_files.get_or_insert_with(Vec::new);
                    // A set to look in: a gallery of many thousand files merged at once on the
                    // window's thread (a list looked through for each would take seconds).
                    let mut seen: std::collections::HashSet<std::path::PathBuf> =
                        list.iter().cloned().collect();
                    for p in known {
                        if seen.insert(p.clone()) {
                            list.push(p);
                        }
                    }
                    if matches!(url.scheme(), "http" | "https") {
                        self.pending_mark = Some(PendingMark {
                            main_file: None,
                            side_files: Vec::new(),
                            gallery_files: job.saved(),
                            url: url.to_string(),
                            referer: None,
                        });
                    }
                }
                if let Some(Live {
                    dl: Job::Remote(r), ..
                }) = &self.live
                {
                    if r.preexisting_folder() {
                        self.preexisting_folder = true;
                    }
                    let saved = r.saved_files();
                    let list = self.written_files.get_or_insert_with(Vec::new);
                    for p in saved {
                        if !list.contains(&p) {
                            list.push(p);
                        }
                    }
                }
                // A file that can't be vouched for (a server that never said its length, or got
                // its checksum wrong): kept, and said.
                self.doubt = None;
                if status == Status::Complete {
                    self.doubt = self.live.as_ref().and_then(|l| l.dl.doubt());
                    notices.extend(self.doubt.map(doubt_notice));
                }
                for n in &notices {
                    self.note(n.clone());
                }
                self.notices = notices;
                self.live = None;
                // The session's last check numbers belong to the run just ended (a finished
                // torrent leaves the session): not left saying "Checking" until the next tick.
                self.torrent_check = None;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn time_at_work_loses_no_part_of_a_millisecond_and_skips_a_sleep() {
        let start = Instant::now();
        let mut last = start;
        // Sixty looks at 16.67 ms: a second, give or take one millisecond.
        let sum: u64 = (1..=60)
            .map(|i| worked_ms(&mut last, start + Duration::from_micros(16_667 * i)))
            .sum();
        assert_eq!(sum, 1000);
        assert_eq!(worked_ms(&mut last, start + Duration::from_secs(3600)), 0);
        assert_eq!(
            worked_ms(&mut last, start + Duration::from_millis(3_600_250)),
            250
        );
    }
}
