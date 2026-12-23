//! A part of a video and a live broadcast (`mdm_tools::video::Take`) against the fake: what yt-dlp
//! is asked, that DDM's engine (which takes whole streams) stays out of it, and a recording
//! stopped kept as a file that plays.

use super::*;
use mdm_tools::video::{LiveFrom, Section, Take};

/// The fake's arguments in its last run (one a line).
fn args_in(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("args.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The engine a whole video would be downloaded with: offered, never used for a part or a
/// recording.
fn engine(rt: &tokio::runtime::Runtime) -> mdm_tools::streams::Engine {
    mdm_tools::streams::Engine {
        handle: rt.handle().clone(),
        opts: mdm_engine::Options::default(),
    }
}

fn start(
    exe: &Path,
    rt: &tokio::runtime::Runtime,
    out: &Path,
    take: &Take,
    ffmpeg: Option<&Path>,
) -> VideoJob {
    VideoJob::start_with(
        exe,
        "https://video.example/talk",
        "b",
        out,
        "Talk",
        None,
        ffmpeg,
        None,
        &Default::default(),
        &Subs::default(),
        None,
        Some(engine(rt)),
        take,
    )
    .expect("started")
}

fn wait_end(job: &VideoJob, secs: u64) -> mdm_tools::video::Progress {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        let p = job.progress();
        if p.state != State::Running {
            return p;
        }
        assert!(Instant::now() < end, "still running: {p:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(super) fn take_checks(me: &Path) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let exe = fake_in(me, tools.path());
    // A part, cut exactly: yt-dlp is asked for it, downloads it itself (no engine: no format
    // choice asked first, no `--hls-prefer-native`, no forced fixup), and the log says so.
    let out = tempfile::tempdir().unwrap();
    let part = Take {
        section: Some(Section {
            start: 60,
            end: Some(150),
        }),
        exact: true,
        ..Default::default()
    };
    let job = start(&exe, &rt, out.path(), &part, Some(me));
    let p = wait_end(&job, 60);
    assert!(matches!(p.state, State::Done(_)), "{p:?}");
    let args = args_in(out.path());
    let at = args
        .iter()
        .position(|a| a == "--download-sections")
        .expect("asked for a part");
    assert_eq!(args[at + 1], "*60-150");
    assert!(args.iter().any(|a| a == "--force-keyframes-at-cuts"));
    assert!(!args.iter().any(|a| a == "--hls-prefer-native"), "{args:?}");
    assert!(!args.iter().any(|a| a == "--fixup"), "{args:?}");
    assert_eq!(p.helper, Some(mdm_tools::streams::Helper::Section));
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|l| l == "Only the part from 1:00 to 2:30, cut exactly"),
        "{log:?}"
    );
    // At the keyframes (the default): no forced cut.
    let out = tempfile::tempdir().unwrap();
    let quick = Take {
        exact: false,
        ..part.clone()
    };
    let p = wait_end(&start(&exe, &rt, out.path(), &quick, Some(me)), 60);
    assert!(matches!(p.state, State::Done(_)), "{p:?}");
    assert!(
        !args_in(out.path())
            .iter()
            .any(|a| a == "--force-keyframes-at-cuts")
    );
    // Without ffmpeg there is nothing to cut with: said at once, yt-dlp never started.
    let out = tempfile::tempdir().unwrap();
    let refused = VideoJob::start_with(
        &exe,
        "https://video.example/talk",
        "b",
        out.path(),
        "Talk",
        None,
        None,
        None,
        &Default::default(),
        &Subs::default(),
        None,
        None,
        &part,
    );
    let Err(e) = refused else {
        panic!("a part without ffmpeg was started")
    };
    assert!(
        e.to_string()
            .contains("needs the joining and converting helper"),
        "{e}"
    );
    assert!(!out.path().join("args.txt").exists());

    // Several sounds in one file, each by its language; and a stream kept as its site sends it,
    // which nothing repairs.
    let asked = |selector: &str, take: &Take| {
        let out = tempfile::tempdir().unwrap();
        let job = VideoJob::start_with(
            &exe,
            "https://video.example/talk",
            selector,
            out.path(),
            "Talk",
            None,
            Some(me),
            None,
            &Default::default(),
            &Subs::default(),
            None,
            None,
            take,
        )
        .expect("started");
        let p = wait_end(&job, 60);
        assert!(matches!(p.state, State::Done(_)), "{p:?}");
        args_in(out.path())
    };
    let after = |args: &[String], name: &str| {
        let at = args.iter().position(|a| a == name);
        at.and_then(|i| args.get(i + 1)).cloned()
    };
    let dubbed = Take {
        sounds: vec!["de-DE".into(), "fr".into()],
        ..Default::default()
    };
    let args = asked("bv*+ba/b", &dubbed);
    assert!(args.iter().any(|a| a == "--audio-multistreams"), "{args:?}");
    let format = after(&args, "-f").unwrap();
    assert!(
        format.contains("+ba[language=de-DE]+ba[language=fr]") && format.ends_with("/b"),
        "{format}"
    );
    let args = asked("ts:b[height=720][protocol^=m3u8]", &Take::default());
    let format = after(&args, "-f").unwrap();
    assert!(!format.contains("ts:"), "{format}");
    assert_eq!(after(&args, "--fixup").as_deref(), Some("never"));
    let args = asked("mkv:b[height=720]", &Take::default());
    assert!(!after(&args, "-f").unwrap().contains("mkv"), "{args:?}");
    assert_eq!(
        after(&args, "--merge-output-format").as_deref(),
        Some("mkv")
    );
    assert_eq!(after(&args, "--remux-video").as_deref(), Some("mkv"));
    let args = asked("b[height=720]", &Take::default());
    assert_eq!(
        after(&args, "--merge-output-format").as_deref(),
        Some("mp4")
    );
    assert_eq!(after(&args, "--remux-video"), None);
    assert_eq!(after(&args, "--fixup"), None);
    assert!(!args.iter().any(|a| a == "--audio-multistreams"));

    // A live broadcast from its start: `--live-from-start`, recorded until Stop, which keeps
    // what came as a file that plays (here the transport stream, named as one: no ffmpeg).
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("mode.txt"), "live").unwrap();
    let live = Take {
        live: Some(LiveFrom::Start),
        ..Default::default()
    };
    let job = start(&exe, &rt, out.path(), &live, None);
    assert!(job.is_recording());
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().downloaded < 188 * 16 * 5 || job.recording_for().is_none() {
        assert!(
            Instant::now() < end,
            "nothing recorded: {:?}",
            job.progress()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(job.recording_for().is_some());
    assert_eq!(job.helper(), Some(mdm_tools::streams::Helper::Live));
    assert!(args_in(out.path()).iter().any(|a| a == "--live-from-start"));
    // What was on the disk as Stop came (the progress also counts yt-dlp's own lines).
    let before = std::fs::metadata(out.path().join("Talk.mp4.part"))
        .map(|m| m.len())
        .unwrap_or(0);
    job.stop();
    // Never "stopped" on the way: finishing, then done.
    let p = wait_end(&job, 30);
    let State::Done(file) = &p.state else {
        panic!("not kept: {p:?}")
    };
    assert_eq!(file.extension().and_then(|e| e.to_str()), Some("ts"));
    let len = std::fs::metadata(file).unwrap().len();
    // All that was written (the last packet may be cut short by the stop).
    assert!(
        len + 188 * 16 >= before && len >= 188 * 16 * 4,
        "{len} after {before}"
    );
    assert_eq!(p.downloaded, len);
    assert!(!out.path().join("Talk.mp4.part").exists());
    assert!(job.recording_for().is_none());
    assert!(
        log_of(&p)
            .iter()
            .any(|l| l.starts_with("Recording stopped after")),
        "{:?}",
        log_of(&p)
    );
    // From now: no `--live-from-start`.
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("mode.txt"), "live").unwrap();
    let now = Take {
        live: Some(LiveFrom::Now),
        ..Default::default()
    };
    let job = start(&exe, &rt, out.path(), &now, None);
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().downloaded == 0 {
        assert!(Instant::now() < end, "nothing recorded");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!args_in(out.path()).iter().any(|a| a == "--live-from-start"));
    job.stop();
    let p = wait_end(&job, 30);
    assert!(matches!(p.state, State::Done(_)), "{p:?}");
}
