//! DDM's engine downloading what yt-dlp chose (#769), from a lab server.

use super::*;

/// #769: DDM's engine downloads what yt-dlp chose, from a lab server: each stream over several
/// connections, within yt-dlp's `http_chunk_size`, into the files yt-dlp then merges; a stopped
/// one goes on from where it stopped; an address that expires is asked of yt-dlp again; a new
/// speed limit applies at once; and a stream in pieces stays yt-dlp's to download, said so.
pub(super) fn engine_checks(me: &Path) {
    use mdm_labserver::{Config, LabServer, content};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let engine = |connections: u32| mdm_tools::streams::Engine {
        handle: rt.handle().clone(),
        opts: mdm_engine::Options {
            max_connections: connections,
            retry_delay: Duration::from_millis(50),
            ..Default::default()
        },
    };
    const V: u64 = 3 << 20;
    const A: u64 = 1 << 20;
    let page = |video: &str, audio: &str, protocol: &str| {
        format!(
            r#"{{"id": "talk", "title": "Talk", "ext": "mp4", "formats": [
            {{"format_id": "137", "ext": "mp4", "protocol": "{protocol}", "filesize": {V},
              "vcodec": "avc1", "acodec": "none", "url": "{}",
              "http_headers": {{"User-Agent": "FakeTube/1"}},
              "downloader_options": {{"http_chunk_size": 524288}}}},
            {{"format_id": "140", "ext": "m4a", "protocol": "https", "filesize": {A},
              "vcodec": "none", "acodec": "mp4a", "url": "{}"}}]}}"#,
            lab.url(video),
            lab.url(audio)
        )
    };
    let expected = || {
        let mut v = vec![0; V as usize];
        content::fill(1, 0, &mut v);
        let mut a = vec![0; A as usize];
        content::fill(2, 0, &mut a);
        v.extend(a);
        v
    };
    let start_as = |tools: &Path, out: &Path, selector: &str, connections: u32| {
        let exe = fake_in(me, tools);
        VideoJob::start(
            &exe,
            "https://video.example/talk",
            selector,
            out,
            "Talk",
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            Some(engine(connections)),
        )
        .expect("started")
    };
    let start =
        |tools: &Path, out: &Path, connections: u32| start_as(tools, out, "bv*+ba/b", connections);
    let start_with = |tools: &Path, out: &Path, selector: &str| start_as(tools, out, selector, 2);
    let wait = |job: &VideoJob| {
        let end = Instant::now() + Duration::from_secs(120);
        let mut most_connections = 0;
        loop {
            let p = job.progress();
            if let Some(e) = &p.engine {
                most_connections = most_connections.max(e.connections.len());
            }
            if p.state != State::Running {
                return (p, most_connections);
            }
            assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
            std::thread::sleep(Duration::from_millis(50));
        }
    };

    // Merged: two streams, each over several connections, in requests of 512 KB at most. At
    // 1 MB/s a connection, the video takes long enough for the engine to open its others (a
    // small stream that comes at once stays on one connection: the engine's ramp); at 2 MB/s it
    // once ended on one while other builds held the machine.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        page(
            "/gen/3M/v.mp4?seed=1&rate=1M",
            "/gen/1M/a.m4a?seed=2",
            "https",
        ),
    )
    .unwrap();
    let job = start(tools.path(), out.path(), 4);
    let (p, most) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(p.helper.is_none());
    let saved = out.path().join("Talk.mp4");
    assert!(
        std::fs::read(&saved).unwrap() == expected(),
        "the streams merged"
    );
    assert!(most >= 2, "several connections: {most}: {log:?}");
    assert!(
        log.iter()
            .any(|t| t == "New address for format 137: from 127.0.0.1"),
        "{log:?}"
    );
    rt.block_on(lab.settled());
    let video: Vec<_> = lab
        .log()
        .into_iter()
        .filter(|e| e.path.starts_with("/gen/3M/v.mp4"))
        .collect();
    assert!(video.iter().all(|e| {
        e.user_agent.as_deref() == Some("FakeTube/1")
            && e.range.as_deref().is_some_and(|r| {
                let (a, b) = r.trim_start_matches("bytes=").split_once('-').unwrap();
                b.parse::<u64>().unwrap() - a.parse::<u64>().unwrap() < 524288
            })
    }));
    assert!(
        std::fs::read_dir(out.path())
            .unwrap()
            .filter_map(Result::ok)
            .all(|e| !e.file_name().to_string_lossy().contains(".ddm.")),
        "no part file or state left"
    );

    // Stopped half-way, then started again: it goes on from the bytes already there.
    lab.clear_log();
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        page(
            "/gen/3M/v.mp4?seed=1&rate=1M",
            "/gen/1M/a.m4a?seed=2",
            "https",
        ),
    )
    .unwrap();
    let job = start(tools.path(), out.path(), 2);
    while job.progress().downloaded < 1 << 20 {
        assert!(job.progress().state == State::Running);
        std::thread::sleep(Duration::from_millis(20));
    }
    // A new limit applies at once: 256 KB/s, where the server gives 2 MB/s over two.
    job.set_speed_limit(Some(256 * 1024));
    std::thread::sleep(Duration::from_millis(500));
    let (a, t) = (job.progress().downloaded, Instant::now());
    std::thread::sleep(Duration::from_secs(2));
    let rate = (job.progress().downloaded - a) as f64 / t.elapsed().as_secs_f64();
    assert!(rate < 512.0 * 1024.0, "the limit holds: {rate:.0} B/s");
    job.stop();
    let (p, _) = wait(&job);
    assert_eq!(p.state, State::Stopped);
    let state = mdm_engine::state::state_path(&out.path().join("Talk.f137.mp4"));
    assert!(state.exists(), "the resume state is kept");
    let job = start(tools.path(), out.path(), 2);
    job.set_speed_limit(None);
    let (p, _) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == expected(),
        "resumed whole"
    );
    assert!(log.iter().any(|t| t.starts_with("Resuming: ")), "{log:?}");

    // Addresses that expire after 2.5 s, on connections dropped every 512 KB at 512 KB/s:
    // yt-dlp is asked for today's, and the stream goes on.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        page(
            "/gen/3M/v.mp4?seed=1&rate=512K&drop_after=512K&expires={EXPIRES}",
            "/gen/1M/a.m4a?seed=2",
            "https",
        ),
    )
    .unwrap();
    let job = start(tools.path(), out.path(), 2);
    let (p, _) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == expected(),
        "whole across new addresses"
    );
    assert!(
        log.iter()
            .any(|t| t == "Looking the page up again for format 137"),
        "{log:?}"
    );

    // Addresses the site refuses to the browser's session (YouTube's, at times), while the same
    // page without its cookies has good ones: once more without them, and said.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let good = page("/gen/3M/v.mp4?seed=1", "/gen/1M/a.m4a?seed=2", "https");
    let refused = page(
        "/gen/3M/v.mp4?seed=1&expires=1",
        "/gen/1M/a.m4a?seed=2&expires=1",
        "https",
    );
    std::fs::write(tools.path().join("page.json"), good).unwrap();
    std::fs::write(tools.path().join("page-cookies.json"), refused).unwrap();
    let signed_in = mdm_tools::proc::FromBrowser {
        cookies: Some("session=1".into()),
        ..Default::default()
    };
    let job = VideoJob::start(
        &fake_in(me, tools.path()),
        "https://video.example/talk",
        "bv*+ba/b",
        out.path(),
        "Talk",
        None,
        None,
        None,
        &signed_in,
        &Subs::default(),
        Some(engine(2)),
    )
    .expect("started");
    let (p, _) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == expected(),
        "the page's without cookies"
    );
    assert_eq!(
        log.iter()
            .filter(|t| t.ends_with("looking the page up again without your sign-in"))
            .count(),
        1,
        "{log:?}"
    );

    // Addresses good only in three seconds, as the page says (`available_at`): waited for, the
    // seconds left said meanwhile, and not one request refused.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let opens = 3 + std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let soon = page(
        &format!("/gen/3M/v.mp4?seed=1&opens={opens}000"),
        &format!("/gen/1M/a.m4a?seed=2&opens={opens}000"),
        "https",
    )
    .replace(
        r#""protocol":"#,
        &format!(r#""available_at": {opens}, "protocol":"#),
    );
    std::fs::write(tools.path().join("page.json"), soon).unwrap();
    lab.clear_log();
    let job = start(tools.path(), out.path(), 2);
    let mut waited = Duration::ZERO;
    while job.progress().state == State::Running && job.progress().downloaded == 0 {
        waited = waited.max(job.waits_for().unwrap_or_default());
        std::thread::sleep(Duration::from_millis(20));
    }
    let (p, _) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(waited > Duration::ZERO && job.waits_for().is_none());
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == expected(),
        "whole once the site gives it out"
    );
    rt.block_on(lab.settled());
    assert!(
        lab.log().iter().all(|e| e.status < 400),
        "asked too early: {log:?}"
    );

    // A file whose address is a program on the server: saved as the video it is, not as "php".
    for (ext, formats) in [("unknown_video", "[]"), ("php", "null")] {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = format!(
            r#"{{"id": "talk", "title": "Talk", "ext": "{ext}", "format_id": "0", "direct": true,
                "protocol": "http", "url": "{}", "formats": {formats}}}"#,
            lab.url("/gen/1M/play.php?seed=2")
        );
        std::fs::write(tools.path().join("page.json"), file).unwrap();
        let job = start_with(tools.path(), out.path(), "0");
        let (p, _) = wait(&job);
        assert_eq!(
            p.state,
            State::Done(out.path().join("Talk.mp4")),
            "{ext}: {:?}",
            log_of(&p)
        );
        assert_eq!(
            std::fs::metadata(out.path().join("Talk.mp4"))
                .unwrap()
                .len(),
            A
        );
    }

    // Servers that refuse a whole file and give it out in small pieces only: found so, said once,
    // and asked so from the start the next time.
    let small = page(
        "/gen/3M/v.mp4?seed=1&most=1M",
        "/gen/1M/a.m4a?seed=2&most=1M",
        "https",
    )
    .replace(r#"{"http_chunk_size": 524288}"#, "{}");
    for first in [true, false] {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(tools.path().join("page.json"), &small).unwrap();
        lab.clear_log();
        let job = start(tools.path(), out.path(), 2);
        let (p, _) = wait(&job);
        let log = log_of(&p);
        assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
        assert!(std::fs::read(out.path().join("Talk.mp4")).unwrap() == expected());
        let said = log.iter().filter(|t| t.contains("small pieces only"));
        assert_eq!(said.count(), usize::from(first), "{log:?}");
        rt.block_on(lab.settled());
        let refused = lab.log().iter().any(|e| e.status == 403);
        assert_eq!(refused, first, "{log:?}");
    }

    // A protocol the engine doesn't speak: yt-dlp downloads the choice itself, and says why.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        page("/gen/3M/v.mp4?seed=1", "/gen/1M/a.m4a?seed=2", "rtmp"),
    )
    .unwrap();
    let job = start(tools.path(), out.path(), 2);
    let (p, _) = wait(&job);
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert_eq!(
        p.helper,
        Some(mdm_tools::streams::Helper::Protocol("rtmp".into()))
    );
    assert!(
        log.iter()
            .any(|t| t
                == "This video is downloaded without DDM's own downloader: its protocol (rtmp)"),
        "{log:?}"
    );
    pieces_checks(me, &rt, &lab, &engine, &expected_audio());
    println!("fake_ytdlp: the engine's checks ok");
}

/// The sound every page of the engine's checks has (format 140, the lab's `/gen/1M/a.m4a`).
fn expected_audio() -> Vec<u8> {
    let mut a = vec![0; 1 << 20];
    mdm_labserver::content::fill(2, 0, &mut a);
    a
}
