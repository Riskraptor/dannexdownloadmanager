//! The speed test: a slow web seed, the player with none of its tuning and with all of it.

use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

/// One run of the speed test: what it measured.
#[derive(Debug)]
struct Speed {
    first_frame: Duration,
    seek: Duration,
    stalls: u32,
    stalled: Duration,
    next: Duration,
}

/// The speed test (measured, not assumed): a series of two 2-minute episodes (MP4, 1.2 Mbit/s,
/// its index at the end: the worst case) on a slow web seed (DDM's lab server: each answer at
/// 75 KB/s, 200 ms before each; about twice the video's rate in all), streamed with none of the
/// player's tuning (as a torrent downloads by default: rarest pieces first; the player's own
/// defaults) and with all of it. Measured each time from a new session: the first frame; a seek to
/// 75 % played; stalls in the 30 s after; the next episode's first frame after playlist-next.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it); takes minutes"]
async fn speed_on_a_slow_web_seed_before_and_after() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    let show = web.join("Show");
    std::fs::create_dir_all(&show).unwrap();
    let mp4 = ["--ovc=mpeg4", "--ovcopts=b=1200k", "--of=mp4"];
    encode(
        &player.exe,
        "av://lavfi:testsrc=duration=120:size=640x360:rate=25",
        &show.join("Show.S01E01.mp4"),
        &mp4,
    );
    encode(
        &player.exe,
        "av://lavfi:testsrc2=duration=120:size=640x360:rate=25",
        &show.join("Show.S01E02.mp4"),
        &mp4,
    );
    std::fs::write(show.join("Show.S01E01.en.srt"), SRT_EN).unwrap();
    let spawner = mdm_torrent::librqbit::spawn_utils::BlockingSpawner::new(2);
    let torrent = mdm_torrent::librqbit::create_torrent(
        &show,
        mdm_torrent::librqbit::CreateTorrentOptions {
            name: None,
            trackers: Vec::new(),
            piece_length: Some(256 << 10),
        },
        &spawner,
    )
    .await
    .unwrap()
    .as_bytes()
    .unwrap()
    .to_vec();
    let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
        faults: mdm_labserver::Faults {
            rate: Some(75_000),
            latency_ms: Some(200),
            ..Default::default()
        },
        files: Some(web.clone()),
        ..Default::default()
    })
    .await
    .unwrap();
    let seed = format!("http://{}/files/", lab.addr());
    let torrent = mdm_torrent::webseed::with_web_seeds(&torrent, &[seed]).expect("url-list");
    let baseline = Tuning {
        cache: false,
        prefetch: false,
        adaptive: false,
        server: server::Tuning { one_reader: false },
    };
    let mut results = Vec::new();
    for (n, (label, order, tuning)) in [
        ("before", mdm_torrent::PieceOrder::RarestFirst, baseline),
        (
            "after",
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: true,
            },
            Tuning::default(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let run_dir = dir.path().join(label);
        let t = Torrents::start(Config {
            dht: false,
            upnp: false,
            lsd: false,
            offline: true,
            ..Config::new(run_dir.join("state"))
        })
        .await
        .unwrap();
        let hash = t
            .add(&torrent, &run_dir.join("got"), None, Vec::new(), false)
            .await
            .unwrap();
        t.set_order(&hash, order).unwrap();
        for _ in 0..600 {
            if t.seen_files(&hash).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let t = Arc::new(t);
        let plan = plan_for(9700 + n as u64, &t, &hash, None);
        assert_eq!(plan.entries.len(), 2);
        let started = Instant::now();
        let (path, _o, task) = run_tuned(plan, &player, &run_dir.join("data"), tuning);
        let mut p = Probe::connect(&path).await;
        p.until(label, "time-pos", Duration::from_secs(300), |v| {
            v.as_f64().is_some()
        })
        .await;
        let first_frame = started.elapsed();
        let seek_at = Instant::now();
        p.send(&[json!("seek"), json!(90), json!("absolute")]).await;
        p.until(label, "time-pos", Duration::from_secs(300), at_least(90.0))
            .await;
        let seek = seek_at.elapsed();
        // 30 s of playing: its stalls.
        let (mut stalls, mut stalled, mut since) = (0u32, Duration::ZERO, None::<Instant>);
        let watch = Instant::now();
        while watch.elapsed() < Duration::from_secs(30) {
            let paused = p.get("paused-for-cache").await == Some(json!(true));
            match (paused, since) {
                (true, None) => {
                    stalls += 1;
                    since = Some(Instant::now());
                }
                (false, Some(s)) => {
                    stalled += s.elapsed();
                    since = None;
                }
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        if let Some(s) = since {
            stalled += s.elapsed();
        }
        let next_at = Instant::now();
        p.send(&[json!("playlist-next")]).await;
        p.until(label, "playlist-pos", Duration::from_secs(60), |v| {
            *v == json!(1)
        })
        .await;
        p.until(label, "time-pos", Duration::from_secs(300), |v| {
            v.as_f64().is_some()
        })
        .await;
        let next = next_at.elapsed();
        p.send(&[json!("quit")]).await;
        let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
        drop(p);
        t.stop().await;
        let s = Speed {
            first_frame,
            seek,
            stalls,
            stalled,
            next,
        };
        println!("{label}: {s:?}");
        results.push((label, s));
    }
    println!("speed on a slow web seed (75 KB/s an answer, 200 ms each; video 1.2 Mbit/s):");
    println!("  run     first frame  seek to 75%  stalls (30 s)  next episode");
    for (label, s) in &results {
        println!(
            "  {label:<7} {:>9.1} s  {:>9.1} s  {:>3} ({:>5.1} s)  {:>9.1} s",
            s.first_frame.as_secs_f64(),
            s.seek.as_secs_f64(),
            s.stalls,
            s.stalled.as_secs_f64(),
            s.next.as_secs_f64()
        );
    }
    let (before, after) = (&results[0].1, &results[1].1);
    assert!(
        after.first_frame <= before.first_frame + Duration::from_secs(2),
        "{before:?} {after:?}"
    );
}
