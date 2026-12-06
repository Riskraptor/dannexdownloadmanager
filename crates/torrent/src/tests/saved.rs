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

/// #40: a name the system can't write safely refuses the torrent, listed or added, and
/// nothing is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unsafe_names_refuse_the_torrent() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(offline(&tmp.path().join("state")))
        .await
        .unwrap();
    let out = tmp.path().join("out");
    let bad = if cfg!(windows) {
        ["Q:mdm-test.bin", "x.bin:hidden", "NUL.txt"].as_slice()
    } else {
        ["tab\there.bin"].as_slice()
    };
    for name in bad {
        let bytes = torrent_naming(name);
        let listed = t
            .metadata(&Source::File(bytes.clone()), Duration::from_secs(5), None)
            .await;
        assert!(
            matches!(listed, Err(TorrentError::UnsafeName(ref u)) if u.path == format!("folder/{name}")),
            "{name}: {listed:?}"
        );
        let added = t.add(&bytes, &out, None, Vec::new(), false).await;
        assert!(
            matches!(added, Err(TorrentError::UnsafeName(_))),
            "{name}: {added:?}"
        );
    }
    assert!(!out.exists(), "nothing was written");
    // A plain name still lists.
    let fine = t
        .metadata(
            &Source::File(torrent_naming("fine.bin")),
            Duration::from_secs(5),
            None,
        )
        .await
        .unwrap();
    assert_eq!(fine.files.len(), 1);
    t.stop().await;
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
    // Names librqbit itself would write (inside `out`), so the check is what refuses them.
    let bad = torrent_naming(if cfg!(windows) {
        "x.bin:hidden"
    } else {
        "tab\there.bin"
    });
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
