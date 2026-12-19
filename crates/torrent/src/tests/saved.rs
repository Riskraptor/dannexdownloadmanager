//! Torrents read and kept: streams, refused names, saved torrents checked, trackers dropped.

use super::*;

#[tokio::test]
async fn torrent_file_can_be_read_and_seeked_as_a_stream() {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};

    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..80_000u32).map(|i| (i % 239) as u8).collect();
    std::fs::write(src.join("clip.mp4"), &data).unwrap();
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
            "torrent check timed out"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let mut stream = session.stream(&hash, 0).await.unwrap();
    assert_eq!(
        stream.seek(std::io::SeekFrom::End(0)).await.unwrap(),
        data.len() as u64
    );
    stream.seek(std::io::SeekFrom::Start(32_000)).await.unwrap();
    let mut range = vec![0; 4096];
    stream.read_exact(&mut range).await.unwrap();
    assert_eq!(range, data[32_000..36_096]);
    session.stop().await;
}

/// A name a disk can't hold as it is no longer refuses the torrent: it is
/// listed, and added, under a plain name for this system. Two names that become one are numbered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn names_a_disk_cant_hold_are_made_plain() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(offline(&tmp.path().join("state")))
        .await
        .unwrap();
    let mut cases = vec![
        ("a\\b.bin", "a_b.bin"),
        ("x/y.bin", "x_y.bin"),
        ("tab\there.bin", "tab_here.bin"),
    ];
    if cfg!(windows) {
        cases.extend([
            ("Q:ddm-test.bin", "Q_ddm-test.bin"),
            ("x.bin:hidden", "x.bin_hidden"),
            ("NUL.txt", "_NUL.txt"),
            ("trailing. ", "trailing"),
        ]);
    } else {
        cases.extend([("Movie: Part 2?.mkv", "Movie: Part 2?.mkv")]);
    }
    for (raw, plain) in cases {
        let bytes = torrent_naming(raw);
        let listed = t
            .metadata(&Source::File(bytes.clone()), Duration::from_secs(5), None)
            .await
            .unwrap_or_else(|e| panic!("{raw:?}: {e:?}"));
        assert_eq!(
            listed.files[0].path,
            Path::new("folder").join(plain),
            "{raw:?}"
        );
        assert_eq!(
            files_from_bytes(&bytes).unwrap()[0].path,
            Path::new("folder").join(plain)
        );
    }
    // `a/b.bin` and `a_b.bin` would be one file, and `README` is `readme` on Windows and macOS:
    // each gets its own name, and both are downloaded.
    let mut twins = b"d4:infod5:filesl".to_vec();
    for name in ["a/b.bin", "a_b.bin", "README", "readme"] {
        twins.extend(format!("d6:lengthi5e4:pathl{}:{name}ee", name.len()).bytes());
    }
    twins.extend(b"e4:name4:test12:piece lengthi16384e6:pieces20:");
    twins.extend([0u8; 20]);
    twins.extend(b"ee");
    let listed = t
        .metadata(&Source::File(twins.clone()), Duration::from_secs(5), None)
        .await
        .unwrap();
    let names: Vec<_> = listed.files.iter().map(|f| f.path.clone()).collect();
    let last = if cfg!(any(windows, target_os = "macos")) {
        "readme (2)"
    } else {
        "readme"
    };
    let want: Vec<PathBuf> = ["a_b.bin", "a_b (2).bin", "README", last]
        .iter()
        .map(PathBuf::from)
        .collect();
    assert_eq!(names, want);
    // A `..` is still refused: never a path out of the folder.
    assert!(
        t.metadata(
            &Source::File(torrent_naming("..")),
            Duration::from_secs(5),
            None
        )
        .await
        .is_err()
    );
    let out = tmp.path().join("out");
    let up = torrent_naming("..");
    assert!(t.add(&up, &out, None, Vec::new(), false).await.is_err());
    assert!(!out.exists(), "nothing was written");
    t.stop().await;
}

/// A torrent whose names hold a separator inside one name (`a\b.mkv`, a folder `x/y`),
/// a control character and, on Windows, a reserved character is downloaded whole from a
/// seeder, under plain names, all inside its folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_with_separators_in_its_names_downloads_under_plain_names() {
    let tmp = tempfile::tempdir().unwrap();
    // The seeder's files are where it looks for them: at the plain names.
    let src = tmp.path().join("seed").join("set");
    let mut files: Vec<(PathBuf, Vec<u8>)> = vec![
        (
            PathBuf::from("a_b.mkv"),
            (0..40_000u32).map(|i| (i % 251) as u8).collect(),
        ),
        (
            ["dir", "x_y", "f.bin"].iter().collect(),
            (0..30_001u32).map(|i| (i % 13) as u8).collect(),
        ),
        (PathBuf::from("tab_x.txt"), b"a tab in its name".to_vec()),
    ];
    if cfg!(windows) {
        files.push((PathBuf::from("What_ Why_.txt"), b"two questions".to_vec()));
    }
    for (path, bytes) in &files {
        let path = src.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    // The names as a tool may write them: the same lengths, so only the names change.
    let mut torrent = make_torrent(&src).await;
    let mut rename = |from: &[u8], to: &[u8]| {
        assert_eq!(from.len(), to.len());
        let at = torrent
            .windows(from.len())
            .position(|w| w == from)
            .expect("name in the torrent");
        torrent[at..at + from.len()].copy_from_slice(to);
    };
    rename(b"7:a_b.mkv", b"7:a\\b.mkv");
    rename(b"3:x_y", b"3:x/y");
    rename(b"9:tab_x.txt", b"9:tab\tx.txt");
    if cfg!(windows) {
        rename(b"14:What_ Why_.txt", b"14:What? Why:.txt");
    }

    let seeder = Torrents::start(offline(&tmp.path().join("s1")))
        .await
        .unwrap();
    let hash = seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    finished(&seeder, &hash, 20).await;
    let addr = seeder.listen_addr().expect("seeder listens");

    let leecher = Torrents::start(offline(&tmp.path().join("s2")))
        .await
        .unwrap();
    let meta = leecher
        .metadata(
            &Source::File(torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let got = tmp.path().join("got");
    let out = meta.folder_in(&got);
    let h2 = leecher
        .add(&torrent, &out, None, vec![addr], false)
        .await
        .unwrap();
    finished(&leecher, &h2, 30).await;
    for (path, bytes) in &files {
        assert_eq!(&std::fs::read(out.join(path)).unwrap(), bytes, "{path:?}");
    }
    // Nothing beside the torrent's own folder, and in it only its files.
    let beside: Vec<_> = std::fs::read_dir(&got).unwrap().collect();
    assert_eq!(beside.len(), 1, "{beside:?}");
    let mut written = Vec::new();
    let mut dirs = vec![out.clone()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                written.push(p.strip_prefix(&out).unwrap().to_owned());
            }
        }
    }
    written.sort();
    let mut want: Vec<PathBuf> = files.iter().map(|(p, _)| p.clone()).collect();
    want.sort();
    assert_eq!(written, want);
    leecher.stop().await;
    seeder.stop().await;
}

/// #40: the torrents librqbit saved go through the name check when the session starts again;
/// one saved without its .torrent is taken out too (the app adds it again from its own copy).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn saved_torrents_are_checked_at_start() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let out = tmp.path().join("out");
    let t = Torrents::start(offline(&state)).await.unwrap();
    let good = t
        .add(&torrent_naming("fine.bin"), &out, None, Vec::new(), true)
        .await
        .unwrap();
    t.stop().await;

    // Beside it, as librqbit saves them: an unsafe torrent, and one without its .torrent.
    let dir = state.join("session");
    let db = dir.join("session.json");
    let mut doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&db).unwrap()).unwrap();
    let saved = doc["torrents"].as_object_mut().unwrap();
    let entry = saved.values().next().unwrap().clone();
    assert_eq!(entry["info_hash"], good.as_str(), "librqbit's format");
    // A path out of the folder.
    let bad = torrent_naming("..");
    let bad_hash = librqbit::torrent_from_bytes(&bad)
        .unwrap()
        .info_hash
        .as_string();
    std::fs::write(dir.join(format!("{bad_hash}.torrent")), &bad).unwrap();
    let lost = "ab".repeat(20);
    for (n, hash) in [(1000, &bad_hash), (1001, &lost)] {
        let mut e = entry.clone();
        e["info_hash"] = hash.as_str().into();
        saved.insert(n.to_string(), e);
    }
    std::fs::write(&db, serde_json::to_string(&doc).unwrap()).unwrap();

    // A magnet can't resolve offline: without the check this start would wait for ever.
    let t = tokio::time::timeout(Duration::from_secs(30), Torrents::start(offline(&state)))
        .await
        .expect("the session started")
        .unwrap();
    assert!(t.has(&good), "the safe one is kept");
    assert!(!t.has(&bad_hash), "the unsafe one is taken out");
    assert!(!t.has(&lost), "the one without its .torrent is taken out");
    assert!(!dir.join(format!("{bad_hash}.torrent")).exists());
    t.stop().await;
}

#[test]
fn torrent_files_are_read_up_to_their_cap() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.torrent");
    std::fs::write(&small, torrent_naming("a.bin")).unwrap();
    assert_eq!(read_file(&small).unwrap(), torrent_naming("a.bin"));
    let big = dir.path().join("big.torrent");
    std::fs::write(&big, vec![b'x'; MAX_TORRENT_FILE as usize + 1]).unwrap();
    assert_eq!(
        read_file(&big).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    assert!(read_file(&dir.path().join("none.torrent")).is_err());
}

#[test]
fn kept_torrents_lose_the_trackers_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let plain = torrent_naming("fine.bin");
    let hash = librqbit::torrent_from_bytes(&plain)
        .unwrap()
        .info_hash
        .as_string();
    let local = "http://127.0.0.1:9/announce";
    let mut with_tracker = format!("d8:announce{}:{local}", local.len()).into_bytes();
    with_tracker.extend(&plain[1..]);
    assert_eq!(
        librqbit::torrent_from_bytes(&with_tracker)
            .unwrap()
            .info_hash
            .as_string(),
        hash
    );
    std::fs::write(dir.path().join(format!("{hash}.torrent")), &with_tracker).unwrap();
    let doc = serde_json::json!({ "torrents": { "0": {
        "info_hash": hash,
        "trackers": ["udp://t.example:1337/a", local, "https://t.example/a"],
        "output_folder": "x", "only_files": [0], "is_paused": true,
    }}});
    std::fs::write(dir.path().join("session.json"), doc.to_string()).unwrap();
    let parking = parking::Registry::new(dir.path().join("parts"));
    prepare_saved(
        dir.path(),
        true,
        &parking,
        &url::Url::parse(crate::archive::ARCHIVE).unwrap(),
    );
    // Its storage will open the files chosen, in its folder (`parking`).
    let wanted = parking.wanted(&hash).expect("told to parking");
    assert_eq!(
        (wanted.files, wanted.folder),
        (Some(vec![0]), PathBuf::from("x"))
    );
    let back: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("session.json")).unwrap())
            .unwrap();
    assert_eq!(
        back["torrents"]["0"]["trackers"],
        serde_json::json!(["https://t.example/a"])
    );
    let rewritten = std::fs::read(dir.path().join(format!("{hash}.torrent"))).unwrap();
    assert_eq!(
        rewritten, plain,
        "the announce key is gone, the rest byte for byte"
    );
    assert!(check_bytes(&rewritten).is_ok());
}

/// A saved list librqbit can't read (empty after a crash or a power cut, or garbage)
/// no longer stops every session from starting: it is kept beside, as
/// `session.json.broken-<seconds>`, and the session starts with a new one. The torrent,
/// added again from its .torrent as the app does, finds its pieces on disk; the new list is
/// saved and read back at the next start.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_broken_saved_list_is_set_aside() {
    let mut garbage = b"{\"torrents\":{\"0\":{\"info_hash\":\"ab".to_vec();
    garbage.extend([0u8; 64]);
    for (what, broken) in [
        ("empty", Vec::new()),
        ("garbage", garbage),
        ("no list", b"{}".to_vec()),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let data = tmp.path().join("data").join("set");
        std::fs::create_dir_all(&data).unwrap();
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 241) as u8).collect();
        std::fs::write(data.join("a.bin"), &bytes).unwrap();
        let torrent = make_torrent(&data).await;

        let t = Torrents::start(offline(&state)).await.unwrap();
        let hash = t
            .add(&torrent, &data, None, Vec::new(), false)
            .await
            .unwrap();
        finished(&t, &hash, 30).await;
        t.stop().await;
        let dir = state.join("session");
        let db = dir.join(SESSION_FILE);
        assert!(db.is_file() && dir.join(format!("{hash}.bitv")).is_file());

        std::fs::write(&db, &broken).unwrap();
        let t = Torrents::start(offline(&state))
            .await
            .unwrap_or_else(|e| panic!("{what}: the session starts: {e}"));
        assert!(!t.has(&hash), "{what}: a new list, without it");
        let aside: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("session.json.broken-"))
            })
            .collect();
        assert_eq!(aside.len(), 1, "{what}: kept beside: {aside:?}");
        assert_eq!(
            std::fs::read(&aside[0]).unwrap(),
            broken,
            "{what}: as it was"
        );

        // Added again as the app does: its pieces are found on disk, nothing to fetch.
        let again = t
            .add(&torrent, &data, None, Vec::new(), false)
            .await
            .unwrap();
        assert_eq!(again, hash);
        finished(&t, &hash, 30).await;
        t.stop().await;
        assert_eq!(std::fs::read(data.join("a.bin")).unwrap(), bytes);

        // The new list works: the next start restores the torrent from it.
        let t = Torrents::start(offline(&state)).await.unwrap();
        assert!(t.has(&hash), "{what}: restored from the new list");
        t.stop().await;
    }
}

/// A file replaced through `replace_file` has the new bytes, and no temporary file is left.
#[test]
fn files_are_replaced_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (path, tmp) = (dir.path().join("f.json"), dir.path().join("f.json.tmp"));
    std::fs::write(&path, b"old").unwrap();
    replace_file(&path, &tmp, b"new").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert!(!tmp.exists());
    assert!(session_list_error(b"{\"torrents\":{}}").is_none());
    for broken in [
        &b""[..],
        b"   ",
        b"\0\0\0",
        b"[]",
        b"{\"torrents\":[]}",
        b"{\"torr",
    ] {
        assert!(session_list_error(broken).is_some(), "{broken:?}");
    }
}
