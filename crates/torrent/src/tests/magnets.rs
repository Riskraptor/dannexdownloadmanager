//! Magnet links: their file list from the swarm, chosen from, and a lookup that runs out of time.

use super::*;

#[test]
fn magnets_are_recognised() {
    assert!(matches!(
        Source::magnet("  MAGNET:?xt=urn:btih:abc"),
        Some(Source::Magnet(_))
    ));
    assert!(Source::magnet("https://x/y.torrent").is_none());
    assert!(Source::magnet("magnet").is_none());
}

/// #92: a magnet's file list comes through the DHT after nodes that are gone answered with
/// an ICMP "port unreachable". On Windows that error makes the DHT socket's next receive
/// fail, and librqbit's DHT (9.0.1, in DDM 0.2.4) stopped for the rest of the session on it:
/// a magnet the trackers didn't serve then never resolved. The lookup counts what it got.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_magnet_resolves_through_the_dht_after_unreachable_nodes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.bin"), vec![7u8; 100_000]).unwrap();
    std::fs::write(src.join("b.bin"), vec![9u8; 50_000]).unwrap();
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
    // Nodes that are gone: nothing listens there any more, so each request to one comes
    // back as an ICMP error.
    let gone = (0..7)
        .map(|_| {
            std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
                .unwrap()
                .local_addr()
                .unwrap()
        })
        .collect();
    let node = dht_node_with(seeder.listen_addr().expect("seeder listens"), gone).await;
    let leecher = Torrents::start(Config {
        dht: true,
        dht_bootstrap: Some(vec![node.to_string()]),
        ..offline(&tmp.path().join("s2"))
    })
    .await
    .unwrap();
    // Its bootstrap asks them; their errors come back while nothing else arrives.
    tokio::time::sleep(Duration::from_secs(1)).await;

    let lookup = Lookup::default();
    let t = std::time::Instant::now();
    let meta = leecher
        .metadata(
            &Source::Magnet(format!("magnet:?xt=urn:btih:{hash}")),
            Duration::from_secs(20),
            Some(&lookup),
        )
        .await
        .unwrap();
    let took = t.elapsed();
    assert_eq!(meta.info_hash, hash);
    assert_eq!(meta.total(), 150_000);
    let s = lookup.status();
    assert!(s.dht && s.trackers == 0, "{s:?}");
    assert!(s.from_dht >= 1 && s.peers >= 1 && s.connected >= 1, "{s:?}");
    assert!(s.dht_nodes >= 1, "the node it asked is known: {s:?}");
    // librqbit asks again each second while its DHT knows no node; then it is at once.
    assert!(
        took < Duration::from_secs(10),
        "the file list took {took:?}"
    );
    eprintln!("#92: the file list through the DHT in {took:?}");
    seeder.stop().await;
    leecher.stop().await;
}

/// A magnet link: its file list comes from the swarm (a DHT node names the seeder), one file
/// is chosen from it, and only that file reaches the folder, whole; the sizes are its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_magnets_files_are_chosen_from_its_file_list() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    let sizes = [300_000usize, 120_001, 50_000];
    for (k, len) in sizes.iter().enumerate() {
        let data: Vec<u8> = (0..*len).map(|i| ((i * 13 + k) % 251) as u8).collect();
        std::fs::write(src.join(format!("{k}.bin")), data).unwrap();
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
    let node = dht_node_with(seeder.listen_addr().expect("seeder listens"), Vec::new()).await;
    let leecher = Torrents::start(Config {
        dht: true,
        dht_bootstrap: Some(vec![node.to_string()]),
        ..offline(&tmp.path().join("s2"))
    })
    .await
    .unwrap();
    let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{hash}&dn=set"));
    let meta = leecher
        .metadata(&magnet, Duration::from_secs(20), None)
        .await
        .unwrap();
    let middle = meta
        .files
        .iter()
        .position(|f| f.path.ends_with("1.bin"))
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    let h = leecher
        .add(
            &meta.torrent,
            &out,
            Some(vec![middle]),
            meta.peers.clone(),
            false,
        )
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let s = loop {
        let s = leecher.stats(&h).unwrap();
        if s.phase == Phase::Finished {
            break s;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "never finished: {s:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!((s.done, s.total), (sizes[1] as u64, sizes[1] as u64));
    assert_eq!(
        std::fs::read(out.join("1.bin")).unwrap(),
        std::fs::read(src.join("1.bin")).unwrap()
    );
    assert!(!out.join("0.bin").exists() && !out.join("2.bin").exists());
    seeder.stop().await;
    leecher.stop().await;
}

/// A magnet whose only peer takes the connection and never answers (as one that answers
/// any torrent's handshake and has no file list): the lookup ends at its time with
/// MetadataTimeout, and what it found stays counted for the window to show (#92), also
/// when nobody watches it (DDM's log then says how it went).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lookup_that_runs_out_of_time_says_what_it_found() {
    let tmp = tempfile::tempdir().unwrap();
    let silent = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let peer = silent.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((s, _)) = silent.accept().await {
            held.push(s);
        }
    });
    let node = dht_node_with(peer, Vec::new()).await;
    let t = Torrents::start(Config {
        dht: true,
        dht_bootstrap: Some(vec![node.to_string()]),
        ..offline(tmp.path())
    })
    .await
    .unwrap();
    let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{}", "ab".repeat(20)));
    let lookup = Lookup::default();
    let err = t
        .metadata(&magnet, Duration::from_secs(3), Some(&lookup))
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::MetadataTimeout), "{err:?}");
    let s = lookup.status();
    assert!(s.dht && s.dht_nodes >= 1, "{s:?}");
    assert!(s.from_dht >= 1 && s.peers == 1 && s.connected == 0, "{s:?}");
    // Nobody watching: counted all the same, and the same answer.
    let err = t
        .metadata(&magnet, Duration::from_secs(2), None)
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::MetadataTimeout), "{err:?}");
    t.stop().await;
}

/// A peer on this computer that the DHT names is left alone: like a tracker there, it would let a
/// torrent make DDM connect into the network it sits in. A test's session (`offline`), given the
/// same peer by the same node, does connect to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_on_this_computer_that_the_dht_names_is_not_asked() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let tmp = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let peer = listener.local_addr().unwrap();
    let (named, came) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let counted = came.clone();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((s, _)) = listener.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            held.push(s);
        }
    });
    let node = dht_node_counting(peer, Vec::new(), named.clone()).await;
    let magnet = Source::Magnet(format!("magnet:?xt=urn:btih:{}", "cd".repeat(20)));
    let with = |cfg: Config| Config {
        dht: true,
        dht_bootstrap: Some(vec![node.to_string()]),
        ..cfg
    };

    let test = Torrents::start(with(offline(&tmp.path().join("s1"))))
        .await
        .unwrap();
    let _ = test.metadata(&magnet, Duration::from_secs(5), None).await;
    test.stop().await;
    assert!(came.load(Ordering::SeqCst) > 0, "a test's session asks it");

    // As the app's, held to this computer's own address so that nothing leaves it.
    let app = Torrents::start(with(Config {
        upnp: false,
        lsd: false,
        bind: Some(Bind::Address(Ipv4Addr::LOCALHOST.into())),
        ..Config::new(tmp.path().join("s2"))
    }))
    .await
    .unwrap();
    let (before, asked) = (came.load(Ordering::SeqCst), named.load(Ordering::SeqCst));
    let lookup = Lookup::default();
    let got = app
        .metadata(&magnet, Duration::from_secs(5), Some(&lookup))
        .await;
    let s = lookup.status();
    assert!(got.is_err());
    assert!(
        named.load(Ordering::SeqCst) > asked,
        "the node named the peer to the app's session too: {s:?}"
    );
    assert_eq!(came.load(Ordering::SeqCst), before, "it was asked: {s:?}");
    assert_eq!(s.peers, 0, "{s:?}");
    app.stop().await;
}

#[tokio::test]
async fn junk_is_not_a_torrent() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(Config {
        listen: false,
        ..offline(tmp.path())
    })
    .await
    .unwrap();
    let err = t
        .metadata(
            &Source::File(b"not a torrent".to_vec()),
            Duration::from_secs(5),
            None,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::NotATorrent), "{err}");
}
