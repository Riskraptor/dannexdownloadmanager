//! Subtitles a site refuses (#68): never the video's failure, tried again once, a machine
//! translation refused in its own way.

use super::*;

pub(super) fn checks(me: &Path) {
    let subs = |langs: &[&str], embed: bool| Subs {
        langs: langs.iter().map(|l| l.to_string()).collect(),
        automatic: true,
        embed,
        ..Default::default()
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
/// refuses to programs much of the time (HTTP 429 "automated queries"), while the captions of the
/// language spoken come. Asked for in the same run with those captions, then by itself twice, a
/// little later each time; still refused, it leaves them in its place and says so; given, at
/// once or later, it leaves no stand-in behind. A site that goes on refusing isn't asked for
/// every video after that.
pub(super) fn translation_checks(me: &Path) {
    let english = Subs {
        langs: vec!["en".into()],
        automatic: true,
        ..Default::default()
    };
    let page = "https://video.example/translated";

    // Refused once: the second try brings it, and the stand-in goes.
    let (p, files, _out) = download_page(me, page, "refuse-once", &english);
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.en.srt", "Talk.mp4"]);
    assert!(p.sub_problems.is_empty(), "{:?}", p.sub_problems);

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
    assert_eq!(tries.trim(), "3", "with the video, and twice after it");
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|t| t.contains("refused its translation of the subtitles into en")),
        "{log:?}"
    );

    // The next video a moment later: the site is refusing them, so nothing is asked of it; the
    // captions it would translate are there all the same.
    let (p, files, out) = download_page(me, page, "refuse-always", &english);
    assert_eq!(files, ["Talk.mp4", "Talk.ru-orig.srt"]);
    assert_eq!(p.sub_problems[0].reason, SubReason::Translation);
    let tries = std::fs::read_to_string(out.path().join("tries.txt")).unwrap();
    assert_eq!(tries.trim(), "1", "{:?}", log_of(&p));
    let args = std::fs::read_to_string(out.path().join("args.txt")).unwrap();
    assert!(
        !args.lines().any(|a| a.split(',').any(|l| l == "en")),
        "{args}"
    );

    // Asked again after a while. The translation given: only it is left.
    std::thread::sleep(Duration::from_secs(3));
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

/// Languages wanted on any video (a whole playlist's choice), found in each one's own list: the
/// uploader's under its own code, the site's captions of the language spoken; one the video
/// hasn't got is told, and never costs the video.
pub(super) fn wanted_checks(me: &Path) {
    let wanted = |langs: &[&str], automatic: bool| {
        let langs: Vec<String> = langs.iter().map(|l| l.to_string()).collect();
        Subs::wanted(&langs, automatic, false)
    };
    let page = "https://video.example/uploaders";
    let (p, files, _out) = download_page(me, page, "give", &wanted(&["de", "ru", "ja"], true));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(files, ["Talk.de-AT.srt", "Talk.mp4", "Talk.ru.srt"]);
    assert_eq!(p.sub_problems.len(), 1, "{:?}", p.sub_problems);
    assert_eq!(
        (p.sub_problems[0].name.as_str(), &p.sub_problems[0].reason),
        ("Japanese", &SubReason::NotThere)
    );
    // Only what people wrote: the speech the site heard isn't taken for Russian.
    let (p, files, _out) = download_page(me, page, "give", &wanted(&["de", "ru"], false));
    assert_eq!(files, ["Talk.de-AT.srt", "Talk.mp4"]);
    assert_eq!(p.sub_problems[0].name, "Russian");
}

/// The subtitles alone: no video comes, the first language asked for is the download and the
/// others are beside it; with none to be had, the download says so.
pub(super) fn alone_checks(me: &Path) {
    let subs = |langs: &[&str]| Subs {
        langs: langs.iter().map(|l| l.to_string()).collect(),
        automatic: true,
        ..Default::default()
    };
    let (p, files, out) = download_as(me, "give", &subs(&["ru", "en"]), "subs:", "Talk");
    assert_eq!(p.state, State::Done(out.path().join("Talk.ru.srt")));
    assert_eq!(files, ["Talk.en.srt", "Talk.ru.srt"]);
    assert_eq!(p.side_files, [out.path().join("Talk.en.srt")]);
    let args = std::fs::read_to_string(out.path().join("args.txt")).unwrap();
    assert!(args.lines().any(|a| a == "--skip-download"), "{args}");

    // One refused: the other is the download, and it is told.
    let (p, files, out) = download_as(me, "refuse-always", &subs(&["en", "ru"]), "subs:", "Talk");
    assert_eq!(p.state, State::Done(out.path().join("Talk.ru.srt")));
    assert_eq!(files, ["Talk.ru.srt"]);
    assert_eq!(p.sub_problems.len(), 1, "{:?}", p.sub_problems);

    // Refused, and nothing else asked for: never "saved".
    let (p, files, _out) = download_as(me, "refuse-always", &subs(&["en"]), "subs:", "Talk");
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
    assert_eq!(p.failure, Some(mdm_tools::video::Failure::NoSubtitles));
    assert!(files.is_empty(), "{files:?}");

    // Languages wanted on any video, of which this one has none.
    let wanted = Subs::wanted(&["ja".to_owned()], true, false);
    let (p, files, _out) = download_as(me, "give", &wanted, "subs:", "Talk");
    assert_eq!(p.failure, Some(mdm_tools::video::Failure::NoSubtitles));
    assert!(files.is_empty(), "{files:?}");
}
