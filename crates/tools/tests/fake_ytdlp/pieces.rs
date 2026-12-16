//! Streams in pieces through the engine (#769): HLS (plain and AES-128), DASH, addresses that
//! expire.

use super::*;

/// #769: streams in pieces through the engine: an HLS playlist (plain, and AES-128 with the
/// playlist's key), DASH's pieces as yt-dlp lists them, and pieces whose addresses expire,
/// asked of yt-dlp again. Each comes whole, in order, joined as yt-dlp's own downloaders join
/// them, then merged with the sound.
pub(super) fn pieces_checks(
    me: &Path,
    rt: &tokio::runtime::Runtime,
    lab: &mdm_labserver::LabServer,
    engine: &dyn Fn(u32) -> mdm_tools::streams::Engine,
    audio: &[u8],
) {
    let get = |path: &str| -> Vec<u8> {
        let url = lab.url(path);
        rt.block_on(async {
            reqwest::get(url)
                .await
                .unwrap()
                .bytes()
                .await
                .unwrap()
                .to_vec()
        })
    };
    // At 1 MB/s a connection the audio takes long enough for the engine to open a second
    // connection (one that comes at once stays on one: the engine's ramp), so a run shows
    // several connections at once even when its pieces end between two looks, on a busy
    // machine too (at 2 MB/s it once didn't).
    let audio_format = format!(
        r#"{{"format_id": "140", "ext": "m4a", "protocol": "https", "filesize": {},
          "vcodec": "none", "acodec": "mp4a", "url": "{}"}}"#,
        1 << 20,
        lab.url("/gen/1M/a.m4a?seed=2&rate=1M")
    );
    let run = |video: String, engine: mdm_tools::streams::Engine| {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(
            tools.path().join("page.json"),
            format!(
                r#"{{"id": "talk", "title": "Talk", "ext": "mp4", "formats": [{video}, {audio_format}]}}"#
            ),
        )
        .unwrap();
        let exe = fake_in(me, tools.path());
        let job = VideoJob::start(
            &exe,
            "https://video.example/talk",
            "bv*+ba/b",
            out.path(),
            "Talk",
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            Some(engine),
        )
        .expect("started");
        let end = Instant::now() + Duration::from_secs(120);
        let mut most = 0;
        let p = loop {
            let p = job.progress();
            if let Some(e) = &p.engine {
                most = most.max(e.connections.len());
            }
            if p.state != State::Running {
                break p;
            }
            assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
            std::thread::sleep(Duration::from_millis(50));
        };
        let log = log_of(&p);
        assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
        assert!(p.helper.is_none(), "{:?}", p.helper);
        // Named for what it holds (#569): TS pieces joined without ffmpeg are a `.ts`.
        let State::Done(file) = &p.state else {
            unreachable!()
        };
        let saved = std::fs::read(file).unwrap();
        let left: Vec<String> = std::fs::read_dir(out.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".ddm"))
            .collect();
        assert!(left.is_empty(), "left behind: {left:?}");
        (saved, log, most)
    };
    let hls = |playlist: &str, extra: &str| {
        format!(
            r#"{{"format_id": "hls-720p", "ext": "mp4", "protocol": "m3u8_native",
              "vcodec": "avc1", "acodec": "none", "url": "{}"{extra}}}"#,
            lab.url(playlist)
        )
    };
    let plain: Vec<u8> = (0..3)
        .flat_map(|i| get(&format!("/hls/720p/seg{i}.ts")))
        .chain(audio.iter().copied())
        .collect();

    // HLS: three pieces, two at once, joined in order.
    let (saved, log, most) = run(hls("/hls/720p/index.m3u8", ""), engine(2));
    assert!(saved == plain, "HLS pieces joined in order");
    assert!(most >= 2, "pieces at once: {most}");
    assert!(
        log.iter()
            .any(|t| t.starts_with("Stream 1 of 2: 3 pieces, 2 at once")),
        "{log:?}"
    );

    // AES-128: the playlist's key, the first piece's own IV and the others' sequence numbers.
    let (saved, log, _) = run(hls("/hls/720p/enc.m3u8", ""), engine(3));
    assert!(saved == plain, "decrypted as the plain pieces: {log:?}");

    // The person's own cookies for the lab's address (Options → Sites Logins): the playlist, each
    // piece and the sound's file (the engine's) carry them.
    let at = lab.log().len();
    let mut own = engine(2);
    own.opts.cookies = Some(std::sync::Arc::new(mdm_engine::cookies::Jar::new(vec![
        mdm_engine::cookies::Cookie {
            domain: "127.0.0.1".into(),
            subdomains: false,
            path: "/".into(),
            secure: false,
            expires: None,
            name: "own".into(),
            value: "signed-in".into(),
        },
    ])));
    let (saved, log, _) = run(hls("/hls/720p/index.m3u8", ""), own);
    assert!(saved == plain, "{log:?}");
    let asked: Vec<(String, String)> = lab
        .log()
        .into_iter()
        .skip(at)
        .filter(|e| e.path.starts_with("/hls/720p/") || e.path == "/gen/1M/a.m4a")
        .map(|e| (e.path, e.cookie.unwrap_or_default()))
        .collect();
    for end in [".m3u8", ".ts", ".m4a"] {
        assert!(
            asked.iter().any(|(p, _)| p.ends_with(end)),
            "{end}: {asked:?}"
        );
    }
    assert!(
        asked.iter().all(|(_, c)| c.contains("own=signed-in")),
        "{asked:?}"
    );

    // A key its server refuses (403): asked once for all the pieces, then again after the playlist
    // was read again and after the list was asked for again, then yt-dlp downloads the stream
    // itself (it asks a key's server with that server's cookies). One line for the refusal, never
    // one a piece.
    {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(
            tools.path().join("page.json"),
            format!(
                r#"{{"id": "talk", "title": "Talk", "ext": "mp4", "formats": [{}, {audio_format}]}}"#,
                hls("/hls/720p/nokey.m3u8", "")
            ),
        )
        .unwrap();
        let exe = fake_in(me, tools.path());
        let job = VideoJob::start(
            &exe,
            "https://video.example/talk",
            "bv*+ba/b",
            out.path(),
            "Talk",
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            Some(engine(3)),
        )
        .expect("started");
        let end = Instant::now() + Duration::from_secs(120);
        let p = loop {
            let p = job.progress();
            if p.state != State::Running {
                break p;
            }
            assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
            std::thread::sleep(Duration::from_millis(50));
        };
        let log = log_of(&p);
        assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
        assert_eq!(
            p.helper,
            Some(mdm_tools::streams::Helper::KeyRefused),
            "{log:?}"
        );
        let refused = log
            .iter()
            .filter(|t| t.contains("the key: the server answered 403"))
            .count();
        assert_eq!(refused, 1, "{log:?}");
        assert_eq!(
            log.iter()
                .filter(|t| t.ends_with("Asking for the pieces' new addresses"))
                .count(),
            1,
            "{log:?}"
        );
        assert!(
            log.iter()
                .any(|t| t
                    == "This video is downloaded without DDM's own downloader: the stream's key was refused to DDM"),
            "{log:?}"
        );
        let left: Vec<String> = std::fs::read_dir(out.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".ddm"))
            .collect();
        assert!(left.is_empty(), "left behind: {left:?}");
    }

    // DASH: yt-dlp's list (an init section and three pieces, from its base address).
    let dash = format!(
        r#"{{"format_id": "dash-720p", "ext": "mp4", "protocol": "http_dash_segments",
          "vcodec": "avc1", "acodec": "none", "url": "{}",
          "fragment_base_url": "{}",
          "fragments": [{{"path": "init.mp4"}}, {{"path": "seg1.m4s"}}, {{"path": "seg2.m4s"}},
                        {{"url": "{}"}}]}}"#,
        lab.url("/dash/manifest.mpd"),
        lab.url("/dash/720p/"),
        lab.url("/dash/720p/seg3.m4s")
    );
    let want: Vec<u8> = ["init.mp4", "seg1.m4s", "seg2.m4s", "seg3.m4s"]
        .iter()
        .flat_map(|f| get(&format!("/dash/720p/{f}")))
        .chain(audio.iter().copied())
        .collect();
    let (saved, _, _) = run(dash, engine(4));
    assert!(saved == want, "DASH pieces joined in order");

    // Pieces whose addresses expire 2.5 s after each look-up, one at a time at 256 KB/s: yt-dlp
    // is asked for the list again, and the pieces go on from the new one.
    let pieces: Vec<String> = (1..=4)
        .map(|i| {
            format!(
                r#"{{"url": "{}"}}"#,
                lab.url(&format!(
                    "/gen/256K/p{i}?seed={}&rate=256K&expires={{EXPIRES}}",
                    20 + i
                ))
            )
        })
        .collect();
    let expiring = format!(
        r#"{{"format_id": "dash-exp", "ext": "mp4", "protocol": "http_dash_segments",
          "vcodec": "avc1", "acodec": "none", "url": "{}", "fragments": [{}]}}"#,
        lab.url("/dash/manifest.mpd"),
        pieces.join(", ")
    );
    let want: Vec<u8> = (1..=4u64)
        .flat_map(|i| {
            let mut b = vec![0; 256 * 1024];
            mdm_labserver::content::fill(20 + i, 0, &mut b);
            b
        })
        .chain(audio.iter().copied())
        .collect();
    let (saved, log, _) = run(expiring, engine(1));
    let first = saved.iter().zip(&want).position(|(a, b)| a != b);
    assert!(
        saved == want,
        "whole across new lists: {} vs {} bytes, first difference at {first:?}: {log:?}",
        saved.len(),
        want.len()
    );
    assert!(
        log.iter()
            .any(|t| t == "Stream 1 of 2: Asking for the pieces' new addresses"),
        "{log:?}"
    );

    kept_streams_go_on(me, rt, lab, engine);
}

/// #owner: a stream yt-dlp found on a page that works once, stopped mid-way: the next run goes
/// on with the streams the first one kept (`Progress::saved`, which the app keeps with the
/// download), from the pieces on disk, with no look-up of the page (the fake counts them), and
/// makes the file itself (one stream: named for what it holds).
fn kept_streams_go_on(
    me: &Path,
    rt: &tokio::runtime::Runtime,
    lab: &mdm_labserver::LabServer,
    engine: &dyn Fn(u32) -> mdm_tools::streams::Engine,
) {
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let q = "pieces=40&slow_ms=60&ext=jpg";
    let playlist = lab.url(&format!("/tube/kept/video.m3u8?{q}"));
    std::fs::write(
        tools.path().join("page.json"),
        format!(
            r#"{{"id": "kept", "title": "Kept", "ext": "mp4", "formats": [
            {{"format_id": "hls-720p", "ext": "mp4", "protocol": "m3u8_native", "height": 720,
              "vcodec": "avc1", "acodec": "mp4a", "url": "{playlist}"}}]}}"#
        ),
    )
    .unwrap();
    let exe = fake_in(me, tools.path());
    let looked = || {
        std::fs::read_to_string(tools.path().join("looked.txt"))
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(0)
    };
    let dest = out.path().join("Kept.mp4");
    let start = |saved: Option<mdm_tools::direct::Saved>| {
        let dest = dest.clone();
        VideoJob::begin_saved(
            &exe,
            "https://video.example/once",
            "b",
            move || dest,
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            None,
            Some(engine(2)),
            saved,
            &Default::default(),
        )
        .expect("started")
    };
    let job = start(None);
    let end = Instant::now() + Duration::from_secs(60);
    while job.progress().downloaded < 8 * 188 * 32 {
        assert!(
            Instant::now() < end,
            "no pieces: {:?}",
            log_of(&job.progress())
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    job.stop();
    let p = loop {
        let p = job.progress();
        if p.state != State::Running {
            break p;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(p.state, State::Stopped);
    let saved = p.saved.clone().expect("its streams kept");
    let before = looked();
    let job = start(Some(saved));
    let end = Instant::now() + Duration::from_secs(120);
    let p = loop {
        let p = job.progress();
        if p.state != State::Running {
            break p;
        }
        assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
        std::thread::sleep(Duration::from_millis(50));
    };
    let log = log_of(&p);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {log:?}", p.state);
    };
    assert_eq!(looked(), before, "the page wasn't looked up again: {log:?}");
    let want: Vec<u8> = rt.block_on(async {
        let mut all = Vec::new();
        for i in 0..40 {
            let b = reqwest::get(lab.url(&format!("/tube/kept/s_{i}.ts?pieces=40&ext=ts")))
                .await
                .unwrap()
                .bytes()
                .await
                .unwrap();
            all.extend_from_slice(&b);
        }
        all
    });
    assert!(
        std::fs::read(file).unwrap() == want,
        "the stream's bytes: {log:?}"
    );
    assert_eq!(file.extension().unwrap(), "ts", "named for what it holds");
    assert!(
        log.iter()
            .any(|l| l.contains("Going on with the streams it had")),
        "{log:?}"
    );
}
