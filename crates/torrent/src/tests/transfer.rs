//! Torrents between sessions: the chosen file, rechecks, pauses during checks, restarts.

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seed_to_a_second_session_with_only_the_chosen_file() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    let a: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let b: Vec<u8> = (0..120_000u32).map(|i| (i % 13) as u8).collect();
    std::fs::write(src.join("a.bin"), &a).unwrap();
    std::fs::write(src.join("b.bin"), &b).unwrap();
    let torrent = make_torrent(&src).await;

    // The seeder: its files are already there.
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
    assert_eq!(meta.name, "set");
    assert_eq!(meta.total(), 420_000);
    let names: Vec<String> = meta
        .files
        .iter()
        .map(|f| f.path.to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().any(|n| n.ends_with("a.bin")), "{names:?}");
    let hash = seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    assert_eq!(hash, meta.info_hash);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while seeder.stats(&hash).unwrap().phase != Phase::Finished {
        assert!(std::time::Instant::now() < deadline, "seeder never checked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(seeder.pieces(&hash).iter().all(|p| *p));
    let addr = seeder.listen_addr().expect("seeder listens");

    // The leecher wants only b.bin.
    let only_b = meta
        .files
        .iter()
        .position(|f| f.path.ends_with("b.bin"))
        .unwrap();
    let leecher = Torrents::start(offline(&tmp.path().join("s2")))
        .await
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    assert!(out.ends_with("set"), "several files: their own folder");
    let h2 = leecher
        .add(&torrent, &out, Some(vec![only_b]), vec![addr], false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let s = leecher.stats(&h2).unwrap();
        if s.phase == Phase::Finished {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "no transfer: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let got = std::fs::read(out.join(&meta.files[only_b].path)).unwrap();
    assert_eq!(got, b);
    assert!(
        leecher.trackers(&h2).is_empty(),
        "a torrent without trackers"
    );

    leecher.pause(&h2).await.unwrap();
    assert_eq!(leecher.stats(&h2).unwrap().phase, Phase::Paused);
    leecher.remove(&h2, false).await.unwrap();
    assert!(!leecher.has(&h2));
    assert!(
        out.join(&meta.files[only_b].path).exists(),
        "files stay unless asked"
    );
    seeder.stop().await;
    leecher.stop().await;
}

/// The app's Recheck of a finished torrent that left the session: added again paused, it
/// checks every piece and ends Paused and whole. Also after a restart of the session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn recheck_of_a_released_torrent_checks_it_all() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("big.bin"), vec![9u8; 512 * 1024 * 1024]).unwrap();
    let torrent = make_torrent(&src).await;
    let state = tmp.path().join("session");
    let wait = |t: &Torrents, hash: &str, what: &str| {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        let mut last = None;
        loop {
            let st = t.stats(hash).unwrap();
            if st.phase == Phase::Paused && st.done == st.total {
                return;
            }
            if last.as_ref() != Some(&(st.phase, st.done)) {
                eprintln!("{what}: {:?} {} / {}", st.phase, st.done, st.total);
                last = Some((st.phase, st.done));
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{what}: stuck at {st:?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let s1 = Torrents::start(offline(&state)).await.unwrap();
    let hash = s1
        .add(&torrent, &src, None, Vec::new(), true)
        .await
        .unwrap();
    wait(&s1, &hash, "first check");
    // Released when finished, then Recheck adds it again paused.
    s1.remove(&hash, false).await.unwrap();
    s1.add(&torrent, &src, None, Vec::new(), true)
        .await
        .unwrap();
    wait(&s1, &hash, "recheck after release");
    // Recheck while it is in the session (readd).
    s1.readd(&hash, &torrent, true).await.unwrap();
    wait(&s1, &hash, "recheck in session");
    s1.stop().await;
    // A new session restores it (session.json); the app removes it, then Recheck adds it.
    let s2 = Torrents::start(offline(&state)).await.unwrap();
    for h in s2.hashes() {
        s2.remove(&h, false).await.unwrap();
    }
    s2.add(&torrent, &src, None, Vec::new(), true)
        .await
        .unwrap();
    wait(&s2, &hash, "recheck after restart");
    s2.stop().await;
}

/// Paused while it checks its files, a torrent finishes the check and is then paused:
/// librqbit's own pause stopped the check and left it Initializing for good, which the app
/// showed as "Checking 17%" forever.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_during_the_check_lets_it_finish() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("big.bin"), vec![7u8; 256 * 1024 * 1024]).unwrap();
    let torrent = make_torrent(&src).await;
    let session = Torrents::start(offline(&tmp.path().join("session")))
        .await
        .unwrap();
    let hash = session
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    session.pause(&hash).await.unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let st = session.stats(&hash).unwrap();
        if st.phase == Phase::Paused && st.done == st.total {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the check never finished: {st:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    session.stop().await;
}

/// A Start clicked during the check takes back the pause clicked before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn starting_during_the_check_takes_the_pause_back() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("big.bin"), vec![5u8; 256 * 1024 * 1024]).unwrap();
    let torrent = make_torrent(&src).await;
    let session = Torrents::start(offline(&tmp.path().join("session")))
        .await
        .unwrap();
    let hash = session
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    session.pause(&hash).await.unwrap();
    session.resume(&hash).await.unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let st = session.stats(&hash).unwrap();
        if st.phase == Phase::Finished {
            break;
        }
        assert!(st.phase != Phase::Paused, "the Start was lost: {st:?}");
        assert!(
            std::time::Instant::now() < deadline,
            "never finished: {st:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // And it stays started.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(session.stats(&hash).unwrap().phase, Phase::Finished);
    session.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_finished_torrent_releases_file_while_session_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("data.bin"), vec![42u8; 64 * 1024]).unwrap();
    let torrent = make_torrent(&src).await;
    let session = Torrents::start(offline(&tmp.path().join("session")))
        .await
        .unwrap();
    let hash = session
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while session.stats(&hash).unwrap().phase != Phase::Finished {
        assert!(
            std::time::Instant::now() < deadline,
            "torrent never finished"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    session.remove(&hash, false).await.unwrap();
    let original = src.join("data.bin");
    let moved = src.join("released.bin");
    std::fs::rename(&original, &moved).unwrap();
    assert!(moved.is_file());
    assert!(session.listen_addr().is_some(), "session remains running");
    session.stop().await;
}

/// #39, more torrent actions: adding again with trackers added keeps the pieces and the
/// torrent's state; Recheck reads every piece again (a damaged one is found); a paused
/// torrent stays paused; Reannounce leaves it as it was; the magnet link has its trackers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn readd_keeps_or_rechecks_the_pieces() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    let a: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let b: Vec<u8> = (0..120_000u32).map(|i| (i % 13) as u8).collect();
    std::fs::write(src.join("a.bin"), &a).unwrap();
    std::fs::write(src.join("b.bin"), &b).unwrap();
    let torrent = make_torrent(&src).await;
    let t = Torrents::start(offline(&tmp.path().join("s")))
        .await
        .unwrap();
    let hash = t
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    let settled = |want: Phase| {
        let t = &t;
        let hash = hash.clone();
        async move {
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            loop {
                let s = t.stats(&hash).unwrap();
                if s.phase == want {
                    return s;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "never {want:?}: {s:?}"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    assert_eq!(settled(Phase::Finished).await.done, 420_000);
    t.set_torrent_limits(&hash, None, Some(64 * 1024)).unwrap();

    // Trackers added: the same torrent, finished, its own limit kept, the trackers listed.
    let tracker = "http://tracker.example/announce".to_owned();
    let more = trackers::add(&torrent, std::slice::from_ref(&tracker)).unwrap();
    t.readd(&hash, &more, false).await.unwrap();
    assert_eq!(settled(Phase::Finished).await.done, 420_000);
    assert_eq!(t.trackers(&hash), std::slice::from_ref(&tracker));
    assert_eq!(t.torrent_limits(&hash), Some((None, Some(64 * 1024))));
    t.reannounce(&hash).await.unwrap();
    assert_eq!(settled(Phase::Finished).await.done, 420_000);

    // The piece map on disk behind the session (librqbit writes it on a task of its own, a
    // moment later: read just after a recheck, it lacked pieces the check had found). Added
    // again, it keeps the pieces the session has, not the file's.
    let map = tmp
        .path()
        .join("s")
        .join("session")
        .join(format!("{}.bitv", hash.to_ascii_lowercase()));
    let len = std::fs::metadata(&map).expect("the piece map").len() as usize;
    std::fs::write(&map, vec![0u8; len]).unwrap();
    t.readd(&hash, &more, false).await.unwrap();
    assert_eq!(settled(Phase::Finished).await.done, 420_000);

    // A piece damaged on disk: Recheck finds it (and fetches nothing offline).
    let mut damaged = a.clone();
    damaged[100_000..100_100].fill(0xff);
    std::fs::write(src.join("a.bin"), &damaged).unwrap();
    t.pause(&hash).await.unwrap();
    t.readd(&hash, &more, true).await.unwrap();
    let s = settled(Phase::Paused).await;
    assert!(s.done < 420_000, "the damaged piece is missing: {s:?}");
    assert!(s.done >= 420_000 - 2 * 16 * 1024, "only it: {s:?}");
    assert!(!t.pieces(&hash).iter().all(|p| *p));
    // Paused stays paused; Reannounce doesn't start it.
    t.reannounce(&hash).await.unwrap();
    assert_eq!(t.stats(&hash).unwrap().phase, Phase::Paused);

    let link = magnet_link(&more).unwrap();
    assert_eq!(
        link,
        format!("magnet:?xt=urn:btih:{hash}&dn=set&tr=http%3A%2F%2Ftracker.example%2Fannounce")
    );
    assert_eq!(magnet_link(b"junk"), None);
    t.stop().await;
}

/// #39: two torrents added at the same moment are both in the session. (librqbit gave both
/// the id 0 and answered the second with the first's handle: it was never added.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_torrents_added_at_once_are_both_there() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(offline(&tmp.path().join("state")))
        .await
        .unwrap();
    let (a, b) = (torrent_naming("a.bin"), torrent_naming("b.bin"));
    let (oa, ob) = (tmp.path().join("out-a"), tmp.path().join("out-b"));
    let (ha, hb) = tokio::join!(
        t.add(&a, &oa, None, Vec::new(), true),
        t.add(&b, &ob, None, Vec::new(), true),
    );
    let (ha, hb) = (ha.unwrap(), hb.unwrap());
    assert_ne!(ha, hb);
    assert!(t.has(&ha) && t.has(&hb), "both in the session");
    let mut all = t.hashes();
    all.sort();
    let mut want = vec![ha, hb];
    want.sort();
    assert_eq!(all, want);
    t.stop().await;
}

/// A torrent of many files with names in other scripts (German, Russian, Japanese, Arabic,
/// an emoji): it pauses midway, picks up again in a new session (DDM restarted) from what
/// it had, arrives whole under the same names, and removing it with its files deletes them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_files_with_any_names_pause_restart_finish_and_go() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    let names = ["Grüße", "Привет", "日本語のファイル", "ملف عربي", "🎬 Film"];
    let mut files = Vec::new();
    for i in 0..200usize {
        let dir = src.join(names[i % names.len()]);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{} {i:03}.bin", names[(i + 1) % names.len()]));
        let data: Vec<u8> = (0..3000usize).map(|k| ((k * 7 + i) % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        files.push((path.strip_prefix(&src).unwrap().to_owned(), data));
    }
    let torrent = make_torrent(&src).await;
    let seeder = Torrents::start(offline(&tmp.path().join("s1")))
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
    // The leecher finds the seeder through a DHT node (in both of its sessions: peers
    // given when a torrent is added aren't saved with it).
    let node = dht_node_with(seeder.listen_addr().expect("seeder listens"), Vec::new()).await;
    let leecher_cfg = Config {
        dht: true,
        dht_bootstrap: Some(vec![node.to_string()]),
        ..offline(&tmp.path().join("s2"))
    };
    let meta = Torrents::start(leecher_cfg.clone())
        .await
        .unwrap()
        .metadata(&Source::File(torrent.clone()), Duration::from_secs(5), None)
        .await
        .unwrap();
    assert_eq!(meta.files.iter().filter(|f| !f.padding).count(), 200);
    let out = meta.folder_in(&tmp.path().join("got"));

    let leecher = Torrents::start(leecher_cfg.clone()).await.unwrap();
    // Slow, so it is paused midway.
    leecher.set_download_limit(Some(MIN_RATE * 2));
    let h = leecher
        .add(&torrent, &out, None, Vec::new(), false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while leecher.stats(&h).unwrap().done < 100_000 {
        assert!(std::time::Instant::now() < deadline, "no transfer");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    leecher.pause(&h).await.unwrap();
    let had = leecher.stats(&h).unwrap().done;
    assert!(had < 600_000, "paused midway: {had}");
    leecher.stop().await;

    // DDM again: the torrent is there, paused, with what it had; started, it finishes.
    let leecher = Torrents::start(leecher_cfg).await.unwrap();
    assert!(leecher.has(&h), "kept for the next session");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let s = leecher.stats(&h).unwrap();
        if s.phase == Phase::Paused {
            assert!(
                s.done >= had - 16 * 1024,
                "kept what it had: {} of {had}",
                s.done
            );
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never checked: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    leecher.resume(&h).await.unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    loop {
        let s = leecher.stats(&h).unwrap();
        if s.phase == Phase::Finished {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "never finished: {s:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for (path, data) in &files {
        let got = std::fs::read(out.join(path)).unwrap_or_default();
        assert!(got == *data, "{} arrived whole", path.display());
    }
    leecher.remove(&h, true).await.unwrap();
    assert!(!leecher.has(&h));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while files.iter().any(|(p, _)| out.join(p).exists()) {
        assert!(std::time::Instant::now() < deadline, "its files stayed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    seeder.stop().await;
    leecher.stop().await;
}
