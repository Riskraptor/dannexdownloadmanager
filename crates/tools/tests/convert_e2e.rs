//! Conversions end to end with a real ffmpeg (`MDM_TEST_FFMPEG`, else the one on PATH; the
//! test says so and passes without one): short clips made by ffmpeg itself (a test pattern and
//! a tone: nothing anyone owns) converted to every target, each result read back; a stopped
//! conversion leaves nothing behind. A stream's joined TS put in an MP4 as it is.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use mdm_tools::convert::{ConvertError, Job, Target, convert, probe};
use mdm_tools::direct::{Finish, Saved, SavedKind, SavedStream, finish};

fn ffmpeg() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MDM_TEST_FFMPEG").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// A clip of `seconds` made by ffmpeg: `video` its picture's encoder and size, `audio` its
/// sound's.
fn clip(ffmpeg: &Path, out: &Path, video: &[&str], audio: &[&str], size: &str, seconds: u32) {
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
    ])
    .arg(format!("testsrc2=size={size}:rate=30:duration={seconds}"))
    .args(["-f", "lavfi", "-i"])
    .arg(format!("sine=frequency=440:duration={seconds}"))
    .args(video)
    .args(audio)
    .arg("-shortest")
    .arg(out);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd.status().unwrap();
    assert!(status.success(), "the clip {out:?} is made");
}

fn job(ffmpeg: &Path, input: &Path, target: Target, hardware: bool) -> Job {
    Job {
        ffmpeg: ffmpeg.to_owned(),
        input: input.to_owned(),
        target,
        dir: input.parent().unwrap().to_owned(),
        hardware,
    }
}

fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".ddm-"))
        .collect()
}

#[test]
fn every_target_from_real_clips() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): the conversions aren't tried here");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    // An MP4 of H.264 and AAC (what phones play), and a WebM of VP9 and Opus (what they don't).
    let mp4 = dir.path().join("pattern.mp4");
    clip(
        &ff,
        &mp4,
        &["-c:v", "libopenh264", "-b:v", "6M"],
        &["-c:a", "aac"],
        "1280x720",
        3,
    );
    let webm = dir.path().join("pattern.webm");
    clip(
        &ff,
        &webm,
        &[
            "-c:v",
            "libvpx-vp9",
            "-b:v",
            "1M",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
        ],
        &["-c:a", "libopus"],
        "960x540",
        3,
    );
    let stop = AtomicBool::new(false);
    let seen = std::sync::Mutex::new(Vec::new());
    let progress = |f: f32| seen.lock().unwrap().push(f);

    // MP3 from a video: the sound alone, encoded.
    let done = convert(&job(&ff, &mp4, Target::Mp3(192), true), &progress, &stop).unwrap();
    assert_eq!(done.path, dir.path().join("pattern.mp3"));
    let m = probe(&ff, &done.path).unwrap();
    assert_eq!(m.audio.unwrap().codec, "mp3");
    assert!(m.video.is_none());
    assert!((m.duration.unwrap() - 3.0).abs() < 0.3, "{:?}", m.duration);
    assert_eq!(seen.lock().unwrap().last().copied(), Some(1.0));

    // M4A from AAC: copied, not encoded.
    let done = convert(&job(&ff, &mp4, Target::M4a, true), &progress, &stop).unwrap();
    assert!(done.remuxed);
    assert_eq!(probe(&ff, &done.path).unwrap().audio.unwrap().codec, "aac");

    // Phone MP4 from an MP4 phones play: the streams copied, beside the original.
    let done = convert(&job(&ff, &mp4, Target::Phone, true), &progress, &stop).unwrap();
    assert!(done.remuxed && done.encoder.is_none());
    assert_eq!(done.path, dir.path().join("pattern (phone).mp4"));

    // Phone MP4 from VP9 and Opus: encoded to H.264 and AAC (the card's encoder when one works,
    // the processor's otherwise).
    let done = convert(&job(&ff, &webm, Target::Phone, true), &progress, &stop).unwrap();
    assert!(!done.remuxed);
    eprintln!("phone MP4 encoded with {:?}", done.encoder);
    let m = probe(&ff, &done.path).unwrap();
    let v = m.video.unwrap();
    assert_eq!(v.codec, "h264");
    assert_eq!((v.width, v.height), (960, 540));
    assert_eq!(m.audio.unwrap().codec, "aac");
    // The same with the processor only.
    std::fs::remove_file(&done.path).unwrap();
    let done = convert(&job(&ff, &webm, Target::Phone, false), &progress, &stop).unwrap();
    assert!(done.encoder.is_some_and(|e| !e.hardware()));
    assert_eq!(probe(&ff, &done.path).unwrap().video.unwrap().codec, "h264");

    // A smaller video: smaller than the original.
    let done = convert(&job(&ff, &mp4, Target::Smaller, true), &progress, &stop).unwrap();
    let (old, new) = (
        std::fs::metadata(&mp4).unwrap().len(),
        std::fs::metadata(&done.path).unwrap().len(),
    );
    assert!(new < old, "{new} < {old}");

    // A sound file has no picture for a phone MP4.
    let mp3 = dir.path().join("pattern.mp3");
    assert_eq!(
        convert(&job(&ff, &mp3, Target::Phone, true), &progress, &stop),
        Err(ConvertError::NoVideo)
    );
    // Not a media file.
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "hello").unwrap();
    assert!(matches!(
        convert(&job(&ff, &text, Target::Mp3(320), true), &progress, &stop),
        Err(ConvertError::Unreadable(_))
    ));
    assert!(leftovers(dir.path()).is_empty(), "no temporary file left");
}

#[test]
fn a_stopped_conversion_leaves_nothing() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): the conversion isn't tried here");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let long = dir.path().join("long.webm");
    clip(
        &ff,
        &long,
        &[
            "-c:v",
            "libvpx-vp9",
            "-b:v",
            "300k",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
        ],
        &["-c:a", "libopus"],
        "640x360",
        60,
    );
    let stop = AtomicBool::new(false);
    let r = convert(
        &job(&ff, &long, Target::Smaller, false),
        &|f| {
            if f > 0.05 {
                stop.store(true, Ordering::Relaxed);
            }
        },
        &stop,
    );
    assert_eq!(r, Err(ConvertError::Stopped));
    assert!(!dir.path().join("long (smaller).mp4").exists());
    assert!(leftovers(dir.path()).is_empty());
}

/// The menu's MP4 row: a single stream's joined MPEG-TS put in an MP4 as it is, its sound AAC
/// (ADTS frames made MP4's) or MP3 (as it is); the TS gone, the MP4 as long; nothing encoded.
#[test]
fn a_joined_ts_is_put_in_an_mp4() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): the MP4 isn't tried here");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    for (sound, codec) in [("aac", "aac"), ("libmp3lame", "mp3")] {
        let ts = dir.path().join(format!("Lesson.{codec}.fddm.ts"));
        clip(
            &ff,
            &ts,
            &["-c:v", "libopenh264", "-b:v", "2M"],
            &["-c:a", sound, "-f", "mpegts"],
            "640x360",
            4,
        );
        let saved = Saved {
            output: dir.path().join(format!("Lesson {codec}.mp4")),
            streams: vec![SavedStream {
                format_id: "hls".into(),
                path: ts.clone(),
                url: "http://127.0.0.1/v/index.m3u8".parse().unwrap(),
                kind: SavedKind::Hls,
                size: None,
                exact: false,
                extra: None,
                extra_key: None,
                headers: Vec::new(),
                browser: None,
            }],
            finish: Finish::Remux,
            manifest: None,
            extras: Default::default(),
            captions: Vec::new(),
        };
        let done = finish(&saved, Some(&ff), &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{codec}: {e:?}"));
        assert_eq!(done, dir.path().join(format!("Lesson {codec}.mp4")));
        assert!(!ts.exists(), "{codec}: the TS is removed");
        let m = probe(&ff, &done).unwrap();
        assert_eq!(m.video.unwrap().codec, "h264");
        assert_eq!(m.audio.unwrap().codec, codec);
        assert!((m.duration.unwrap() - 4.0).abs() < 0.3, "{:?}", m.duration);
        assert!(leftovers(dir.path()).is_empty());
    }
    // No ffmpeg: kept as the TS it is.
    let ts = dir.path().join("Alone.fddm.ts");
    clip(
        &ff,
        &ts,
        &["-c:v", "libopenh264"],
        &["-c:a", "aac", "-f", "mpegts"],
        "320x180",
        1,
    );
    let saved = Saved {
        output: dir.path().join("Alone.mp4"),
        streams: vec![SavedStream {
            format_id: "hls".into(),
            path: ts,
            url: "http://127.0.0.1/v/index.m3u8".parse().unwrap(),
            kind: SavedKind::Hls,
            size: None,
            exact: false,
            extra: None,
            extra_key: None,
            headers: Vec::new(),
            browser: None,
        }],
        finish: Finish::Remux,
        manifest: None,
        extras: Default::default(),
        captions: Vec::new(),
    };
    let kept = finish(&saved, None, &AtomicBool::new(false)).unwrap();
    assert_eq!(kept, dir.path().join("Alone.ts"));
}

/// An fMP4 stream's joined pieces: an ordinary MP4 in the end, its index at its start, as long
/// and as it was; without ffmpeg, the file as it came.
#[test]
fn a_joined_fmp4_gets_its_index() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): the index isn't tried here");
        return;
    };
    let kinds = |f: &Path| {
        let (bytes, mut at, mut kinds) = (std::fs::read(f).unwrap(), 0, Vec::new());
        while at + 8 <= bytes.len() {
            let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            kinds.push(String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned());
            at += size.max(8);
        }
        kinds
    };
    for with in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("Lesson.fddm.mp4");
        clip(
            &ff,
            &part,
            &["-c:v", "libopenh264", "-b:v", "1M"],
            &["-c:a", "aac", "-movflags", "frag_keyframe+empty_moov"],
            "640x360",
            4,
        );
        assert!(kinds(&part).iter().any(|k| k == "moof"));
        let saved = Saved {
            output: dir.path().join("Lesson.mp4"),
            streams: vec![SavedStream {
                format_id: "hls".into(),
                path: part,
                url: "http://127.0.0.1/v/index.m3u8".parse().unwrap(),
                kind: SavedKind::Hls,
                size: None,
                exact: false,
                extra: None,
                extra_key: None,
                headers: Vec::new(),
                browser: None,
            }],
            finish: Finish::One,
            manifest: None,
            extras: Default::default(),
            captions: Vec::new(),
        };
        let program = with.then_some(ff.as_path());
        let done = finish(&saved, program, &AtomicBool::new(false)).unwrap();
        assert_eq!(done, dir.path().join("Lesson.mp4"));
        let kinds = kinds(&done);
        let at = |kind: &str| kinds.iter().position(|k| k == kind);
        assert_eq!(at("moof").is_none(), with, "{kinds:?}");
        if with {
            assert!(at("moov") < at("mdat"), "{kinds:?}");
            let m = probe(&ff, &done).unwrap();
            assert!(m.video.is_some() && m.audio.is_some());
            assert!((m.duration.unwrap() - 4.0).abs() < 0.3, "{:?}", m.duration);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
