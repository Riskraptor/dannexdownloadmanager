//! The speed limiter: the whole download capped, a prompt stop under a low limit, a raised limit.

use super::*;

#[tokio::test]
async fn speed_limit_caps_the_whole_download() {
    // 8 connections, but the limit is per download (IDM: "for one file").
    let s = server("").await;
    // The download alone is timed, not the wait for the server's log (#201: `fetch` waits for
    // it, which a starved CPU stretched to seconds).
    let timed = |path: &str, seed: u64, opts: Options| {
        let dir = tempfile::tempdir().unwrap();
        let req = Request {
            url: s.url(path).parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        };
        async move {
            let started = std::time::Instant::now();
            let out = Download::start(req, opts)
                .wait()
                .await
                .expect("download succeeds");
            let secs = started.elapsed().as_secs_f64();
            let mut want = vec![0; 2 << 20];
            content::fill(seed, 0, &mut want);
            assert!(
                std::fs::read(&out.path).unwrap() == want,
                "content mismatch"
            );
            drop(dir);
            secs
        }
    };
    // At the same time, a yardstick: the same 2 MiB at 1 MiB/s, paced by the server on one
    // connection, with no limit of ours. It takes 2 s on an idle machine, and as long as the
    // machine makes it on a busy one.
    // An unlimited global cap beside the limit counts the bytes the connections pay for.
    let paid = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(None));
    let limited = Options {
        speed_limit: Some(1 << 20),
        global: Some(paid.clone()),
        ..fast_opts()
    };
    let one = Options {
        max_connections: 1,
        ..fast_opts()
    };
    let (secs, paced) = tokio::join!(
        timed("/gen/2M/limited.bin?seed=12", 12, limited),
        timed("/gen/2M/paced.bin?seed=13&rate=1M", 13, one),
    );
    // At least the time the limit allows: the budget builds up from the download's start, so
    // 2 MiB can't come in under 2 s (without the limit: well under a second).
    assert!(secs >= 1.9, "2 MB at 1 MB/s took {secs:.2}s");
    // Every byte kept was paid for once: no byte waits for the limit twice (or for bytes thrown
    // away), whatever the machine's speed.
    assert_eq!(paid.taken(), 2 << 20, "bytes paid for");
    // The upper bound only catches a limit far too strict: 5 times the yardstick, about 10 s on
    // an idle machine (#201: a fixed 6 s failed on a starved CPU or a busy CI runner, which took
    // 6-17 s; there the limited download took up to 3.9 times as long as the yardstick).
    assert!(
        secs < 5.0 * paced,
        "2 MB at 1 MB/s took {secs:.2}s (paced by the server: {paced:.2}s)"
    );
}

/// #39: under a low limit each connection waits seconds for its turn; Stop ends those waits
/// at once instead of waiting them out (it took about 4 s at 400 KB/s in the app).
#[tokio::test]
async fn stop_is_prompt_under_a_low_limit() {
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url("/gen/8M/slow.bin?seed=41").parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    // The global cap starts unlimited: it only counts the bytes each connection pays for, until
    // the test needs a connection in a long wait.
    let global = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(None));
    let opts = Options {
        speed_limit: Some(32 << 10),
        global: Some(global.clone()),
        ..fast_opts()
    };
    let dl = Download::start(req, opts);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while dl.snapshot().downloaded < 64 << 10 {
        assert!(std::time::Instant::now() < deadline, "never started");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    // A wait that can't pass for a slow machine (#201: a 1 s budget failed on a starved CPU,
    // where the stop itself took up to 3.4 s, about as long as the waits it must not sit out).
    // The cap goes to 32 KB/s with 4 MiB owed: any connection paying from now on waits two
    // minutes. Stop is pressed once one of them is in that wait.
    global.set(Some(32 << 10));
    let _ = tokio::time::timeout(std::time::Duration::ZERO, global.acquire(4 << 20)).await;
    let owed = global.taken();
    while global.taken() == owed {
        assert!(
            std::time::Instant::now() < deadline,
            "no connection paid again"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // Measured from Stop: a stop that waited would take 2 minutes, a prompt one well under 10 s
    // however busy the machine (it still writes what arrived, and the resume state).
    dl.cancel();
    let stopped = tokio::time::timeout(std::time::Duration::from_secs(10), dl.wait())
        .await
        .expect("Stop waited out the speed limit");
    assert!(
        matches!(stopped, Err(mdm_engine::Error::Cancelled)),
        "{:?}",
        stopped.map(|o| o.size)
    );
}

/// #621: a limit raised or removed while connections wait under the old one applies to those
/// waits at once. Here they wait at 256 bytes/s, where a chunk owes half a minute (the wait used
/// to be sat out: 1 MiB took 29 s after the limit went up), then the limit goes away (the global
/// cap) or up four million times (this download's).
#[tokio::test]
async fn a_raised_limit_wakes_the_connections_waiting() {
    let s = server("").await;
    for (seed, global) in [(44u64, true), (43, false)] {
        let dir = tempfile::tempdir().unwrap();
        let req = Request {
            url: s
                .url(&format!("/gen/1M/raised.bin?seed={seed}"))
                .parse()
                .unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        };
        let cap = std::sync::Arc::new(mdm_engine::limiter::Limiter::new(Some(256)));
        let opts = Options {
            speed_limit: (!global).then_some(256),
            global: global.then(|| cap.clone()),
            ..fast_opts()
        };
        let dl = Download::start(req, opts);
        // Long enough for the connections to be waiting their turn.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let before = dl.snapshot().downloaded;
        let raised = std::time::Instant::now();
        if global {
            cap.set(None);
        } else {
            dl.set_speed_limit(Some(1 << 30));
        }
        let out = tokio::time::timeout(std::time::Duration::from_secs(60), dl.wait())
            .await
            .expect("still waiting a minute after the limit went up")
            .expect("download succeeds");
        let took = raised.elapsed();
        println!("global: {global}, {before} bytes before, the rest in {took:?}");
        assert_eq!(out.size, 1 << 20);
        let mut want = vec![0; 1 << 20];
        content::fill(seed, 0, &mut want);
        assert!(
            std::fs::read(&out.path).unwrap() == want,
            "content mismatch"
        );
        // Unlimited, 1 MiB from this machine takes well under a second; the slack is for a
        // busy one. The old waits took a minute.
        assert!(
            took < std::time::Duration::from_secs(10),
            "global: {global}, took {took:?} after the limit went up"
        );
    }
}
