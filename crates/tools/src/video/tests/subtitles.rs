//! Subtitles (#68): the arguments asked for, the refusals read from yt-dlp's warnings, a translation
//! and what it translates, the files beside the video.

use super::*;

/// The subtitle arguments (#68): none asked, none passed; beside the video as SRT with
/// ffmpeg, the site's own format without; embedded only with ffmpeg; every uploader's
/// language but a live stream's chat.
#[test]
fn subtitle_arguments() {
    let subs = |langs: &[&str], automatic: bool, embed: bool| Subs {
        langs: langs.iter().map(|l| l.to_string()).collect(),
        automatic,
        embed,
        ..Default::default()
    };
    let s = |v: Vec<String>| v.join(" ");
    assert!(subtitle_args(&Subs::default(), true).is_empty());
    assert_eq!(
        s(subtitle_args(&subs(&["fr"], false, false), true)),
        "--write-subs --sub-langs fr --sub-format srt/best --convert-subs srt --ignore-errors"
    );
    assert_eq!(
        s(subtitle_args(&subs(&["fr"], false, false), false)),
        "--write-subs --sub-langs fr --sub-format srt/vtt/best --ignore-errors"
    );
    assert_eq!(
        s(subtitle_args(&subs(&["en-orig"], true, true), true)),
        "--write-auto-subs --sub-langs en-orig --sub-format srt/best --convert-subs srt --embed-subs --ignore-errors"
    );
    assert_eq!(
        s(subtitle_args(&subs(&[ALL_UPLOADERS], false, true), true)),
        "--sub-langs all,-live_chat --sub-format srt/best --convert-subs srt --embed-subs --ignore-errors"
    );
    // Embedding needs ffmpeg: without it they're saved beside the video.
    assert_eq!(
        s(subtitle_args(&subs(&["de", "fr"], false, true), false)),
        "--write-subs --sub-langs de,fr --sub-format srt/vtt/best --ignore-errors"
    );
    // Several languages, the uploader's and automatic ones: both asked for (embedding asks for
    // the uploader's itself).
    let both = |embed: bool| Subs {
        with_uploaders: true,
        ..subs(&["de", "hr"], true, embed)
    };
    assert_eq!(
        s(subtitle_args(&both(false), true)),
        "--write-auto-subs --write-subs --sub-langs de,hr --sub-format srt/best --convert-subs srt --ignore-errors"
    );
    assert_eq!(
        s(subtitle_args(&both(true), true)),
        "--write-auto-subs --sub-langs de,hr --sub-format srt/best --convert-subs srt --embed-subs --ignore-errors"
    );
}

/// yt-dlp's warnings for subtitles it couldn't get (#68): each language once, a site's
/// "too many requests" told apart from other reasons, other warnings ignored.
#[test]
fn refused_subtitles_from_the_warnings() {
    let w: Vec<String> = [
        "Unable to download video subtitles for 'en': HTTP Error 429: Too Many Requests",
        "[youtube] abc: Some formats are missing",
        "Unable to download video subtitles for 'de': HTTP Error 404: Not Found",
        "Unable to download video subtitles for 'en': HTTP Error 429: Too Many Requests",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        subtitle_failures(&w),
        [
            ("en".to_string(), SubReason::TooManyRequests),
            (
                "de".to_string(),
                SubReason::Other("HTTP Error 404: Not Found".into())
            ),
        ]
    );
    assert!(subtitle_failures(&[]).is_empty());
    // The retry fetches only those, beside the video, never into it.
    let r = SubsRetry {
        automatic: true,
        with_uploaders: false,
        embed: true,
        ffmpeg: true,
        base: vec!["-o".into(), "x.%(ext)s".into()],
    };
    assert_eq!(
        r.args(&["en".into()]).join(" "),
        "-o x.%(ext)s --skip-download --write-auto-subs --sub-langs en --sub-format srt/best --convert-subs srt --ignore-errors"
    );
    let info = serde_json::json!({"automatic_captions": {"en": [{"name": "English"}]}});
    assert_eq!(sub_name(&info, "en"), "English");
    assert_eq!(sub_name(&info, "ru"), "ru");
}

/// A machine translation asked for (YouTube's `tlang=`, which it refuses to programs) comes
/// with the subtitles it translates as a stand-in: YouTube's captions of the language spoken
/// (`<lang>-orig` first), else the uploader's in that language (`--write-subs` then too).
/// Nothing is added for what isn't a translation, nor what is asked for itself.
#[test]
fn a_translation_comes_with_what_it_translates() {
    let tt = |q: &str| format!("https://www.youtube.com/api/timedtext?v=x&{q}&fmt=srt");
    let info = serde_json::json!({
        "subtitles": {"de": [{"url": tt("lang=de")}]},
        "automatic_captions": {
            "id": [{"url": tt("kind=asr&lang=id")}],
            "id-orig": [{"url": tt("kind=asr&lang=id")}],
            "en": [{"url": tt("kind=asr&lang=id&tlang=en")}],
            "fr": [{"url": tt("lang=de&tlang=fr")}],
        }
    });
    let args = |langs: &str| -> Vec<String> {
        ["--write-auto-subs", "--sub-langs", langs, "--ignore-errors"]
            .map(String::from)
            .to_vec()
    };
    let o = translation_originals(&args("en"), &info);
    assert_eq!(
        o,
        [Original {
            translated: "en".into(),
            original: "id-orig".into(),
            uploaders: false
        }]
    );
    assert_eq!(
        with_originals(&args("en"), &o).join(" "),
        "--write-auto-subs --sub-langs en,id-orig --ignore-errors"
    );
    // A translation of the uploader's German.
    let o = translation_originals(&args("fr"), &info);
    assert_eq!((o[0].original.as_str(), o[0].uploaders), ("de", true));
    assert_eq!(
        with_originals(&args("fr"), &o).join(" "),
        "--write-auto-subs --write-subs --sub-langs fr,de --ignore-errors"
    );
    // Not translations, or the original asked for too: nothing added.
    assert!(translation_originals(&args("id-orig"), &info).is_empty());
    assert!(translation_originals(&args("en,id-orig"), &info).is_empty());
    assert!(translation_originals(&["--write-subs".to_string()], &info).is_empty());
    assert!(crate::resolve::is_translation(&tt("lang=id&tlang=en")));
    assert!(!crate::resolve::is_translation(&tt("lang=id")));
}

/// Languages wanted on any video (a whole playlist's) become what each one has of them: its own
/// codes, automatic captions and translations only where the uploader wrote none, and what it
/// has nothing in told apart; none of them, nothing is asked for at all.
#[test]
fn wanted_languages_on_each_video() {
    let tt = |q: &str| format!("https://www.youtube.com/api/timedtext?v=x&{q}");
    let info = serde_json::json!({
        "language": "fr",
        "subtitles": {"en-GB": [{"url": tt("lang=en-GB")}]},
        "automatic_captions": {
            "fr": [{"url": tt("kind=asr&lang=fr")}],
            "hr": [{"url": tt("kind=asr&lang=fr&tlang=hr")}],
        }
    });
    let asked = |langs: &[&str], automatic: bool| {
        let langs: Vec<String> = langs.iter().map(|l| l.to_string()).collect();
        SubsAsked {
            wish: Some(Subs::wanted(&langs, automatic, false)),
            retry: Some(SubsRetry {
                automatic,
                with_uploaders: false,
                embed: false,
                ffmpeg: false,
                base: Vec::new(),
            }),
        }
    };
    let run = |a: &SubsAsked| {
        let h = a.on(&["-f".into(), "b".into()], &info);
        let missing: Vec<String> = h.missing.iter().map(|m| m.name.clone()).collect();
        (h.ours.join(" "), h.retry, missing)
    };
    let (ours, retry, missing) = run(&asked(&["en", "hr", "ja"], true));
    assert_eq!(
        ours,
        "-f b --write-auto-subs --write-subs --sub-langs en-GB,hr --sub-format srt/vtt/best --ignore-errors"
    );
    assert!(retry.is_some_and(|r| r.automatic && r.with_uploaders));
    assert_eq!(missing, ["Japanese"]);
    // Only what the uploader wrote.
    let (ours, retry, missing) = run(&asked(&["en", "hr"], false));
    assert!(ours.contains("--write-subs --sub-langs en-GB "), "{ours}");
    assert!(retry.is_some_and(|r| !r.automatic));
    assert_eq!(missing, ["Croatian"]);
    // Nothing of what is wanted: no subtitles in the run, so DDM can finish the video itself.
    let (ours, retry, missing) = run(&asked(&["ja"], true));
    assert_eq!((ours.as_str(), retry.is_none()), ("-f b", true));
    assert_eq!(missing, ["Japanese"]);
    // One page's own codes are asked for as they are.
    let h = SubsAsked::default().on(&["-f".into()], &info);
    assert!(h.ours == ["-f"] && h.missing.is_empty());
    // A translation a page lists with the uploader's own: among those then, when they are wanted.
    let info = serde_json::json!({"subtitles": {
        "fr": [{"url": tt("lang=fr")}],
        "hr": [{"url": tt("lang=fr&tlang=hr")}],
    }});
    for (automatic, langs, missing) in [(true, "fr,hr", 0), (false, "fr", 1)] {
        let h = asked(&["fr", "hr"], automatic).on(&["-f".into(), "b".into()], &info);
        let ours = h.ours.join(" ");
        let want = format!(" --write-subs --sub-langs {langs} ");
        assert!(ours.contains(&want) && !ours.contains("auto"), "{ours}");
        assert_eq!(h.missing.len(), missing, "{automatic}");
    }
}

/// A site that refuses its translations again and again is asked less and less: a third refusal
/// in a row, and no video waits to ask it once more; one given, and all is as before.
#[test]
fn a_refusing_site_is_left_alone() {
    let site = "captions.example";
    let p = std::sync::Mutex::new(running());
    let ask = || match pace::ask(site, &p) {
        pace::Ask::Now(_) => "now",
        pace::Ask::Not => "not",
        pace::Ask::Stopped => "stopped",
    };
    assert_eq!(ask(), "now");
    for _ in 0..3 {
        assert!(pace::worth_waiting(site));
        pace::answered(site, false);
    }
    assert!(!pace::worth_waiting(site));
    assert_eq!(ask(), "not", "asked a moment ago, and refusing");
    pace::answered(site, true);
    assert!(pace::worth_waiting(site));
    // Stopped while it waits for its turn (the last one's was a moment ago).
    p.lock().unwrap().state = State::Stopped;
    assert_eq!(ask(), "stopped");
    assert!(pace::worth_waiting("other.example"), "each site by itself");
}

fn running() -> Progress {
    Progress {
        state: State::Running,
        downloaded: 0,
        total: None,
        exact: None,
        speed: 0.0,
        events: Vec::new(),
        side_files: Vec::new(),
        sub_problems: Vec::new(),
        missing: None,
        engine: None,
        helper: None,
        place: None,
        finishing: false,
        failure: None,
        saved: None,
        waits: None,
    }
}

/// The files found beside a finished video are its own subtitles only.
#[test]
fn side_files_are_the_videos_subtitles() {
    let dir = tempfile::tempdir().unwrap();
    for f in [
        "Talk.mp4",
        "Talk.fr.srt",
        "Talk.en-orig.vtt",
        "Talk.part",
        "Talk 2.en.srt",
        "Other.fr.srt",
        "Talk.jpg",
    ] {
        std::fs::write(dir.path().join(f), b"x").unwrap();
    }
    let names: Vec<String> = side_files(&dir.path().join("Talk.mp4"))
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["Talk.en-orig.vtt", "Talk.fr.srt"]);
}
