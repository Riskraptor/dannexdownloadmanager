//! A live broadcast's recording is never lost: one that broke off isn't recorded over by the next
//! run but joined with it, and what was recorded stays until the MP4 made of it is as long. With
//! a fake ffmpeg (this program run as `ffmpeg`).

use super::*;
use mdm_tools::video::{LiveFrom, Progress, Take};

/// A second of the fake's broadcast: 16 packets.
const SECOND: u64 = 188 * 16;
/// The start of the fake ffmpeg's MP4s.
const MP4: &[u8] = b"\0\0\0\x10ftypisom\0\0\0\0";

/// ffmpeg, as far as a recording needs it: it describes a file (as long as its bytes say), puts
/// the streams of `-i` in one MP4 (their bytes after each other), or a list's files (`-f
/// concat`). With `short.txt` beside the MP4 only the first two seconds get there.
pub(super) fn fake_ffmpeg() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let inputs: Vec<PathBuf> = args
        .windows(2)
        .filter(|w| w[0] == "-i")
        .map(|w| PathBuf::from(&w[1]))
        .collect();
    if !args.iter().any(|a| a == "copy") {
        let len = std::fs::metadata(&inputs[0]).map_or(0, |m| m.len());
        eprintln!(
            "  Duration: 00:00:{:05.2}, start: 0.000000, bitrate: 24 kb/s\n  \
             Stream #0:0: Video: h264 (High), yuv420p, 1280x720, 30 fps\n\
             At least one output file must be specified",
            len as f64 / SECOND as f64
        );
        return ExitCode::FAILURE;
    }
    let out = PathBuf::from(args.last().expect("an output"));
    let files = match args.iter().any(|a| a == "concat") {
        true => std::fs::read_to_string(&inputs[0])
            .expect("the list")
            .lines()
            .map(|l| PathBuf::from(l.trim_start_matches("file '").trim_end_matches('\'')))
            .collect(),
        false => inputs,
    };
    let mut made = Vec::new();
    for f in files {
        let bytes = std::fs::read(f).expect("an input");
        made.extend_from_slice(bytes.strip_prefix(MP4).unwrap_or(&bytes));
    }
    if out.with_file_name("short.txt").exists() {
        made.truncate(2 * SECOND as usize);
    }
    std::fs::write(&out, [MP4, &made].concat()).expect("the MP4");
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
    ffmpeg: PathBuf,
    out: tempfile::TempDir,
    _tools: tempfile::TempDir,
}

impl Broadcast {
    fn new(me: &Path) -> Broadcast {
        let tools = tempfile::tempdir().unwrap();
        Broadcast {
            exe: fake_in(me, tools.path()),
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
            "b",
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
    let bytes = bytes.strip_prefix(MP4).expect("an MP4");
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
