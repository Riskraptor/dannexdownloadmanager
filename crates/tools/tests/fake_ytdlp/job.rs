//! The job (#743, #79, #94, A2): begun before its place is known, never given up while yt-dlp works,
//! never left running, the browser menu's look-up taken for its own choice.

use super::*;

/// #743: a job begun with its place still to be looked for (`VideoJob::begin`): the look runs
/// on the job's own thread, its folder (not there yet) is made there, the video is saved under
/// the stem the look gave, and the job says where it went (`Progress::place`).
pub(super) fn begin_checks(me: &Path) {
    let tools = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let exe = fake_in(me, tools.path());
    let folder = out.path().join("Video");
    let place = folder.join("Talk (1).mp4");
    let at = place.clone();
    let job = VideoJob::begin(
        &exe,
        "https://video.example/talk",
        "b",
        move || at,
        None,
        None,
        None,
        &Default::default(),
        &Subs::default(),
        None,
        None,
    )
    .expect("begun");
    let end = Instant::now() + Duration::from_secs(120);
    let p = loop {
        let p = job.progress();
        if p.state != State::Running {
            break p;
        }
        assert!(Instant::now() < end, "still running: {p:?}");
        std::thread::sleep(Duration::from_millis(100));
    };
    match &p.state {
        State::Done(f) => assert_eq!(f.file_name().unwrap().to_string_lossy(), "Talk (1).mp4"),
        other => panic!("begun: {other:?}"),
    }
    assert_eq!(p.place.as_deref(), Some(place.as_path()));
    assert!(place.is_file(), "saved where the look said");
}

/// #79 and #94: the job never gives up while yt-dlp works, never leaves it running when it does
/// give up, and mends what a new look-up or a nearby quality can mend.
pub(super) fn job_checks(me: &Path) {
    let none = Subs::default();

    // Silent for 30 s (ffmpeg merging a long video): no timeout of DDM's own ends it.
    let (p, files, _o) = download_as(me, "quiet:30", &none, "b", "Talk");
    assert!(matches!(p.state, State::Done(_)), "quiet: {:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);

    // Lines that aren't UTF-8, the final path among them: read through, the file found by name.
    let (p, files, _o) = download_as(me, "odd-lines", &none, "b", "Şirin ğüş");
    match &p.state {
        State::Done(f) => assert_eq!(f.file_name().unwrap().to_string_lossy(), "Şirin ğüş.mp4"),
        other => panic!("odd lines: {other:?}"),
    }
    assert_eq!(files, ["Şirin ğüş.mp4"]);

    // #569: no ffmpeg (none given here), the sound alone: yt-dlp is asked for one that comes as
    // a file first (each in stereo first), and what it joined from HLS pieces is saved for what
    // it is, raw AAC.
    let (p, files, out) = download_as(me, "hls-audio", &none, "ba", "Talk");
    match &p.state {
        State::Done(f) => assert_eq!(f.file_name().unwrap().to_string_lossy(), "Talk.aac"),
        other => panic!("hls audio: {other:?}"),
    }
    assert_eq!(files, ["Talk.aac"]);
    assert_eq!(
        std::fs::read_to_string(out.path().join("format.txt")).unwrap(),
        "ba[protocol!*=m3u8][audio_channels<=?2]/ba[protocol!*=m3u8]/ba[audio_channels<=?2]/ba"
    );
    // A file that is what it's named: as it is.
    let (p, files, _o) = download_as(me, "", &none, "ba", "Talk");
    assert!(matches!(p.state, State::Done(_)), "plain: {:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);

    // It falls over mid-way: the failure is told, and what it left running is ended with it
    // (Windows: its job; elsewhere its process group).
    let (p, _files, out) = download_as(me, "crash", &none, "b", "Talk");
    match &p.state {
        State::Failed(e) => assert!(e.contains("HTTP Error 500"), "{e}"),
        other => panic!("crash: {other:?}"),
    }
    left_nothing_running(out.path());

    // It ends well while something it started keeps its output open (it did for as long as that
    // ran: the video saved, the download never over): done soon after, and that one ended.
    let begun = Instant::now();
    let (p, files, out) = download_as(me, "holds", &none, "b", "Talk");
    assert!(matches!(p.state, State::Done(_)), "holds: {:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);
    assert!(
        begun.elapsed() < Duration::from_secs(20),
        "waited for what it left: {:?}",
        begun.elapsed()
    );
    left_nothing_running(out.path());

    // The chosen height isn't offered (a reroute left it out): the nearest below, said so.
    let (p, files, _o) = download_as(
        me,
        "unavailable",
        &none,
        "bv*[height=1080]+ba/b[height=1080]",
        "Talk",
    );
    assert!(
        matches!(p.state, State::Done(_)),
        "unavailable: {:?}",
        p.state
    );
    assert_eq!(files, ["Talk.mp4"]);
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|t| t.starts_with("The chosen quality isn't offered")),
        "{log:?}"
    );
    assert!(
        log.iter().any(|t| t == "Downloaded 18 640x360 instead"),
        "{log:?}"
    );

    // A media server that stopped resolving: looked up again without it, then saved.
    let (p, files, _o) = download_as(me, "dns-once", &none, "b", "Talk");
    assert!(matches!(p.state, State::Done(_)), "dns: {:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);
    let log = log_of(&p);
    assert!(
        log.iter().any(|t| t
            == "The server rr1---sn-dead.googlevideo.com couldn't be reached; looking the page up again without it"),
        "{log:?}"
    );

    // Cut off in the middle: gone on with by itself; a server that always does so is a network
    // failure, said after two more tries.
    let (p, files, _o) = download_as(me, "cut-once", &none, "b", "Talk");
    assert!(matches!(p.state, State::Done(_)), "cut: {:?}", p.state);
    assert_eq!(files, ["Talk.mp4"]);
    let (p, _, out) = download_as(me, "cut-always", &none, "b", "Talk");
    assert!(matches!(p.state, State::Failed(_)), "cut: {:?}", p.state);
    assert_eq!(p.failure, Some(mdm_tools::video::Failure::Network));
    let tries = std::fs::read_to_string(out.path().join("tries.txt")).unwrap();
    assert_eq!(tries, "3");
}

/// A2: the download chosen in the browser's quality menu takes the menu's look-up (the page yt-dlp
/// read for it) in its first run, without asking yt-dlp to read the page again; with the note
/// when that look-up had to leave the cookies out. A look-up that doesn't offer the choice made,
/// a failed one, and every run after the first read the page afresh.
pub(super) fn preloaded_checks(me: &Path) {
    use mdm_tools::video::{InfoSlot, Preloaded};
    let run = |mode: &str, preloaded: Option<Preloaded>| {
        let tools = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join("mode.txt"), mode).unwrap();
        let exe = fake_in(me, tools.path());
        let job = VideoJob::start_with(
            &exe,
            "https://video.example/talk",
            "b[height=360]",
            out.path(),
            "Talk",
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            preloaded,
            None,
            &Default::default(),
        )
        .expect("started");
        let end = Instant::now() + Duration::from_secs(120);
        let p = loop {
            let p = job.progress();
            if p.state != State::Running {
                break p;
            }
            assert!(Instant::now() < end, "still running: {p:?}");
            std::thread::sleep(Duration::from_millis(100));
        };
        let looked = std::fs::read_to_string(tools.path().join("looked.txt"))
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let loaded = std::fs::read_to_string(out.path().join("loaded.txt")).unwrap_or_default();
        (p, looked, loaded)
    };
    let menu_of = |page: &str, label: &str, without_cookies: Option<bool>| {
        let slot = InfoSlot::new(Instant::now());
        match without_cookies {
            Some(w) => slot.fill(
                page.as_bytes().to_vec(),
                w.then_some(mdm_tools::proc::Cookieless::NoFormat),
            ),
            None => slot.fail(),
        }
        Some(Preloaded {
            slot,
            selector: "b[height=360]".into(),
            label: label.into(),
            merge: false,
        })
    };
    let menu = |label: &str, without_cookies: Option<bool>| menu_of(PAGE, label, without_cookies);
    let note =
        "The site offered no format with the browser's cookies; looked the page up without them";

    let (p, looked, _) = run("", menu("360p MP4", Some(true)));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(looked, 0, "the menu's look-up, not another");
    assert!(log_of(&p).iter().any(|t| t == note), "{:?}", log_of(&p));

    // Its own look-up when there's none, as before.
    let (p, looked, _) = run("", None);
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(looked, 1);

    // The menu's look-up doesn't offer that choice under that label, or failed: afresh.
    for menu in [menu("720p MP4", Some(false)), menu("360p MP4", None)] {
        let (p, looked, _) = run("", menu);
        assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
        assert_eq!(looked, 1);
    }

    // The first run fails (a server stopped resolving): the second reads the page afresh.
    let (p, looked, _) = run("dns-once", menu("360p MP4", Some(false)));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(looked, 1, "the retry's");

    // The menu's look-up names a media server this computer can't reach (#94): its links are
    // moved to the alternative the site lists, as a fresh look-up's would be, and yt-dlp
    // downloads from that list without reading the page again. The servers are the test's
    // (`check_servers_with`): none is ever asked.
    mdm_tools::video::check_servers_with(
        |host| host.contains("sn-alive"),
        |link| link.contains("sn-alive"),
    );
    let dead = "https://rr1---sn-dead.googlevideo.com/videoplayback?id=1&mn=sn-dead%2Csn-alive";
    let page = PAGE.replace(
        r#""acodec": "mp4a"}"#,
        &format!(r#""acodec": "mp4a", "protocol": "https", "url": "{dead}"}}"#),
    );
    assert!(page.contains(dead));
    let (p, looked, loaded) = run("", menu_of(&page, "360p MP4", Some(false)));
    assert!(matches!(p.state, State::Done(_)), "{:?}", p.state);
    assert_eq!(looked, 0, "the menu's look-up, moved");
    assert!(
        loaded.contains("rr1---sn-alive.googlevideo.com") && !loaded.contains("rr1---sn-dead."),
        "{loaded}"
    );
    assert!(
        log_of(&p).iter().any(|t| t
            == "The server rr1---sn-dead.googlevideo.com can't be reached; downloading from rr1---sn-alive.googlevideo.com"),
        "{:?}",
        log_of(&p)
    );
}

/// What the fake left running (`--linger`, writing into `out`) has ended with the download.
fn left_nothing_running(out: &Path) {
    let size = || std::fs::metadata(out.join("linger.log")).map_or(0, |m| m.len());
    std::thread::sleep(Duration::from_millis(800));
    let after = size();
    assert!(after > 0, "it never ran");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        size(),
        after,
        "the helper it left was ended with the download"
    );
}
