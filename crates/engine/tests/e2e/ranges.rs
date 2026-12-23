//! Ranges and validators: weak ETags, servers and CDNs that ignore ranges, the probe, a tiny file,
//! requests capped in size (#769).

use super::*;

#[tokio::test]
async fn a_weak_etag_means_no_if_range() {
    let s = server("rate=4M&etag=weak").await;
    let (log, _) = fetch(&s, "/gen/4M?seed=20", 20, fast_opts()).await;
    assert!(log.iter().filter(|e| e.status == 206).count() > 1);
    assert!(
        log.iter().all(|e| e.if_range.is_none()),
        "neither the weak ETag nor the date behind it"
    );
}

#[tokio::test]
async fn per_node_etags_fall_back_to_the_date() {
    // Every answer carries a new ETag for the same file, as CDN nodes do.
    let s = server("rate=4M&etag=per-request").await;
    let (log, size) = fetch(&s, "/gen/8M?seed=21", 21, fast_opts()).await;
    assert_eq!(size, 8 << 20);
    assert!(
        log.iter().filter(|e| e.status == 206).count() > 1,
        "still segmented, not one connection"
    );
    assert!(
        log.iter()
            .any(|e| e.status == 206 && e.if_range.as_deref().is_some_and(|v| !v.starts_with('"'))),
        "validated with Last-Modified"
    );
}

/// A site whose servers each give the file a date and an ETag of their own (a CDN's machines, a
/// cluster's): their bytes are compared, and the download goes on over all of them.
#[tokio::test]
async fn a_sites_copies_with_their_own_dates_are_one_file() {
    let s = server("rate=2M&copies=3").await;
    let (log, size) = fetch(&s, "/gen/8M/copies.bin?seed=23", 23, fast_opts()).await;
    assert_eq!(size, 8 << 20);
    let parts = log
        .iter()
        .filter(|e| e.status == 206 && e.body_len > 64 << 10)
        .count();
    assert!(parts > 1, "on several connections: {log:#?}");
}

/// A connection that always breaks in the middle of the file is the network's failure, not the
/// file's: the download goes on by itself later.
#[tokio::test]
async fn an_answer_that_always_breaks_off_is_a_network_failure() {
    let s = server("no_range=true&drop_after=256K").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/1M?seed=5").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let e = Download::start(req, fast_opts()).wait().await.unwrap_err();
    assert!(e.network_lost(), "{e:?}");
}

#[tokio::test]
async fn no_range_server_uses_one_connection() {
    // Rate-limited: unlimited, the 200 sent to a range attempt can fit whole into the socket
    // buffers before the engine drops it, and the server logs it complete (macOS runners). The
    // byte at 2 MiB is held back until the engine knows the server has no ranges, so the range
    // attempts always come while the probe is still streaming, however busy the machine (#136).
    let s = server("no_range=true&rate=8M&stall_at=2M").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/3M?seed=4").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let dl = Download::start(req, fast_opts());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while dl.snapshot().resumable != Some(false) {
        assert!(
            std::time::Instant::now() < deadline,
            "never learned the server has no ranges"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    s.set_faults(Faults::parse("no_range=true&rate=8M").unwrap());
    let out = dl.wait().await.expect("download succeeds");
    let size = out.size;
    let mut want = vec![0; 3 << 20];
    content::fill(4, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let log = s.log();
    assert_eq!(size, 3 << 20);
    // Like IDM (lab S6): range attempts get 200 and are dropped; the probe finishes alone.
    let complete: Vec<_> = log.iter().filter(|e| e.outcome == "complete").collect();
    let requests: Vec<_> = log
        .iter()
        .map(|e| {
            (
                e.range.clone(),
                e.outcome.clone(),
                e.bytes_sent,
                e.t_start_ms,
                e.t_end_ms,
            )
        })
        .collect();
    assert_eq!(complete.len(), 1, "{requests:#?}");
    assert_eq!(complete[0].range, None, "the probe is a plain GET");
}

/// Part of #136: a server without ranges sends the file once, even when the range attempts are
/// answered after the probe's plain GET has run on (a busy machine): every part is taken by the
/// probe, none is fetched again by a fresh start on one connection.
#[tokio::test]
async fn a_server_without_ranges_sends_the_file_once() {
    // The probe takes about 375 ms; every range attempt is answered after 300 ms, so the first
    // answers come while it runs and a retry's after it has ended. The range attempts' answers
    // (the whole file, which the engine drops at their headers) come at 32 KB/s: at the probe's
    // 8 MB/s the server filled each one's socket (1.3 MiB on Windows) before a starved CPU had
    // dropped them, and 7 of them made 12.8 MB served for 3 MiB (#201).
    let s = server("no_range=true&rate=8M&range_latency_ms=300&range_rate=32K").await;
    let (log, size) = fetch(&s, "/gen/3M?seed=41", 41, fast_opts()).await;
    assert_eq!(size, 3 << 20);
    let sent: u64 = log.iter().map(|e| e.bytes_sent).sum();
    let requests: Vec<_> = log
        .iter()
        .map(|e| (e.range.clone(), e.outcome.clone(), e.bytes_sent))
        .collect();
    // One plain GET, the probe: no start over on one connection. The bytes served beyond the
    // file are what the server had written into the range attempts' sockets when the engine
    // dropped them (32 KB a second each); a second copy would double them.
    assert_eq!(
        log.iter().filter(|e| e.range.is_none()).count(),
        1,
        "{requests:#?}"
    );
    assert!(
        sent < 2 * size,
        "{sent} bytes served for a {size}-byte file: {requests:#?}"
    );
    assert_eq!(
        log.iter().filter(|e| e.outcome == "complete").count(),
        1,
        "{requests:#?}"
    );
}

/// A CDN whose edges sometimes ignore ranges, with the same file and the same ETag: a full
/// answer to a range request is retried, and the download stays on several connections (#136:
/// telling it from a server without ranges must not cost it its speed). `every` = 2: the very
/// first range request is the one answered in full; 3: one in three.
async fn a_cdn_ignoring_ranges_now_and_then(every: u32, seed: u64) {
    let s = server(&format!("rate=2M&no_range_every={every}")).await;
    let path = format!("/gen/8M/cdn.bin?seed={seed}");
    let (log, size) = fetch(&s, &path, seed, fast_opts()).await;
    assert_eq!(size, 8 << 20);
    let ranged: Vec<LogEntry> = log.iter().filter(|e| e.status == 206).cloned().collect();
    assert!(
        max_concurrent(&ranged) >= 2,
        "one connection only: {:?}",
        log.iter()
            .map(|e| (e.range.clone(), e.status, e.outcome.clone()))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_cdn_ignoring_the_first_range_stays_segmented() {
    a_cdn_ignoring_ranges_now_and_then(2, 44).await;
}

#[tokio::test]
async fn a_cdn_ignoring_one_range_in_three_stays_segmented() {
    a_cdn_ignoring_ranges_now_and_then(3, 45).await;
}

#[tokio::test]
async fn probe_is_a_plain_get() {
    let s = server("rate=4M").await;
    let (log, _) = fetch(&s, "/gen/2M?seed=6", 6, fast_opts()).await;
    assert_eq!(log.iter().filter(|e| e.range.is_none()).count(), 1);
    assert!(
        log.iter()
            .all(|e| e.user_agent.as_deref() == Some(mdm_engine::agent::automatic().as_str()))
    );
}

#[tokio::test]
async fn tiny_file_is_not_split() {
    let s = server("").await;
    let (log, _) = fetch(&s, "/gen/16K?seed=5", 5, fast_opts()).await;
    assert_eq!(log.iter().filter(|e| e.bytes_sent > 0).count(), 1);
}

#[tokio::test]
async fn a_server_that_sometimes_ignores_ranges_still_completes() {
    let s = server("rate=1M").await;
    let (_dir, state) = paused(&s, "/gen/8M/r.bin?seed=17").await;
    // Every other request is answered in full (same file, same validator): not a changed file.
    with_faults(&state, "no_range_every=2");
    let out = Download::resume(state, Default::default(), fast_opts())
        .unwrap()
        .wait()
        .await
        .expect("completes");
    let mut want = vec![0; 8 << 20];
    content::fill(17, 0, &mut want);
    assert!(
        std::fs::read(&out.path).unwrap() == want,
        "content mismatch"
    );
}

/// The span a ranged request asked for (`bytes=a-b`), in bytes.
fn asked_len(range: &str) -> Option<u64> {
    let (a, b) = range.strip_prefix("bytes=")?.split_once('-')?;
    Some(b.parse::<u64>().ok()? - a.parse::<u64>().ok()? + 1)
}

/// #769: a server that slows long answers down (YouTube's media servers, yt-dlp's
/// `http_chunk_size`): under `request_cap` every request, the first one too, asks for at most
/// that many bytes, one after another on each connection, and the file comes whole.
#[tokio::test]
async fn requests_stay_within_the_cap() {
    let s = server("rate=8M").await;
    const CAP: u64 = 256 * 1024;
    let opts = Options {
        request_cap: Some(CAP),
        max_connections: 4,
        ..fast_opts()
    };
    let (log, size) = fetch(&s, "/gen/3M/capped.bin?seed=769", 769, opts).await;
    assert_eq!(size, 3 << 20);
    let file: Vec<&LogEntry> = log.iter().filter(|e| e.path.starts_with("/gen/")).collect();
    assert!(
        file.iter().all(|e| e.status == 206),
        "every answer is a range"
    );
    let spans: Vec<u64> = file
        .iter()
        .map(|e| e.range.as_deref().and_then(asked_len).expect("a range"))
        .collect();
    assert!(
        spans.iter().all(|n| *n <= CAP),
        "a request over the cap: {spans:?}"
    );
    // 3 MB in pieces of 256 KB at most: twelve requests or more, kept alive on few connections.
    assert!(spans.len() >= 12, "{} requests", spans.len());
    assert!(
        file.iter().any(|e| e.conn_req > 1),
        "the next piece goes on the same connection"
    );
    assert!(max_concurrent(&log) >= 2, "connections ran in parallel");
}

/// #769: a capped download stopped half-way resumes with capped requests and comes whole.
#[tokio::test]
async fn a_capped_download_resumes_within_the_cap() {
    let s = server("rate=2M").await;
    const CAP: u64 = 128 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("capped-resume.bin");
    let opts = Options {
        request_cap: Some(CAP),
        max_connections: 3,
        save_interval: std::time::Duration::from_millis(100),
        ..fast_opts()
    };
    let req = Request {
        url: s.url("/gen/2M/r.bin?seed=770").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::File(dest.clone()),
    };
    let dl = Download::start(req, opts.clone());
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if dl.snapshot().downloaded > 600 * 1024 {
            break;
        }
    }
    dl.cancel();
    let _ = dl.wait().await;
    let state = mdm_engine::state::state_path(&dest);
    assert!(state.exists(), "the resume state is kept");
    s.clear_log();
    let out = Download::resume(state, Default::default(), opts)
        .expect("resumes")
        .wait()
        .await
        .expect("completes");
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; data.len()];
    content::fill(770, 0, &mut want);
    assert!(data.len() == 2 << 20 && data == want, "content mismatch");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    let spans: Vec<u64> = s
        .log()
        .iter()
        .filter(|e| e.path.starts_with("/gen/"))
        .filter_map(|e| e.range.as_deref().and_then(asked_len))
        .collect();
    assert!(
        !spans.is_empty() && spans.iter().all(|n| *n <= CAP),
        "{spans:?}"
    );
}
