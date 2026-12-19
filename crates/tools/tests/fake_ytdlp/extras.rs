//! What a finished file is given: the chapters its page lists, as the picture and the sound are
//! joined or after, and a song's cover, the page's picture. From a lab server, with the fake
//! ffmpeg, which puts what it is given after each other.

use super::*;
use mdm_labserver::{Config, LabServer};
use mdm_tools::video::Take;

/// How many times `what` is in `bytes`.
fn count(bytes: &[u8], what: &[u8]) -> usize {
    bytes.windows(what.len()).filter(|w| *w == what).count()
}

pub(super) fn extras_checks(me: &Path) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let video = format!(
        r#"{{"format_id": "137", "ext": "mp4", "protocol": "https", "filesize": 1048576,
            "vcodec": "avc1", "acodec": "none", "url": "{}"}}"#,
        lab.url("/gen/1M/v.mp4?seed=1")
    );
    let sound = format!(
        r#"{{"format_id": "140", "ext": "m4a", "protocol": "https", "filesize": 65536,
            "vcodec": "none", "acodec": "mp4a", "url": "{}"}}"#,
        lab.url("/gen/64K/a.m4a?seed=2")
    );
    let page = |formats: &str| {
        format!(
            r#"{{"id": "talk", "title": "Talk", "ext": "mp4", "duration": 60,
                "track": "A tone", "artist": "Nobody", "thumbnail": "{}",
                "chapters": [{{"start_time": 0, "end_time": 20, "title": "One"}},
                             {{"start_time": 20, "end_time": 60, "title": "Two"}}],
                "formats": [{formats}]}}"#,
            lab.url("/lists/cover.png")
        )
    };
    let run = |page: &str, selector: &str, take: &Take| {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(tools.path().join("page.json"), page).unwrap();
        let ffmpeg = fake_ffmpeg_in(me, tools.path());
        let job = VideoJob::start_with(
            &fake_in(me, tools.path()),
            "https://video.example/talk",
            selector,
            out.path(),
            "Talk",
            None,
            Some(&ffmpeg),
            None,
            &Default::default(),
            &Subs::default(),
            None,
            Some(mdm_tools::streams::Engine {
                handle: rt.handle().clone(),
                opts: Default::default(),
            }),
            take,
        )
        .expect("started");
        (out, ended(&job))
    };
    let saved = |page: &str, selector: &str| {
        let (out, p) = run(page, selector, &Take::default());
        let State::Done(file) = &p.state else {
            panic!("{:?}: {:?}", p.state, log_of(&p));
        };
        let left = std::fs::read_dir(out.path()).unwrap().count();
        assert_eq!(left, 1, "nothing left beside it: {:?}", log_of(&p));
        std::fs::read(file).unwrap()
    };
    const CHAPTER: &[u8] = b"[CHAPTER]\nTIMEBASE=1/1000\n";
    const COVER: &[u8] = b"\x89PNG\r\n\x1a\n";

    // Picture and sound: the chapters in with the joining, once; the page's picture isn't asked
    // for.
    let film = saved(&page(&format!("{video}, {sound}")), "bv*+ba/b");
    assert_eq!((count(&film, CHAPTER), count(&film, COVER)), (2, 0));
    assert_eq!(count(&film, b"title=Two\n"), 1);
    rt.block_on(lab.settled());
    assert!(lab.log().iter().all(|e| !e.path.contains("cover")));
    // One file: after it.
    let one = saved(&page(&video), "137");
    assert_eq!((count(&one, CHAPTER), count(&one, COVER)), (2, 0));
    // A song: its cover too.
    let song = saved(&page(&sound), "140");
    assert_eq!((count(&song, CHAPTER), count(&song, COVER)), (2, 1));
    // Unless songs get none.
    mdm_tools::video::covers(false);
    let bare = saved(&page(&sound), "140");
    assert_eq!((count(&bare, CHAPTER), count(&bare, COVER)), (2, 0));
    mdm_tools::video::covers(true);
    // A file for each chapter too, in a folder beside the whole one, and the log says where.
    let each = Take {
        per_chapter: true,
        ..Default::default()
    };
    for (formats, selector, ext) in [
        (format!("{video}, {sound}"), "bv*+ba/b", "mp4"),
        (sound.clone(), "140", "m4a"),
    ] {
        let (out, p) = run(&page(&formats), selector, &each);
        let whole = out.path().join(format!("Talk.{ext}"));
        assert!(
            matches!(&p.state, State::Done(f) if *f == whole),
            "{:?}",
            p.state
        );
        let mut names: Vec<String> = std::fs::read_dir(out.path().join("Talk"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [format!("01 - One.{ext}"), format!("02 - Two.{ext}")]
        );
        let log = log_of(&p);
        assert!(log.iter().any(|l| l.contains("2 files too")), "{log:?}");
    }
    println!("fake_ytdlp: chapters and covers ok");
}
