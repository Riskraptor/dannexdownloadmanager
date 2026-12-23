//! Connections: segments over many, dead addresses, the global and group caps, a server's
//! connection limit learned, slow and stalled connections, sockets reused, drops and busy servers.

use super::*;

#[tokio::test]
async fn segmented_download_uses_many_connections() {
    let s = server("rate=4M").await;
    let (log, size) = fetch(&s, "/gen/8M/a.bin?seed=1", 1, fast_opts()).await;
    assert_eq!(size, 8 << 20);
    // The probe plus one ranged request per other connection (more only if a split happens,
    // which depends on timing when all connections run at the same speed).
    let ranged = log.iter().filter(|e| e.status == 206).count();
    let others = Options::default().max_connections as usize - 1;
    assert!(
        ranged >= others,
        "expected ≥ {others} ranged requests, got {ranged}"
    );
    assert!(max_concurrent(&log) >= 4, "connections ran in parallel");
}

#[tokio::test]
async fn connections_skip_a_dead_address() {
    let s = server("").await;
    let port = s.url("/").parse::<url::Url>().unwrap().port().unwrap();
    // The host's first address never answers (TEST-NET-1); the second is the lab server.
    // A connect timeout long enough that waiting on the dead address can't pass for a slow
    // machine (#136): 60 s per address, against the 30 s the whole download is given.
    let opts = Options {
        hosts: vec![(
            "mirror.test".into(),
            vec!["192.0.2.1".parse().unwrap(), "127.0.0.1".parse().unwrap()],
        )],
        connect_timeout: std::time::Duration::from_secs(120),
        ..Options::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://mirror.test:{port}/gen/2M?seed=19")
            .parse()
            .unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    // Without the race every connection would wait 60 s on the dead address (half the connect
    // timeout) before trying the next. The guard allows 60 s on a cold or starved machine; it
    // also proves suite load cannot make address racing look broken.
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        Download::start(req, opts).wait(),
    )
    .await
    .expect("the connections waited for the dead address")
    .expect("completes");
    let mut want = vec![0; 2 << 20];
    content::fill(19, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
}

#[tokio::test]
async fn a_slow_download_does_not_rewrite_its_state_every_tick() {
    let s = server("rate=4K").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/1M/slow.bin?seed=22").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        save_interval: std::time::Duration::from_millis(50),
        ..fast_opts()
    };
    let dl = Download::start(req, opts);
    let state = loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if let Some(f) = dl.snapshot().file {
            let p = mdm_engine::state::state_path(&f);
            if p.exists() {
                break p;
            }
        }
    };
    let first = std::fs::read(&state).unwrap();
    // Save ticks while bytes trickle in: no flush is due, nothing is rewritten. Waits for the
    // bytes themselves, not a time (#201: on a starved CPU none had come in a second): the first
    // ones, then more, over at least a second (20 ticks; fewer on a starved CPU, never none).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let running = &dl;
    let bytes_in = move |more_than: u64| async move {
        while running.snapshot().downloaded <= more_than {
            assert!(std::time::Instant::now() < deadline, "no bytes came in");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        running.snapshot().downloaded
    };
    let ticks = tokio::time::sleep(std::time::Duration::from_secs(1));
    let early = bytes_in(0).await;
    bytes_in(early).await;
    ticks.await;
    assert_eq!(
        std::fs::read(&state).unwrap(),
        first,
        "rewritten between flushes"
    );
    // Pausing always flushes and records the progress.
    dl.cancel();
    let _ = dl.wait().await;
    let last = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert!(last.downloaded() > 0);
    assert_ne!(std::fs::read(&state).unwrap(), first);
}

#[tokio::test]
async fn a_global_cap_is_shared_by_all_downloads() {
    let s = server("").await;
    // Timed from the cap's start: its budget builds up from then on, however long the
    // downloads take to start (a burst of up to a second's), so 2 MiB can't take less than 2 s.
    let started = std::time::Instant::now();
    let global = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(Some(1 << 20)));
    let opts = Options {
        global: Some(global),
        ..fast_opts()
    };
    let (a, b) = tokio::join!(
        fetch(&s, "/gen/1M/a.bin?seed=25", 25, opts.clone()),
        fetch(&s, "/gen/1M/b.bin?seed=26", 26, opts.clone()),
    );
    assert_eq!((a.1, b.1), (1 << 20, 1 << 20));
    // 2 MiB through one 1 MiB/s cap.
    let took = started.elapsed();
    assert!(
        took >= std::time::Duration::from_millis(1700),
        "took {took:?}"
    );
}

/// #769: a group's limit (a gallery's files) is one for every download of the group, beside the
/// limit for all downloads; it holds on a server without ranges too (one connection, in order).
#[tokio::test]
async fn a_group_limit_is_shared_by_its_downloads() {
    let s = server("").await;
    let started = std::time::Instant::now();
    let group = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(Some(1 << 20)));
    let global = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(Some(64 << 20)));
    let opts = Options {
        group: Some(group.clone()),
        global: Some(global.clone()),
        ..fast_opts()
    };
    let (a, b) = tokio::join!(
        fetch(&s, "/gen/1M/a.bin?seed=29", 29, opts.clone()),
        fetch(&s, "/gen/1M/b.bin?seed=30&no_range=1", 30, opts.clone()),
    );
    assert_eq!((a.1, b.1), (1 << 20, 1 << 20));
    // 2 MiB through one 1 MiB/s group limit; the limit for all downloads counted them too.
    let took = started.elapsed();
    assert!(
        took >= std::time::Duration::from_millis(1700),
        "took {took:?}"
    );
    assert!(group.taken() >= 2 << 20 && global.taken() >= 2 << 20);
}

#[tokio::test]
async fn a_host_connection_limit_is_learned_and_reused() {
    // The cap is learned from the connections seen receiving at once when others are refused.
    // On a starved CPU the first connection (the probe) could finish its part before the second
    // had its first bytes, so only one was ever seen and the cap learned was 1 (#136). Now the
    // byte at 256 KiB, inside the probe's part however the file is split, is held back until
    // the cap is learned: the probe keeps receiving while the other connection fetches the rest.
    let s = server("rate=2M&max_conns=2&stall_at=256K").await;
    let limits = std::sync::Arc::new(mdm_engine::hosts::HostLimits::default());
    let opts = Options {
        host_limits: Some(limits.clone()),
        ..fast_opts()
    };
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/4M/a.bin?seed=30").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, opts.clone());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while limits.cap("127.0.0.1") != Some(2) {
        assert!(
            std::time::Instant::now() < deadline,
            "the cap learned: {:?}",
            limits.learned()
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    s.set_faults(Faults::parse("rate=2M&max_conns=2").unwrap());
    let out = dl.wait().await.expect("download succeeds");
    let mut want = vec![0; 4 << 20];
    content::fill(30, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    // Every request of the first download has ended and given its slot back.
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    assert!(s.log().iter().any(|e| e.outcome == "fault:max_conns"));
    assert_eq!(limits.cap("127.0.0.1"), Some(2), "{:?}", limits.learned());
    // The next download from the host opens only what it allows: nothing is refused for a
    // connection too many. A connection that reconnects (its part done, it takes over or
    // splits another) can still be refused once: the server sees that the client dropped its
    // previous response only when it next writes to it, and on a starved CPU the new request
    // can come first (#224). That refusal is told by the server's count at the time: one of
    // the responses holding the slots had been sent up to where another part begins, so the
    // client had all it needed of it and had dropped it, or was about to.
    s.clear_log();
    let (second, size) = fetch(&s, "/gen/4M/b.bin?seed=31", 31, opts).await;
    assert_eq!(size, 4 << 20);
    let starts: Vec<u64> = second
        .iter()
        .filter(|e| matches!(e.status, 200 | 206))
        .map(|e| e.body_start)
        .collect();
    let done = |h: &mdm_labserver::Held| starts.iter().any(|&s| h.from < s && s <= h.sent_to);
    let too_many: Vec<_> = second
        .iter()
        .filter(|e| e.outcome == "fault:max_conns" && !e.held.iter().any(done))
        .collect();
    assert!(
        too_many.is_empty(),
        "refused: {:?}; requests: {:?}",
        too_many.iter().map(|e| &e.held).collect::<Vec<_>>(),
        second
            .iter()
            .map(|e| (e.body_start, e.bytes_sent, &e.outcome))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_refusal_below_the_learned_cap_is_retried() {
    // The cap (2) is known, but a slot is still held elsewhere (here another client; in practice
    // a connection of ours that just closed and the server hasn't noticed yet): the second
    // connection is refused while only one works. It must come back once the slot frees, not
    // leave the whole file to one connection (benchmark 2026-10-29).
    // The other client's slot is held by the test until our download has been refused (#136:
    // a blocking request could end before our second connection asked). Our download can't
    // finish meanwhile either: the server holds back its byte at 6 MiB until a second connection
    // has joined, so on a starved CPU the first one can't fetch the whole file alone before it.
    let s = server("rate=2M&max_conns=2&stall_at=6M").await;
    let ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let limits = std::sync::Arc::new(mdm_engine::hosts::HostLimits::default());
    limits.refused("127.0.0.1", 2);
    limits.refused("127.0.0.1", 2);
    let blocker = s.hold_slot(ip);
    let opts = Options {
        host_limits: Some(limits),
        // Room to come back after the slot frees, however slowly the test notices the refusal.
        max_retries: 8,
        ..fast_opts()
    };
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/8M/c.bin?seed=33").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, opts);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !s
        .log()
        .iter()
        .any(|e| e.path.contains("c.bin") && e.outcome == "fault:max_conns")
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the blocker held a slot"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // The slot frees: a second connection can join, and once it has the first may go on.
    drop(blocker);
    let receiving = |dl: &Download| {
        dl.snapshot()
            .connections
            .iter()
            .filter(|c| matches!(c.status, mdm_engine::download::ConnStatus::Receiving))
            .count()
    };
    while receiving(&dl) < 2 {
        assert!(
            std::time::Instant::now() < deadline,
            "no second connection joined"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    s.set_faults(Faults::parse("rate=2M&max_conns=2").unwrap());
    let out = dl.wait().await.expect("download succeeds");
    let size = out.size;
    let mut want = vec![0; 8 << 20];
    content::fill(33, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    assert_eq!(size, 8 << 20);
    let ours: Vec<_> = log.iter().filter(|e| e.path.contains("c.bin")).collect();
    assert!(
        ours.iter().any(|e| e.outcome == "fault:max_conns"),
        "the blocker held a slot"
    );
    // Retired, connection 2's half would wait for connection 1 to finish its own: sequential.
    let served: Vec<LogEntry> = ours
        .iter()
        .filter(|e| e.status != 503)
        .map(|e| (*e).clone())
        .collect();
    assert_eq!(
        max_concurrent(&served),
        2,
        "a second connection joined once the slot freed: {:?}",
        ours.iter()
            .map(|e| (e.status, e.t_start_ms, e.t_end_ms, &e.outcome))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn slow_connections_reconnect_instead_of_holding_the_end() {
    // Every third request crawls at 1 KB/s. The other connections split such a request's part
    // and take its halves over, down to pieces too small to split again (64 KiB here): without
    // shedding, a slow request holds the end on such a piece for over a minute.
    let s = server("rate=8M&slow_every=3&slow_rate=1K").await;
    let opts = Options {
        min_split: 64 << 10,
        ..fast_opts()
    };
    let (log, size) = fetch(&s, "/gen/8M/slow.bin?seed=32", 32, opts).await;
    assert_eq!(size, 8 << 20);
    // Timed from each slow request's own start, not the download's (#201: on a starved CPU the
    // whole download took 8-25 s against an 8 s budget, and at 20 KB/s it took under 8 s without
    // shedding too). Shedding drops a slow request once 2 s have shown it slow (or lets it end
    // with under 2 s of its own pace left): about 2 s on an idle machine, up to 8 s on a starved
    // one. Without shedding the last ones run 64 s or more.
    let slow: Vec<_> = log
        .iter()
        .filter(|e| e.rate == Some(1024))
        .map(|e| (e.t_end_ms - e.t_start_ms, e.bytes_sent, e.body_len))
        .collect();
    assert!(!slow.is_empty(), "the fault was there");
    assert!(
        slow.iter().all(|(ms, ..)| *ms < 20_000),
        "a slow request held its piece (ms, sent, asked): {slow:?}"
    );
}

#[tokio::test]
async fn a_stalled_connection_reconnects_instead_of_waiting_out_the_read_timeout() {
    // Every third response goes silent after 256 KiB, its connection left open. Its part can't
    // be split below 1 MiB, so the download waits for it: until the read timeout (12 s) before,
    // a few seconds now (the others received after it went quiet: the line works).
    let s = server("rate=4M&stall_every=3&stall_after=256K").await;
    let opts = Options {
        min_split: 1 << 20,
        ..fast_opts()
    };
    let started = std::time::Instant::now();
    let (log, size) = fetch(&s, "/gen/16M/stall.bin?seed=41", 41, opts).await;
    let took = started.elapsed();
    assert_eq!(size, 16 << 20);
    let stalled: Vec<_> = log
        .iter()
        .filter(|e| e.bytes_sent == 256 << 10 && e.outcome == "aborted")
        .map(|e| e.t_end_ms - e.t_start_ms)
        .collect();
    assert!(!stalled.is_empty(), "the fault was there: {log:#?}");
    // 3 s of silence (more on a starved machine); the read timeout would be 12 s.
    assert!(
        stalled.iter().all(|ms| *ms < 10_000),
        "a stalled request held its part (ms): {stalled:?}"
    );
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
}

/// The download's last connection goes quiet shortly before its end, the other one done: the
/// rest is asked for again in seconds, not after the read timeout (12 s).
#[tokio::test]
async fn the_end_never_waits_out_a_connection_gone_quiet() {
    // Two parts of 1 MiB or a little more, whichever of the first half second's looks opens the
    // second connection: of a file of 2 MiB it got one only before the first byte had come.
    let s = server("rate=1M&stall_every=2&stall_after=1000K").await;
    let opts = Options {
        min_split: 1 << 20,
        ..fast_opts()
    };
    let (log, size) = fetch(&s, "/gen/2600K/end.bin?seed=42", 42, opts).await;
    assert_eq!(size, 2600 << 10);
    let quiet: Vec<_> = log
        .iter()
        .filter(|e| e.bytes_sent == 1000 << 10 && e.outcome == "aborted")
        .map(|e| e.t_end_ms - e.t_start_ms)
        .collect();
    assert!(!quiet.is_empty(), "the fault was there: {log:#?}");
    // A second of data, six of silence.
    assert!(quiet.iter().all(|ms| *ms < 11_500), "{quiet:?}");
}

#[tokio::test]
async fn a_small_file_from_a_server_slow_to_answer_stays_on_one_connection() {
    // Every answer takes 500 ms to come (TikTok's CDN takes 1.3 s): 1 MiB arrives on the first
    // connection before another would get its first byte, so no other is opened.
    let s = server("latency_ms=500&rate=8M").await;
    let (log, _) = fetch(&s, "/gen/1M/small.bin?seed=43", 43, fast_opts()).await;
    let asked: Vec<_> = log
        .iter()
        .filter(|e| e.path.ends_with("small.bin"))
        .map(|e| (e.range.clone(), e.status, e.outcome.clone()))
        .collect();
    assert_eq!(asked.len(), 1, "{asked:?}");
    // A bigger one at a slower pace still gets its connections.
    s.clear_log();
    let (log, _) = fetch(&s, "/gen/8M/bigger.bin?seed=44&rate=1M", 44, fast_opts()).await;
    let connections: std::collections::HashSet<_> = log
        .iter()
        .filter(|e| e.path.ends_with("bigger.bin"))
        .map(|e| e.peer)
        .collect();
    assert!(connections.len() >= 4, "{log:#?}");
}

/// The first answer waits unread while the server goes on sending: the file's information window
/// kept it open (`probe_kept`), as a slow start on a busy machine does (the file opened, a CI
/// runner's turn). What piled up comes at once when reading begins: counted as the first
/// connection's pace, a server slow to answer and slow to send looked fast enough to finish on
/// one connection before another could start, and the download stayed on one (CI, 2026-12-05).
#[tokio::test]
async fn an_answer_read_late_still_gets_its_connections() {
    // Each answer takes a second to come; then 512 KB/s a connection: 4 MiB takes 8 s on one,
    // about 2.5 s on eight.
    let s = server("latency_ms=1000&rate=512K").await;
    let url: url::Url = s.url("/gen/4M/late.bin?seed=46").parse().unwrap();
    let (_, kept) = mdm_engine::probe_kept(url.clone(), Default::default(), &fast_opts())
        .await
        .unwrap();
    assert!(kept.is_some(), "a 200 from byte 0 is kept");
    // The window stays open a while; the server fills what it can meanwhile.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url,
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start_with(req, fast_opts(), kept)
        .wait()
        .await
        .expect("download succeeds");
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; data.len()];
    content::fill(46, 0, &mut want);
    assert!(data == want && data.len() == 4 << 20, "content");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    let connections: std::collections::HashSet<_> = log
        .iter()
        .filter(|e| e.path.ends_with("late.bin"))
        .map(|e| e.peer)
        .collect();
    // Six on a quiet machine, one before; three when the test's own looks came late (three test
    // runs at once and a build).
    assert!(connections.len() >= 3, "{log:#?}");
}

#[tokio::test]
async fn sockets_are_reused_between_segments() {
    // Every other connection is slow: the fast ones finish early and take over the rest of the
    // slow ones' segments, on the keep-alive sockets they already have.
    let s = server("rate=4M&slow_every=2&slow_rate=512K").await;
    let opts = Options {
        max_connections: 4,
        ..fast_opts()
    };
    let (log, _) = fetch(&s, "/gen/8M?seed=18", 18, opts).await;
    let sockets: std::collections::HashSet<_> = log.iter().map(|e| e.peer).collect();
    assert!(
        log.iter().any(|e| e.conn_req > 1) && sockets.len() < log.len(),
        "{} sockets for {} requests",
        sockets.len(),
        log.len()
    );
}

#[tokio::test]
async fn survives_drops_and_503s() {
    let s = server("rate=8M&drop_after=300K&drop_every=3&fail_every=5").await;
    let (log, _) = fetch(&s, "/gen/6M?seed=2", 2, fast_opts()).await;
    assert!(log.iter().any(|e| e.outcome == "dropped"));
}

/// A server that answers a request now and then with 503 (every 4th of its requests here: the
/// first eight, which go out together, meet two of them, however busy the machine) while it
/// serves the rest: each refused connection's retry is served, so nothing is a connection limit.
/// A refusal counts toward one only when its retry is refused too: counted at the first, a server
/// busy now and then taught a cap below what it allows, the refused connections retired and the
/// download went on with fewer (flaky-50m, 2026-12-05).
#[tokio::test]
async fn a_server_refusing_now_and_then_teaches_no_connection_limit() {
    let s = server("rate=4M&fail_every=4").await;
    let limits = std::sync::Arc::new(mdm_engine::hosts::HostLimits::default());
    let opts = Options {
        host_limits: Some(limits.clone()),
        ..fast_opts()
    };
    let (log, size) = fetch(&s, "/gen/24M/flaky.bin?seed=45", 45, opts).await;
    assert_eq!(size, 24 << 20);
    let refused = log
        .iter()
        .filter(|e| e.outcome == "fault:fail_every")
        .count();
    assert!(refused >= 2, "the fault was there: {refused} refusal(s)");
    assert_eq!(limits.learned(), vec![], "no connection limit");
}

/// A server busy when the download starts (its first answers 503): the first request is retried
/// like any connection instead of failing the download (night e2e, 2026-10-30).
#[tokio::test]
async fn a_server_busy_at_the_start_is_retried() {
    let s = server("fail_first=3").await;
    let (log, _) = fetch(&s, "/gen/2M?seed=4", 4, fast_opts()).await;
    assert_eq!(
        log.iter()
            .filter(|e| e.outcome == "fault:fail_first")
            .count(),
        3
    );
}

/// A dead link still fails at once: only failures a later try may not have are retried.
#[tokio::test]
async fn a_dead_link_is_not_retried() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/not-a-size").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let err = Download::start(req, fast_opts()).wait().await.unwrap_err();
    assert!(err.to_string().contains("404"), "{err}");
    assert_eq!(s.log().len(), 1, "one request, no retries");
}

#[tokio::test]
async fn respects_server_connection_limit() {
    let s = server("rate=4M&max_conns=2").await;
    let (log, _) = fetch(&s, "/gen/4M?seed=3", 3, fast_opts()).await;
    assert!(log.iter().any(|e| e.outcome == "fault:max_conns"));
}

/// A server that turns extra connections away for a while (busy: 503 beyond two), then takes them
/// again: the download goes on with the two it takes, then has its connections back, one more at
/// a time (each tried above the limit it learned) until it has them all. Before, those turned
/// away retired for the rest of the download: a minute's busy server, or a blip, left a long
/// download on two connections for good.
#[tokio::test]
async fn connections_turned_away_for_a_while_come_back() {
    let s = server("rate=512K&max_conns=2").await;
    let limits = std::sync::Arc::new(mdm_engine::hosts::HostLimits::default());
    let opts = Options {
        host_limits: Some(limits.clone()),
        max_connections: 8,
        ..fast_opts()
    };
    let dir = tempfile::tempdir().unwrap();
    let dl = Download::start(
        Request {
            url: s.url("/gen/48M/back.bin?seed=34").parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts,
    );
    let receiving = |dl: &Download| {
        dl.snapshot()
            .connections
            .iter()
            .filter(|c| matches!(c.status, mdm_engine::download::ConnStatus::Receiving))
            .count()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while limits.cap("127.0.0.1").is_none() {
        assert!(std::time::Instant::now() < deadline, "no limit learned");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(receiving(&dl) <= 2);
    // The server takes every connection again.
    s.set_faults(Faults::parse("rate=512K").unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    while receiving(&dl) < 7 {
        assert!(
            std::time::Instant::now() < deadline,
            "{} receiving: {:?}",
            receiving(&dl),
            dl.snapshot().events
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let out = dl.wait().await.expect("download succeeds");
    let mut want = vec![0; 48 << 20];
    content::fill(34, 0, &mut want);
    assert!(std::fs::read(&out.path).unwrap() == want, "content");
    assert!(
        limits.cap("127.0.0.1").is_none_or(|c| c >= 7),
        "{:?}",
        limits.learned()
    );
}
