//! Subtitles a site refuses (#68): never the video's failure, tried again once, a machine
//! translation refused in its own way.

use super::*;

pub(super) fn checks(me: &Path) {
    let subs = |langs: &[&str], embed: bool| Subs {
        langs: langs.iter().map(|l| l.to_string()).collect(),
        automatic: true,
        with_uploaders: false,
        embed,
    };

    // English refused every time: the video and the Russian ones are saved, English is told.
    let (p, files) = download(me, "refuse-always", &subs(&["en", "ru"], false));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.mp4", "Talk.ru.srt"]);
    assert_eq!(p.sub_problems.len(), 1, "{:?}", p.sub_problems);
    let problem = &p.sub_problems[0];
    assert_eq!(
        (
            problem.code.as_str(),
            problem.name.as_str(),
            &problem.reason,
            problem.beside
        ),
        ("en", "English", &SubReason::TooManyRequests, false)
    );
    let log: Vec<&str> = p.events.iter().map(|(_, t)| t.as_str()).collect();
    assert!(
        log.iter()
            .any(|t| t.starts_with("Subtitles in en couldn't be downloaded")),
        "{log:?}"
    );

    // Refused once only: the second try, after the pause, brings them.
    let (p, files) = download(me, "refuse-once", &subs(&["en"], false));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.en.srt", "Talk.mp4"]);
    assert!(p.sub_problems.is_empty(), "{:?}", p.sub_problems);
    assert_eq!(
        p.side_files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        ["Talk.en.srt"]
    );

    // Asked into the video (no ffmpeg here, so beside it): still never the video's failure.
    let (p, files) = download(me, "refuse-always", &subs(&["en"], true));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);
    assert_eq!(p.sub_problems.len(), 1);
}

/// The owner's report (0.6.5): English subtitles of an Indonesian video "couldn't be downloaded:
/// youtube.com refused (too many requests)". They were YouTube's machine translation, which it
/// refuses to every program at once and again later (HTTP 429 "automated queries"), while the
/// captions of the language spoken come. Asked for in the same run with those captions, the
/// translation refused leaves them in its place and says so, without the pointless pause and
/// second run; given, it leaves no stand-in behind.
pub(super) fn translation_checks(me: &Path) {
    let english = Subs {
        langs: vec!["en".into()],
        automatic: true,
        with_uploaders: false,
        embed: false,
    };
    let page = "https://video.example/translated";
    let (p, files, out) = download_page(me, page, "refuse-always", &english);
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.mp4", "Talk.ru-orig.srt"]);
    assert_eq!(p.sub_problems.len(), 1, "{:?}", p.sub_problems);
    let problem = &p.sub_problems[0];
    assert_eq!(
        (
            problem.code.as_str(),
            problem.name.as_str(),
            &problem.reason,
            problem.instead.as_deref()
        ),
        (
            "en",
            "English",
            &SubReason::Translation,
            Some("Russian (Original)")
        )
    );
    let tries = std::fs::read_to_string(out.path().join("tries.txt")).unwrap();
    assert_eq!(
        tries.trim(),
        "1",
        "one run: no second one for a translation"
    );
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|t| t.contains("refused its translation of the subtitles into en")),
        "{log:?}"
    );

    // The translation given: only it is left.
    let (p, files, _out) = download_page(me, page, "give", &english);
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.en.srt", "Talk.mp4"]);
    assert!(p.sub_problems.is_empty(), "{:?}", p.sub_problems);

    // Not a translation (the page names no address that asks for one): refused, it is still
    // asked again after the pause, as before.
    let (p, _files, out) =
        download_page(me, "https://video.example/talk", "refuse-always", &english);
    assert_eq!(p.sub_problems[0].reason, SubReason::TooManyRequests);
    let tries = std::fs::read_to_string(out.path().join("tries.txt")).unwrap();
    assert_eq!(tries.trim(), "2");
}
