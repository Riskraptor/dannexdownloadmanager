//! What the window reads, the piece order and the limits, as the session has them.

use super::*;

/// #693: what the window reads (`seen` and the rest) follows the session without asking
/// librqbit: known from the add on, moving by itself, and changed at once by a pause or a
/// removal made here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_s_numbers_follow_the_session() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.bin"), vec![7u8; 96 * 1024]).unwrap();
    std::fs::write(src.join("b.bin"), vec![9u8; 32 * 1024]).unwrap();
    let torrent = make_torrent(&src).await;
    let session = Torrents::start(offline(&tmp.path().join("session")))
        .await
        .unwrap();
    let hash = session
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    assert!(session.seen(&hash).is_some(), "known as soon as added");
    assert!(
        session.seen(&hash.to_ascii_uppercase()).is_some(),
        "by its hash in either case"
    );
    assert!(
        session
            .set_torrent_limits(&hash, Some(1 << 20), None)
            .is_ok(),
        "its limits can be set at once"
    );
    assert_eq!(session.torrent_limits(&hash), Some((Some(1 << 20), None)));
    assert_eq!(session.seen_files(&hash), session.files(&hash));
    // Checked and finished by the watch's own readings.
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while session.seen(&hash).unwrap().phase != Phase::Finished {
        assert!(std::time::Instant::now() < deadline, "never seen finished");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let st = session.seen(&hash).unwrap();
    assert_eq!((st.done, st.total), (128 * 1024, 128 * 1024));
    // Per file, in the torrent's order (the folder's listing order, which differs by system).
    let sizes: Vec<u64> = session
        .seen_files(&hash)
        .unwrap()
        .0
        .iter()
        .map(|f| f.size)
        .collect();
    assert_eq!(st.file_done, sizes);
    // Its details come with the next reading once asked for.
    session.seen_swarm(&hash);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let swarm = loop {
        let s = session.seen_swarm(&hash);
        if !s.pieces.is_empty() {
            break s;
        }
        assert!(std::time::Instant::now() < deadline, "details never read");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(swarm.pieces, session.pieces(&hash));
    assert_eq!(swarm.trackers, session.trackers(&hash));
    // A pause and a removal show at once, not at the next reading.
    session.pause(&hash).await.unwrap();
    assert_eq!(session.seen(&hash).unwrap().phase, Phase::Paused);
    session.remove(&hash).await.unwrap();
    assert!(session.seen(&hash).is_none());
    tokio::time::sleep(watch::EVERY * 3).await;
    assert!(session.seen(&hash).is_none(), "still gone after readings");
    session.stop().await;
}

/// #39: a torrent's piece order is librqbit's in-order one until set; set, it is kept when
/// the torrent is added again (Add trackers, Recheck).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_piece_order_is_set_and_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(offline(&tmp.path().join("state")))
        .await
        .unwrap();
    let bytes = torrent_naming("fine.bin");
    let hash = t
        .add(&bytes, &tmp.path().join("out"), None, Vec::new(), true)
        .await
        .unwrap();
    assert_eq!(t.order(&hash), Some(PieceOrder::default()));
    t.set_order(&hash, PieceOrder::RarestFirst).unwrap();
    assert_eq!(t.order(&hash), Some(PieceOrder::RarestFirst));
    // The files downloaded before the others too.
    assert_eq!(t.first(&hash), Some(Vec::new()));
    t.set_first(&hash, &[0]).unwrap();
    assert_eq!(t.first(&hash), Some(vec![0]));
    t.readd(&hash, &bytes, false).await.unwrap();
    assert_eq!(t.order(&hash), Some(PieceOrder::RarestFirst), "kept");
    assert_eq!(t.first(&hash), Some(vec![0]), "kept");
    t.set_first(&hash, &[]).unwrap();
    assert_eq!(t.first(&hash), Some(Vec::new()));
    assert!(
        t.set_order(&"0".repeat(40), PieceOrder::RarestFirst)
            .is_err()
    );
    t.stop().await;
}

/// #39: what a seeder sends is held back by the session's upload limit, then by its
/// torrent's own one; the seeder counts what it sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn upload_limits_hold_the_seeder_back() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("up");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..1_048_576u32).map(|i| (i % 239) as u8).collect();
    std::fs::write(src.join("data.bin"), &data).unwrap();
    let torrent = make_torrent(&src).await;
    let seeder = Torrents::start(offline(&tmp.path().join("s1")))
        .await
        .unwrap();
    let meta = seeder
        .metadata(
            &Source::File(torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let hash = seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while seeder.stats(&hash).unwrap().phase != Phase::Finished {
        assert!(std::time::Instant::now() < deadline, "seeder never checked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let addr = seeder.listen_addr().expect("seeder listens");

    // 1 MiB at 256 KiB/s: about 3 s after the first second's burst; unlimited, well under 1.
    for (n, by_torrent) in [(1, false), (2, true)] {
        if by_torrent {
            seeder.set_upload_limit(None);
            seeder
                .set_torrent_limits(&hash, None, Some(256 * 1024))
                .unwrap();
        } else {
            seeder.set_upload_limit(Some(256 * 1024));
            assert_eq!(seeder.upload_limit(), Some(256 * 1024));
        }
        let leecher = Torrents::start(offline(&tmp.path().join(format!("l{n}"))))
            .await
            .unwrap();
        let out = meta.folder_in(&tmp.path().join(format!("got{n}")));
        let t = std::time::Instant::now();
        let h2 = leecher
            .add(&torrent, &out, None, vec![addr], false)
            .await
            .unwrap();
        let deadline = t + Duration::from_secs(40);
        while leecher.stats(&h2).unwrap().phase != Phase::Finished {
            assert!(std::time::Instant::now() < deadline, "no transfer ({n})");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let secs = t.elapsed().as_secs_f64();
        assert!(
            secs >= 2.0,
            "1 MiB under a 256 KiB/s upload limit ({}) took {secs:.2}s",
            if by_torrent {
                "the torrent's"
            } else {
                "the session's"
            }
        );
        leecher.stop().await;
    }
    assert!(
        seeder.stats(&hash).unwrap().uploaded >= 2 * data.len() as u64,
        "the seeder counts what it sent"
    );
    seeder.stop().await;
}

/// #39: a torrent's own limit holds it back, the session's stays as it was, and the bytes
/// it fetched are counted (the app leaves file downloads the global cap's rest by them).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrents_own_limit_holds_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("one");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..1_048_576u32).map(|i| (i % 241) as u8).collect();
    std::fs::write(src.join("data.bin"), &data).unwrap();
    let torrent = make_torrent(&src).await;

    let seeder = Torrents::start(offline(&tmp.path().join("s1")))
        .await
        .unwrap();
    let meta = seeder
        .metadata(
            &Source::File(torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let hash = seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while seeder.stats(&hash).unwrap().phase != Phase::Finished {
        assert!(std::time::Instant::now() < deadline, "seeder never checked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let addr = seeder.listen_addr().expect("seeder listens");

    let leecher = Torrents::start(offline(&tmp.path().join("s2")))
        .await
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    let h2 = leecher
        .add(&torrent, &out, None, vec![addr], true)
        .await
        .unwrap();
    assert_eq!(leecher.torrent_limits(&h2), Some((None, None)));
    // 1 MiB at 256 KiB/s: about 3 s after the first second's burst.
    leecher
        .set_torrent_limits(&h2, Some(256 * 1024), None)
        .unwrap();
    assert_eq!(leecher.torrent_limits(&h2), Some((Some(256 * 1024), None)));
    leecher.set_torrent_limits(&h2, Some(1), None).unwrap();
    assert_eq!(
        leecher.torrent_limits(&h2),
        Some((Some(MIN_RATE), None)),
        "never under one block a second"
    );
    leecher
        .set_torrent_limits(&h2, Some(256 * 1024), None)
        .unwrap();
    assert_eq!(leecher.download_limit(), None, "the session's untouched");
    assert!(matches!(
        leecher.set_torrent_limits(&"0".repeat(40), None, None),
        Err(TorrentError::Unknown)
    ));

    let t = std::time::Instant::now();
    leecher.resume(&h2).await.unwrap();
    let deadline = t + Duration::from_secs(40);
    let fetched = loop {
        let s = leecher.stats(&h2).unwrap();
        if s.phase == Phase::Finished {
            break s.fetched;
        }
        assert!(std::time::Instant::now() < deadline, "no transfer: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let secs = t.elapsed().as_secs_f64();
    assert!(secs >= 2.0, "1 MiB at 256 KiB/s took {secs:.2}s");
    assert!(fetched >= data.len() as u64, "fetched {fetched}");
    let got = std::fs::read(out.join(&meta.files[0].path)).unwrap();
    assert!(got == data, "the file arrived whole");
    seeder.stop().await;
    leecher.stop().await;
}

/// A peer's speeds are told from how its counts grow between readings: nothing at the first
/// reading, then its bytes over the time since, smoothed; a connection made again starts over,
/// and a peer gone is forgotten.
#[test]
fn a_peers_speeds_follow_its_counts() {
    let rates = PeerRates::default();
    let peer = |fetched: u64, uploaded: u64| Peer {
        addr: "203.0.113.5:6881".into(),
        client: None,
        fetched,
        uploaded,
        kind: Some("tcp".into()),
        down_speed: 0.0,
        up_speed: 0.0,
    };
    let t0 = std::time::Instant::now();
    let mut now = vec![peer(1_000, 0)];
    rates.speeds("h", &mut now, t0);
    assert_eq!((now[0].down_speed, now[0].up_speed), (0.0, 0.0));
    // A reading too soon after changes nothing yet.
    let mut soon = vec![peer(2_000, 0)];
    rates.speeds("h", &mut soon, t0 + Duration::from_millis(200));
    assert_eq!(soon[0].down_speed, 0.0);
    // 1 s later: 100,000 bytes in, 10,000 out; half of that at once (smoothed from 0).
    let mut later = vec![peer(101_000, 10_000)];
    rates.speeds("h", &mut later, t0 + Duration::from_secs(1));
    assert_eq!(later[0].down_speed, 50_000.0);
    assert_eq!(later[0].up_speed, 5_000.0);
    let mut steady = vec![peer(201_000, 20_000)];
    rates.speeds("h", &mut steady, t0 + Duration::from_secs(2));
    assert_eq!(steady[0].down_speed, 75_000.0);
    // Connected again: its counts start at 0, and so does its speed.
    let mut again = vec![peer(500, 0)];
    rates.speeds("h", &mut again, t0 + Duration::from_secs(3));
    assert_eq!(again[0].down_speed, 0.0);
    // Gone: forgotten (a new peer at that address starts from nothing).
    rates.speeds("h", &mut [], t0 + Duration::from_secs(4));
    let mut back = vec![peer(900_000, 0)];
    rates.speeds("h", &mut back, t0 + Duration::from_secs(5));
    assert_eq!(back[0].down_speed, 0.0);
}
