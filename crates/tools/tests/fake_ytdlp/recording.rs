//! A live broadcast's recording is never lost: one that broke off isn't recorded over by the next
//! run but joined with it, and what was recorded stays until the MP4 made of it is as long. With
//! a fake ffmpeg (this program run as `ffmpeg`).

use super::*;
use mdm_tools::video::{LiveFrom, Progress, Take};

/// A second of the fake's broadcast: 16 packets.
const SECOND: u64 = 188 * 16;
/// The start of the fake ffmpeg's MP4s.
const MP4: &[u8] = b"\0\0\0\x10ftypisom\0\0\0\0";
/// The start of its files of a sound alone.
const SOUND: &[u8] = b"sound\0";

/// ffmpeg, as far as a recording needs it: it describes a file (as long as its bytes say), puts
/// the streams of `-i` in one MP4 (their bytes after each other), or a list's files (`-f
/// concat`); asked for the sound alone, a file of it. With `short.txt` beside the MP4 only the
/// first two seconds get there; with `no-sound.txt`, no sound can be made.
pub(super) fn fake_ffmpeg() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let inputs: Vec<PathBuf> = args
        .windows(2)
        .filter(|w| w[0] == "-i")
        .map(|w| PathBuf::from(&w[1]))
        .collect();
    if args.last().map(PathBuf::from).as_ref() == inputs.last() {
        let len = std::fs::metadata(&inputs[0]).map_or(0, |m| m.len());
        let alone = std::fs::read(&inputs[0]).is_ok_and(|b| b.starts_with(SOUND));
        let picture = "  Stream #0:0: Video: h264 (High), yuv420p, 1280x720, 30 fps\n";
        eprintln!(
            "  Duration: 00:00:{:05.2}, start: 0.000000, bitrate: 24 kb/s\n{}  \
             Stream #0:1: Audio: aac (LC), 48000 Hz, stereo, fltp, 96 kb/s\n\
             At least one output file must be specified",
            len as f64 / SECOND as f64,
            if alone { "" } else { picture }
        );
        return ExitCode::FAILURE;
    }
    let out = PathBuf::from(args.last().expect("an output"));
    let alone = args.iter().any(|a| a == "0:a:0");
    if alone && out.with_file_name("no-sound.txt").exists() {
        eprintln!("Conversion failed!");
        return ExitCode::FAILURE;
    }
    let files = match args.iter().any(|a| a == "concat") {
        true => std::fs::read_to_string(&inputs[0])
            .expect("the list")
            .lines()
            .map(|l| PathBuf::from(l.trim_start_matches("file '").trim_end_matches('\'')))
            .collect(),
        false => inputs,
    };
    let mut made = Vec::new();
    let mut made_of_sounds = false;
    for f in files {
        let bytes = std::fs::read(f).expect("an input");
        made_of_sounds |= bytes.starts_with(SOUND);
        let of = bytes.strip_prefix(MP4).or(bytes.strip_prefix(SOUND));
        made.extend_from_slice(of.unwrap_or(&bytes));
    }
    if out.with_file_name("short.txt").exists() {
        made.truncate(2 * SECOND as usize);
    }
    let start = if alone || made_of_sounds { SOUND } else { MP4 };
    std::fs::write(&out, [start, &made].concat()).expect("the file");
    ExitCode::SUCCESS
}

/// The fake ffmpeg in folder `dir`.
pub(super) fn fake_ffmpeg_in(me: &Path, dir: &Path) -> PathBuf {
    let ffmpeg = dir.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(me, &ffmpeg).expect("copy the fake");
    ffmpeg
}

struct Broadcast {
    exe: PathBuf,
    /// The choice it is recorded with.
    selector: &'static str,
    ffmpeg: PathBuf,
    out: tempfile::TempDir,
    _tools: tempfile::TempDir,
}

impl Broadcast {
    fn new(me: &Path) -> Broadcast {
        let tools = tempfile::tempdir().unwrap();
        Broadcast {
            exe: fake_in(me, tools.path()),
            selector: "b",
            ffmpeg: fake_ffmpeg_in(me, tools.path()),
            out: tempfile::tempdir().unwrap(),
            _tools: tools,
        }
    }

    fn start(&self, mode: &str, page: &str, live: Option<LiveFrom>) -> VideoJob {
        std::fs::write(self.out.path().join("mode.txt"), mode).unwrap();
        VideoJob::start_with(
            &self.exe,
            page,
            self.selector,
            self.out.path(),
            "Talk",
            None,
            Some(&self.ffmpeg),
            None,
            &Default::default(),
            &Subs::default(),
            None,
            None,
            &Take {
                live,
                ..Default::default()
            },
        )
        .expect("started")
    }

    /// Recorded from now to the end `mode` makes.
    fn record(&self, mode: &str) -> Progress {
        ended(&self.start(mode, "https://video.example/talk", Some(LiveFrom::Now)))
    }

    /// The files there, the tests' own notes aside.
    fn files(&self) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(self.out.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with(".txt"))
            .collect();
        all.sort();
        all
    }

    fn path(&self, name: &str) -> PathBuf {
        self.out.path().join(name)
    }
}

pub(super) fn ended(job: &VideoJob) -> Progress {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let p = job.progress();
        if p.state != State::Running {
            return p;
        }
        assert!(Instant::now() < end, "still running: {p:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Stopped once it has recorded a few seconds' worth on top of `before` bytes.
fn stopped(job: &VideoJob, before: u64) -> Progress {
    let end = Instant::now() + Duration::from_secs(60);
    while job.recording_for().is_none() || job.progress().downloaded < before + 8 * SECOND {
        assert!(
            Instant::now() < end,
            "records nothing: {:?}",
            job.progress()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    job.stop();
    ended(job)
}

/// Whose seconds the MP4 at `path` holds, one after another: (run, how many).
fn runs_in(path: &Path) -> Vec<(u8, usize)> {
    let bytes = std::fs::read(path).unwrap();
    let of = bytes.strip_prefix(MP4).or(bytes.strip_prefix(SOUND));
    let bytes = of.expect("a file it made");
    let mut runs: Vec<(u8, usize)> = Vec::new();
    for second in bytes.chunks_exact(SECOND as usize) {
        match runs.last_mut() {
            Some((run, n)) if *run == second[4] => *n += 1,
            _ => runs.push((second[4], 1)),
        }
    }
    runs
}

pub(super) fn recording_checks(me: &Path) {
    joined_after_a_break(me);
    over_before_it_went_on(me);
    ended_by_itself(me);
    short_mp4(me);
    found_to_be_live(me);
    the_sound_alone(me);
}

/// The connection is lost, and the recording started again (as Resume and a restart of DDM do):
/// what was recorded before is still there, and one file holds both in their order.
fn joined_after_a_break(me: &Path) {
    let b = Broadcast::new(me);
    let p = b.record("live-drops");
    assert!(matches!(p.state, State::Failed(_)), "{p:?}");
    assert_eq!(b.files(), ["Talk.mp4.part"]);
    let job = b.start("live", "https://video.example/talk", Some(LiveFrom::Now));
    let p = stopped(&job, 20 * SECOND);
    assert_eq!(p.state, State::Done(b.path("Talk.mp4")), "{p:?}");
    assert_eq!(b.files(), ["Talk.mp4"]);
    let runs = runs_in(&b.path("Talk.mp4"));
    assert_eq!(runs[0], (1, 20), "{runs:?}");
    assert!(
        runs.len() == 2 && runs[1].0 == 2 && runs[1].1 >= 7,
        "{runs:?}"
    );
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|l| l == "Recorded in 2 parts, joined into one file"),
        "{log:?}"
    );
}

/// Started again once the broadcast is over: what was recorded of it is the download.
fn over_before_it_went_on(me: &Path) {
    let b = Broadcast::new(me);
    b.record("live-drops");
    let p = b.record("live-over");
    assert_eq!(p.state, State::Done(b.path("Talk.mp4")), "{p:?}");
    assert_eq!(b.files(), ["Talk.mp4"]);
    assert_eq!(runs_in(&b.path("Talk.mp4")), [(1, 20)]);
    // Nothing recorded at all: a failure, with its reason.
    let b = Broadcast::new(me);
    let p = b.record("live-over");
    let State::Failed(why) = &p.state else {
        panic!("{p:?}")
    };
    assert!(why.contains("has ended"), "{why}");
}

/// The broadcast ends by itself: an MP4 in the place of the transport stream the helper saved
/// under that name, with the earlier recording before it.
fn ended_by_itself(me: &Path) {
    let b = Broadcast::new(me);
    b.record("live-drops");
    let p = b.record("live-ends");
    assert_eq!(p.state, State::Done(b.path("Talk.mp4")), "{p:?}");
    assert_eq!(b.files(), ["Talk.mp4"]);
    assert_eq!(runs_in(&b.path("Talk.mp4")), [(1, 20), (2, 20)]);
    let args = std::fs::read_to_string(b.path("args.txt")).unwrap();
    assert!(args.contains("--keep-video\n--fixup\nnever"), "{args}");
}

/// The MP4 came out shorter than what was recorded: the original is kept, whole.
fn short_mp4(me: &Path) {
    let b = Broadcast::new(me);
    std::fs::write(b.path("short.txt"), "").unwrap();
    for mode in ["live-ends", "live"] {
        let p = match mode {
            "live" => {
                let job = b.start(mode, "https://video.example/talk", Some(LiveFrom::Now));
                stopped(&job, 0)
            }
            _ => b.record(mode),
        };
        let State::Done(file) = &p.state else {
            panic!("{p:?}")
        };
        assert_eq!(file.extension().unwrap(), "ts", "{p:?}");
        let len = std::fs::metadata(file).unwrap().len();
        assert!(len >= 7 * SECOND, "{len}");
        assert_eq!(p.downloaded, len);
        assert_eq!(b.files().len(), 1, "{:?}", b.files());
        std::fs::remove_file(file).unwrap();
    }
}

/// A download started as any other (from a list, a queue) whose page is on the air: a recording
/// all the same, kept by Stop.
fn found_to_be_live(me: &Path) {
    let b = Broadcast::new(me);
    let job = b.start("live", "https://video.example/on-air", None);
    let p = stopped(&job, 0);
    assert!(job.is_recording());
    assert_eq!(p.helper, Some(mdm_tools::streams::Helper::Live));
    assert_eq!(p.state, State::Done(b.path("Talk.mp4")), "{p:?}");
}

/// A choice of the sound alone, stopped, joined after a break or over by itself: that sound's file
/// and no picture; when it can't be made, all that came.
fn the_sound_alone(me: &Path) {
    let sound_of = |selector| Broadcast {
        selector,
        ..Broadcast::new(me)
    };
    let is_sound = |p: &Path| std::fs::read(p).unwrap().starts_with(SOUND);
    let now = Some(LiveFrom::Now);
    let page = "https://video.example/talk";

    for (selector, name) in [
        ("flac:", "Talk.flac"),
        ("mp3:192", "Talk.mp3"),
        ("ba", "Talk.m4a"),
    ] {
        let b = sound_of(selector);
        let p = stopped(&b.start("live", page, now), 0);
        assert_eq!(p.state, State::Done(b.path(name)), "{p:?}");
        assert_eq!(b.files(), [name]);
        assert!(is_sound(&b.path(name)));
        let log = log_of(&p);
        assert!(!log.iter().any(|l| l.contains("kept as it was")), "{log:?}");
        let len = std::fs::metadata(b.path(name)).unwrap().len();
        assert_eq!((p.downloaded, p.total), (len, Some(len)));
    }

    let b = sound_of("flac:");
    b.record("live-drops");
    let p = stopped(&b.start("live", page, now), 20 * SECOND);
    assert_eq!(p.state, State::Done(b.path("Talk.flac")), "{p:?}");
    assert_eq!(b.files(), ["Talk.flac"]);
    assert_eq!(runs_in(&b.path("Talk.flac"))[0], (1, 20));

    // Over by itself: DDM converts it, not the run.
    let b = sound_of("mp3:0");
    let p = b.record("live-ends");
    assert_eq!(p.state, State::Done(b.path("Talk.mp3")), "{p:?}");
    assert_eq!(b.files(), ["Talk.mp3"]);
    let args = std::fs::read_to_string(b.path("args.txt")).unwrap();
    assert!(!args.lines().any(|a| a == "-x"), "{args}");

    let b = sound_of("flac:");
    std::fs::write(b.path("no-sound.txt"), "").unwrap();
    let p = stopped(&b.start("live", page, now), 0);
    assert_eq!(p.state, State::Done(b.path("Talk.mp4")), "{p:?}");
    let log = log_of(&p);
    let said = |what: &str| log.iter().any(|l| l.contains(what));
    assert!(
        said("couldn't be made into a FLAC") && said("kept as it was"),
        "{log:?}"
    );
}
