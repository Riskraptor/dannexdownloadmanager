use super::*;

fn sound(codec: &str, channels: u32, bitrate: Option<u32>) -> Audio {
    Audio {
        codec: codec.into(),
        channels: Some(channels),
        bitrate,
    }
}

#[test]
fn a_choice_says_what_its_recording_holds() {
    let out = |s: &str| match Holds::of(s, "") {
        Holds::Sound(out) => out.map(|o| o.format),
        Holds::All => panic!("{s} is a sound"),
    };
    assert_eq!(out("mp3:192"), Some("mp3"));
    assert_eq!(out("opus:"), Some("opus"));
    assert_eq!(out("flac:"), Some("flac"));
    assert_eq!(out("ba"), None);
    assert_eq!(Holds::of("b", "m4a"), Holds::Sound(None), "by its file");
    assert_eq!(Holds::of("b", "mp4"), Holds::All);
    assert_eq!(
        Holds::of("bv*[height=720]+ba/b[height=720]", ""),
        Holds::All
    );
}

/// What each choice makes of a broadcast's sound: copied when it is that already, encoded else.
#[test]
fn each_choice_makes_its_own_file() {
    let made = |choice: &str, of: &Audio| {
        let (ext, args) = match Holds::of(choice, "") {
            Holds::Sound(out) => made_as(out.as_ref(), of),
            Holds::All => panic!("{choice} is a sound"),
        };
        (ext, args.join(" "))
    };
    let aac = sound("aac", 2, Some(128));
    let of = |ext: &'static str, args: &str| (ext, args.to_owned());
    assert_eq!(
        made("mp3:192", &aac),
        of("mp3", "-c:a libmp3lame -b:a 192k -f mp3")
    );
    assert_eq!(
        made("mp3:0", &aac),
        of("mp3", "-c:a libmp3lame -q:a 0 -f mp3"),
        "the best variable bitrate"
    );
    assert_eq!(
        made("opus:", &aac),
        of("opus", "-c:a libopus -b:a 160k -f opus")
    );
    assert_eq!(made("flac:", &aac), of("flac", "-c:a flac -f flac"));
    assert_eq!(
        made("ba", &aac),
        of("m4a", "-c:a copy -movflags +faststart -f ipod")
    );
    // A radio's own MP3 stays one; it is encoded only to make it smaller.
    let radio = sound("mp3", 2, Some(128));
    assert_eq!(made("ba", &radio), of("mp3", "-c:a copy -f mp3"));
    assert_eq!(made("mp3:192", &radio), of("mp3", "-c:a copy -f mp3"));
    assert_eq!(made("mp3:0", &radio), of("mp3", "-c:a copy -f mp3"));
    let large = sound("mp3", 2, Some(320));
    assert_eq!(
        made("mp3:128", &large),
        of("mp3", "-c:a libmp3lame -b:a 128k -f mp3")
    );
    // Opus and FLAC as they are, when they are.
    let opus = sound("opus", 2, None);
    assert_eq!(made("opus:", &opus), of("opus", "-c:a copy -f opus"));
    assert_eq!(made("ba", &opus), of("opus", "-c:a copy -f opus"));
    let flac = sound("flac", 2, None);
    assert_eq!(made("flac:", &flac), of("flac", "-c:a copy -f flac"));
    // A sound no other file holds, and one of more than two speakers.
    let ac3 = sound("ac3", 6, Some(448));
    assert_eq!(made("ba", &ac3), of("mka", "-c:a copy -f matroska"));
    assert_eq!(
        made("opus:", &ac3),
        of("opus", "-c:a libopus -b:a 160k -ac 2 -f opus")
    );
    assert_eq!(made("flac:", &ac3), of("flac", "-c:a flac -f flac"));
}

/// The run's own conversion is DDM's to make: nothing else of its arguments goes.
#[test]
fn a_run_records_without_converting() {
    let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(
        unconverted(args(
            "-f ba/b -x --audio-format mp3 --audio-quality 192K -o Live.%(ext)s"
        )),
        args("-f ba/b -o Live.%(ext)s")
    );
    assert_eq!(unconverted(args("-f b --newline")), args("-f b --newline"));
}

/// The real joining helper (`MDM_TEST_FFMPEG`, else the one on PATH).
fn ffmpeg() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MDM_TEST_FFMPEG").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let name = format!("ffmpeg{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
}

/// A broadcast of 20 s (a test pattern and a tone, nothing anyone owns) as `part`, cut in the
/// middle of a packet after about `of_ten` tenths, as Stop leaves it. `picture`: with one.
fn recorded_as(ffmpeg: &Path, part: &Path, picture: bool, audio: &[&str], of_ten: usize) {
    let whole = part.with_extension("whole");
    assert!(
        run_ffmpeg(ffmpeg, |cmd| {
            if picture {
                cmd.args(["-f", "lavfi", "-i"])
                    .arg("testsrc2=size=320x180:rate=25:duration=20");
            }
            cmd.args(["-f", "lavfi", "-i"])
                .arg("sine=frequency=440:duration=20")
                .args(["-c:v", "mpeg2video"])
                .args(audio)
                .arg(&whole);
        }),
        "the broadcast is made"
    );
    let bytes = std::fs::read(&whole).unwrap();
    std::fs::write(part, &bytes[..bytes.len() * of_ten / 10 + 37]).unwrap();
    std::fs::remove_file(whole).unwrap();
}

const AAC_TS: [&str; 6] = ["-c:a", "aac", "-b:a", "96k", "-f", "mpegts"];

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

/// Stopped, a recording with its picture becomes the sound its choice asked for: that file alone,
/// with no picture in it, as long as what was recorded.
#[test]
fn a_stopped_recording_becomes_the_sound_chosen() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): not tried here");
        return;
    };
    for (choice, name, codec) in [
        ("mp3:192", "Live.mp3", "mp3"),
        ("mp3:0", "Live.mp3", "mp3"),
        ("opus:", "Live.opus", "opus"),
        ("flac:", "Live.flac", "flac"),
        ("ba", "Live.m4a", "aac"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let part = d.join("Live.mp4.part");
        recorded_as(&ff, &part, true, &AAC_TS, 7);
        let came = probe(&ff, &part).unwrap();
        assert!(came.video.is_some() && came.audio.is_some(), "{came:?}");
        let holds = Holds::of(choice, "");
        let kept = keep(d, "Live", Some(&ff), None, Runs::Follow, &holds).unwrap();
        assert_eq!(kept.file, d.join(name), "{choice}: {:?}", kept.notes);
        assert_eq!(names(d), [name], "{choice}");
        let is = probe(&ff, &kept.file).unwrap();
        assert!(is.video.is_none() && is.cover.is_none(), "{choice}: {is:?}");
        assert_eq!(is.audio.unwrap().codec, codec);
        let (is, of) = (is.duration.unwrap(), came.duration.unwrap());
        assert!((is - of).abs() < 1.0, "{choice}: {is} s of {of} s");
        assert!(!kept.as_it_was && kept.beside.is_empty());
    }
}

/// A radio: its MP3 stays the MP3 it is, though its header speaks of more than came; two runs of
/// it follow each other in one file.
#[test]
fn a_radio_stays_as_it_is_sent() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): not tried here");
        return;
    };
    let mp3 = ["-c:a", "libmp3lame", "-b:a", "128k", "-f", "mp3"];
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    recorded_as(&ff, &d.join("Radio.mp3.part"), false, &mp3, 5);
    let holds = Holds::of("ba", "mp3");
    let kept = keep(d, "Radio", Some(&ff), None, Runs::Follow, &holds).unwrap();
    assert_eq!(kept.file, d.join("Radio.mp3"), "{:?}", kept.notes);
    let one = probe(&ff, &kept.file).unwrap();
    assert_eq!(one.audio.unwrap().codec, "mp3");
    assert!((one.duration.unwrap() - 10.0).abs() < 1.0);

    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    recorded_as(&ff, &d.join("Radio.mp3.part"), false, &mp3, 5);
    assert_eq!(put_aside(d, "Radio"), Ok(1));
    recorded_as(&ff, &d.join("Radio.mp3.part"), false, &mp3, 3);
    let kept = keep(d, "Radio", Some(&ff), None, Runs::Follow, &holds).unwrap();
    assert_eq!(names(d), ["Radio.mp3"], "{:?}", kept.notes);
    let both = probe(&ff, &kept.file).unwrap().duration.unwrap();
    assert!((both - 16.0).abs() < 1.5, "{both} s");
}

/// A broadcast that ended by itself gets the same file, in the place of the one it was saved as.
#[test]
fn a_broadcast_that_ended_becomes_it_too() {
    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): not tried here");
        return;
    };
    for (choice, saved, name) in [
        ("flac:", "Live.mp4", "Live.flac"),
        ("ba", "Live.m4a", "Live.m4a"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let file = d.join(saved);
        recorded_as(&ff, &file, true, &AAC_TS, 9);
        let ended = Some(file);
        let holds = Holds::of(choice, "");
        let kept = keep(d, "Live", Some(&ff), ended, Runs::Follow, &holds).unwrap();
        assert_eq!(kept.file, d.join(name), "{:?}", kept.notes);
        assert_eq!(names(d), [name]);
        assert!(probe(&ff, &kept.file).unwrap().video.is_none());
    }
}

/// Nothing is lost when the sound can't be made: a recording without any, or no helper there.
#[test]
fn what_cant_be_made_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let part = d.join("Live.mp4.part");
    std::fs::write(&part, [7u8; 5000]).unwrap();
    let holds = Holds::of("flac:", "");
    let kept = keep(d, "Live", None, None, Runs::Follow, &holds).unwrap();
    assert_eq!(std::fs::read(&kept.file).unwrap(), [7u8; 5000]);
    assert!(kept.as_it_was);
    assert!(kept.notes[0].contains("couldn't be made into a FLAC"));

    let Some(ff) = ffmpeg() else {
        eprintln!("no ffmpeg (MDM_TEST_FFMPEG, PATH): not tried here");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let part = d.join("Live.mp4.part");
    assert!(run_ffmpeg(&ff, |cmd| {
        cmd.args(["-f", "lavfi", "-i"])
            .arg("testsrc2=size=320x180:rate=25:duration=5")
            .args(["-c:v", "mpeg2video", "-f", "mpegts"])
            .arg(&part);
    }));
    let kept = keep(d, "Live", Some(&ff), None, Runs::Follow, &holds).unwrap();
    assert_eq!(names(d), ["Live.mp4"], "{:?}", kept.notes);
    assert!(probe(&ff, &kept.file).unwrap().video.is_some());
    assert!(kept.notes[0].contains("couldn't be made into a FLAC"));
}
