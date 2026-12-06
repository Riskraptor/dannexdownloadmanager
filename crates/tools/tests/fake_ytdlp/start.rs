//! A video's start, from the pick to its first bytes: DDM chooses the formats on the page at hand
//! (no helper process between them), its media servers checked beside the download rather than
//! before it, a server that sends nothing left for another, every connection open at once.

use super::*;

/// The fake's runs, one line each (`runs.txt` beside it).
fn runs(tools: &Path) -> Vec<String> {
    std::fs::read_to_string(tools.join("runs.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// A page of one file that carries its sound (format 18, 360p), at `url`.
fn one_file(url: &str, size: u64) -> String {
    format!(
        r#"{{"id": "talk", "title": "Talk", "formats": [
        {{"format_id": "18", "ext": "mp4", "protocol": "https", "filesize": {size},
          "height": 360, "width": 640, "vcodec": "avc1", "acodec": "mp4a", "url": "{url}",
          "http_headers": {{"User-Agent": "FakeTube/1"}}}}]}}"#
    )
}

/// The lab's bytes of `/gen/<size>/…?seed=<seed>`.
fn lab_bytes(seed: u64, size: u64) -> Vec<u8> {
    let mut v = vec![0; size as usize];
    mdm_labserver::content::fill(seed, 0, &mut v);
    v
}

/// Bytes a test's media server sent.
type Sent = std::sync::Arc<std::sync::atomic::AtomicU64>;

/// A media server of the test's on 127.0.0.1 (a free port): `body` for any address, its ranges
/// answered (the lab's own server refuses a query it doesn't know, YouTube's `mn`). Its port and
/// the bytes it sent.
fn media_server(body: Vec<u8>) -> (u16, Sent) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let sent = Sent::default();
    serve(listener, body, usize::MAX, sent.clone());
    (port, sent)
}

/// [`media_server`]'s serving on `listener`, sending no byte of `body` from `upto` on: the
/// connection is held instead, open and silent (a server that stops sending midway).
fn serve(listener: std::net::TcpListener, body: Vec<u8>, upto: usize, sent: Sent) {
    use std::io::{BufRead, BufReader, Write};
    let body = std::sync::Arc::new(body);
    std::thread::spawn(move || {
        for c in listener.incoming().flatten() {
            let (body, sent) = (body.clone(), sent.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(c.try_clone().unwrap());
                let mut c = c;
                loop {
                    let mut range = None;
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    loop {
                        let mut h = String::new();
                        if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                            break;
                        }
                        let lower = h.to_ascii_lowercase();
                        if let Some(r) = lower.strip_prefix("range: bytes=") {
                            let (a, b) = r.trim().split_once('-').unwrap_or(("0", ""));
                            let a: usize = a.parse().unwrap_or(0);
                            let b: usize = b.parse().unwrap_or(body.len() - 1).min(body.len() - 1);
                            range = Some((a, b));
                        }
                    }
                    let head = match range {
                        Some((a, b)) => format!(
                            "HTTP/1.1 206 Partial Content
Content-Length: {}
Content-Range: bytes {a}-{b}/{}
Accept-Ranges: bytes
Content-Type: video/mp4

",
                            b + 1 - a,
                            body.len()
                        ),
                        None => format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Accept-Ranges: bytes
Content-Type: video/mp4

",
                            body.len()
                        ),
                    };
                    let (a, b) = range.unwrap_or((0, body.len() - 1));
                    let end = (b + 1).min(upto.max(a));
                    if c.write_all(head.as_bytes()).is_err() || c.write_all(&body[a..end]).is_err()
                    {
                        return;
                    }
                    let _ = c.flush();
                    sent.fetch_add((end - a) as u64, std::sync::atomic::Ordering::Relaxed);
                    if end <= b {
                        // Silent from here on, the connection kept open.
                        std::thread::sleep(Duration::from_secs(600));
                        return;
                    }
                }
            });
        }
    });
}

pub(super) fn start_checks(me: &Path) {
    use mdm_labserver::{Config, LabServer};
    use mdm_tools::video::{InfoSlot, Preloaded};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let (port, alive_sent) = media_server(lab_bytes(3, 2 << 20));
    let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
    // Fake media servers: sn-alive is the test's own, sn-dead refuses, sn-hang takes the
    // connection and never answers (a listener of the test's on the same port), sn-stop sends
    // the stream's first half and then nothing.
    let hosts = vec![
        (
            "rr1---sn-stop.googlevideo.com".to_owned(),
            vec![ip("127.0.0.4")],
        ),
        (
            "rr1---sn-alive.googlevideo.com".to_owned(),
            vec![ip("127.0.0.1")],
        ),
        (
            "rr1---sn-dead.googlevideo.com".to_owned(),
            vec![ip("127.0.0.3")],
        ),
        (
            "rr1---sn-hang.googlevideo.com".to_owned(),
            vec![ip("127.0.0.2")],
        ),
    ];
    let engine = |connections: u32, retry: Duration| mdm_tools::streams::Engine {
        handle: rt.handle().clone(),
        opts: mdm_engine::Options {
            max_connections: connections,
            retry_delay: retry,
            hosts: hosts.clone(),
            ..Default::default()
        },
    };
    let start = |tools: &Path,
                 out: &Path,
                 selector: &str,
                 preloaded: Option<Preloaded>,
                 engine: mdm_tools::streams::Engine| {
        VideoJob::start_with(
            &fake_in(me, tools),
            "https://video.example/talk",
            selector,
            out,
            "Talk",
            None,
            None,
            None,
            &Default::default(),
            &Subs::default(),
            preloaded,
            Some(engine),
            &Default::default(),
        )
        .expect("started")
    };
    // Until the end; with the time to the first byte and the most connections seen at once.
    let wait = |job: &VideoJob, asked: Instant| {
        let end = Instant::now() + Duration::from_secs(120);
        let (mut first, mut most) = (None, 0);
        loop {
            let p = job.progress();
            if p.downloaded > 0 && first.is_none() {
                first = Some(asked.elapsed());
            }
            if let Some(e) = &p.engine {
                most = most.max(e.connections.len());
            }
            if p.state != State::Running {
                return (p, first, most);
            }
            assert!(Instant::now() < end, "still running: {:?}", log_of(&p));
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let fast = Duration::from_millis(50);
    const SIZE: u64 = 2 << 20;

    // The quality menu's look-up at hand: no helper process at all, from the pick to the file.
    let page = one_file(&lab.url("/gen/2M/v.mp4?seed=3"), SIZE);
    let video = mdm_tools::resolve::parse(page.as_bytes()).unwrap();
    let label = mdm_tools::resolve::choices(&video, false)
        .into_iter()
        .find(|c| c.selector == "b[height=360]")
        .expect("offered")
        .label;
    let mut times = Vec::new();
    for _ in 0..5 {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(tools.path().join("page.json"), &page).unwrap();
        let slot = InfoSlot::new(Instant::now());
        slot.fill(page.as_bytes().to_vec(), false);
        let menu = Preloaded {
            slot,
            selector: "b[height=360]".into(),
            label: label.clone(),
            merge: false,
        };
        let asked = Instant::now();
        let job = start(
            tools.path(),
            out.path(),
            "b[height=360]",
            Some(menu),
            engine(4, fast),
        );
        let (p, first, _) = wait(&job, asked);
        assert!(
            matches!(p.state, State::Done(_)),
            "{:?}: {:?}",
            p.state,
            log_of(&p)
        );
        assert!(
            std::fs::read(out.path().join("Talk.mp4")).unwrap() == lab_bytes(3, SIZE),
            "the stream whole: {:?}",
            log_of(&p)
        );
        assert_eq!(runs(tools.path()), Vec::<String>::new(), "no helper run");
        times.push(first.expect("bytes came").as_millis());
    }
    times.sort();
    println!(
        "fake_ytdlp: pick to first byte, the page at hand: {:?} ms (median {} ms)",
        times, times[2]
    );
    assert!(times[2] < 1500, "{times:?}");

    // The same pick that the helper chooses (a selector DDM leaves to it, before #2.4 every
    // pick): one process more before the first byte, and its run after the streams.
    let mut helper = Vec::new();
    for _ in 0..5 {
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(tools.path().join("page.json"), &page).unwrap();
        let asked = Instant::now();
        let job = start(
            tools.path(),
            out.path(),
            "b[format_id~=^18$]",
            None,
            engine(4, fast),
        );
        let (p, first, _) = wait(&job, asked);
        assert!(
            matches!(p.state, State::Done(_)),
            "{:?}: {:?}",
            p.state,
            log_of(&p)
        );
        let ran = runs(tools.path());
        assert!(ran.iter().any(|r| r.contains("MDMJ")), "{ran:?}");
        helper.push(first.expect("bytes came").as_millis());
    }
    helper.sort();
    println!(
        "fake_ytdlp: pick to first byte, the helper choosing (a fake helper, ~30 ms a run; the \
         real one ~6.5 s): {:?} ms (median {} ms)",
        helper, helper[2]
    );

    // Its own look-up, then DDM's choice: one helper run (the look-up), none after it.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(tools.path().join("page.json"), &page).unwrap();
    let job = start(
        tools.path(),
        out.path(),
        "b[height=360]",
        None,
        engine(4, fast),
    );
    let (p, _, _) = wait(&job, Instant::now());
    assert!(
        matches!(p.state, State::Done(_)),
        "{:?}: {:?}",
        p.state,
        log_of(&p)
    );
    let ran = runs(tools.path());
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert!(ran[0].contains("-J"), "{ran:?}");

    // A quality the page doesn't offer: the nearest below, chosen by DDM again for the engine
    // (it once asked for the first one again, and failed).
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(tools.path().join("page.json"), &page).unwrap();
    let job = start(
        tools.path(),
        out.path(),
        "bv*[height=720]+ba/b[height=720]",
        None,
        engine(4, fast),
    );
    let (p, _, _) = wait(&job, Instant::now());
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        log.iter().any(|t| t == "Downloaded 18 640x360 instead"),
        "{log:?}"
    );

    // A media server that can't be reached, an alternative listed (`mn`): the download starts on
    // the first at once, the check beside it finds it dead, and the stream moves.
    mdm_tools::video::check_servers_with(
        |host| !host.contains("sn-dead"),
        |link| !link.contains("://rr1---sn-dead"),
    );
    let at = |node: &str| {
        format!(
            "http://rr1---{node}.googlevideo.com:{port}/videoplayback?itag=18&mn={node}%2Csn-alive"
        )
    };
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        one_file(&at("sn-dead"), SIZE),
    )
    .unwrap();
    let job = start(
        tools.path(),
        out.path(),
        "b",
        None,
        engine(4, Duration::from_secs(2)),
    );
    let (p, _, _) = wait(&job, Instant::now());
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == lab_bytes(3, SIZE),
        "the stream whole: {:?}",
        log_of(&p)
    );
    assert!(
        log.iter()
            .any(|t| t
                == "The server rr1---sn-dead.googlevideo.com can't be reached; moving to another"),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|t| t.contains("downloading from rr1---sn-alive.googlevideo.com")),
        "{log:?}"
    );
    assert_eq!(runs(tools.path()).len(), 1, "one look-up, no other run");

    // macOS's loopback holds only 127.0.0.1 (another address needs an administrator's
    // `ifconfig lo0 alias`): the servers that hang or stop, each on an address of its own, are
    // tested on Linux and Windows.
    let other_loopback = !cfg!(target_os = "macos");
    // The hanging server's connections, kept open until the end.
    let held = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    if other_loopback {
        // A server that takes the connection and sends nothing (an ISP's cache that hangs): once
        // the other server listed for it answers, the stream goes there, in seconds, not after
        // minutes on the same one.
        let hang = std::net::TcpListener::bind(("127.0.0.2", port)).expect("a listener that hangs");
        {
            let held = held.clone();
            std::thread::spawn(move || {
                for c in hang.incoming().flatten() {
                    held.lock().unwrap().push(c);
                }
            });
        }
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(
            tools.path().join("page.json"),
            one_file(&at("sn-hang"), SIZE),
        )
        .unwrap();
        let asked = Instant::now();
        let job = start(tools.path(), out.path(), "b", None, engine(4, fast));
        let (p, first, _) = wait(&job, asked);
        let log = log_of(&p);
        assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
        assert!(
            std::fs::read(out.path().join("Talk.mp4")).unwrap() == lab_bytes(3, SIZE),
            "the stream whole: {:?}",
            log_of(&p)
        );
        assert!(
            log.iter().any(|t| t
                == "nothing came from rr1---sn-hang.googlevideo.com in 2 s; rr1---sn-alive.googlevideo.com answers; going there"),
            "{log:?}"
        );
        let first = first.expect("bytes came");
        // 2 s and a moment (a loaded machine takes longer), well before the 8 s of silence.
        assert!(first < Duration::from_secs(7), "{first:?}: {log:?}");
        println!(
            "fake_ytdlp: a hanging server left for its alternative: first byte {} ms after the \
             pick, done in {} ms",
            first.as_millis(),
            asked.elapsed().as_millis()
        );
    }

    // Shorter waits from here on (each case waits for silence to end).
    mdm_tools::streams::stall_after(Duration::from_millis(1500));

    if other_loopback {
        // A server that sends half the stream and then nothing more (its connections kept open):
        // the stream goes on from another server listed for it, from where it was, not over again.
        let stop_sent = Sent::default();
        serve(
            std::net::TcpListener::bind(("127.0.0.4", port)).expect("a server that stops"),
            lab_bytes(3, SIZE),
            (SIZE / 2) as usize,
            stop_sent.clone(),
        );
        alive_sent.store(0, std::sync::atomic::Ordering::Relaxed);
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(
            tools.path().join("page.json"),
            one_file(&at("sn-stop"), SIZE),
        )
        .unwrap();
        let asked = Instant::now();
        let job = start(tools.path(), out.path(), "b", None, engine(4, fast));
        let (p, _, _) = wait(&job, asked);
        let log = log_of(&p);
        assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
        assert!(
            std::fs::read(out.path().join("Talk.mp4")).unwrap() == lab_bytes(3, SIZE),
            "the stream whole: {log:?}"
        );
        assert!(
            log.iter().any(|t| t
                == "rr1---sn-stop.googlevideo.com stopped sending for 2 s; asking rr1---sn-alive.googlevideo.com instead"),
            "{log:?}"
        );
        let (from_stop, from_alive) = (
            stop_sent.load(std::sync::atomic::Ordering::Relaxed),
            alive_sent.load(std::sync::atomic::Ordering::Relaxed),
        );
        assert!(
            from_stop > 0 && from_alive < SIZE,
            "what came before is kept: {from_stop} bytes from the first server, {from_alive} from \
             the second; {log:?}"
        );
        println!(
            "fake_ytdlp: a server that stopped midway left for its alternative, its {} KB kept, \
             done in {} ms",
            from_stop >> 10,
            asked.elapsed().as_millis()
        );
    }

    // The network gone (no server of the stream takes a connection): waited for, not every
    // server tried in vain; once it is back, the stream goes on.
    static NET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    mdm_tools::video::check_servers_with(
        |host| NET.load(std::sync::atomic::Ordering::Relaxed) && !host.contains("sn-dead"),
        |link| !link.contains("://rr1---sn-dead"),
    );
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        one_file(&at("sn-hang"), SIZE),
    )
    .unwrap();
    let job = start(tools.path(), out.path(), "b", None, engine(4, fast));
    let end = Instant::now() + Duration::from_secs(30);
    while !log_of(&job.progress())
        .iter()
        .any(|t| t.contains("waiting for the network to come back"))
    {
        assert!(Instant::now() < end, "{:?}", log_of(&job.progress()));
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(job.progress().state, State::Running, "it waits");
    NET.store(true, std::sync::atomic::Ordering::Relaxed);
    let (p, _, _) = wait(&job, Instant::now());
    let log = log_of(&p);
    assert!(matches!(p.state, State::Done(_)), "{:?}: {log:?}", p.state);
    assert!(
        log.iter().any(|t| t
            == "rr1---sn-hang.googlevideo.com can't be reached; waiting for the network to come back"),
        "{log:?}"
    );
    assert!(
        std::fs::read(out.path().join("Talk.mp4")).unwrap() == lab_bytes(3, SIZE),
        "the stream whole: {log:?}"
    );

    if other_loopback {
        // Every server hangs, the page's fresh address too: the download fails with the reason,
        // in seconds, not minutes of "Connecting...".
        let alone = format!("http://rr1---sn-hang.googlevideo.com:{port}/videoplayback?itag=18");
        let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(tools.path().join("page.json"), one_file(&alone, SIZE)).unwrap();
        let asked = Instant::now();
        let job = start(tools.path(), out.path(), "b", None, engine(4, fast));
        let (p, _, _) = wait(&job, asked);
        let log = log_of(&p);
        let State::Failed(why) = &p.state else {
            panic!("{:?}: {log:?}", p.state);
        };
        assert!(why.contains("sent nothing"), "{why}");
        assert!(
            log.iter()
                .any(|t| t.contains("asking the page for a fresh address")),
            "{log:?}"
        );
        assert!(
            asked.elapsed() < Duration::from_secs(30),
            "{:?}",
            asked.elapsed()
        );
        // The site asked twice in all (its look-up, one fresh address), not once per retry: a burst
        // of look-ups gets a home's address a bot check.
        let ran = runs(tools.path());
        assert_eq!(ran.len(), 2, "{ran:?}");
    }
    mdm_tools::streams::stall_after(Duration::from_secs(8));
    drop(held);

    // A big stream of a known size: every connection the options give, from the start.
    let (tools, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(
        tools.path().join("page.json"),
        one_file(&lab.url("/gen/48M/big.mp4?seed=5&rate=2M"), 48 << 20),
    )
    .unwrap();
    let asked = Instant::now();
    let job = start(tools.path(), out.path(), "b", None, engine(8, fast));
    let end = Instant::now() + Duration::from_secs(60);
    let (mut first, mut most) = (None, 0);
    loop {
        let p = job.progress();
        if p.downloaded > 0 {
            first.get_or_insert_with(Instant::now);
        }
        if let Some(e) = &p.engine {
            most = most.max(
                e.connections
                    .iter()
                    .filter(|c| matches!(c.status, mdm_engine::download::ConnStatus::Receiving))
                    .count(),
            );
        }
        if first.is_some_and(|f| f.elapsed() > Duration::from_millis(1500)) {
            break;
        }
        assert!(
            Instant::now() < end && p.state == State::Running,
            "{:?}",
            log_of(&p)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    job.stop();
    let _ = wait(&job, asked);
    println!(
        "fake_ytdlp: a 48 MB stream: {most} connections receiving within 1.5 s of its first byte"
    );
    assert!(most >= 6, "every connection at once: {most}");
    println!("fake_ytdlp: the start's checks ok");
}
