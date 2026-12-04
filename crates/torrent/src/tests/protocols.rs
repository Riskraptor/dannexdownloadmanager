//! What DDM adds to librqbit's protocols, proved between sessions on loopback: uTP (BEP 29)
//! alone, a magnet link's own peers (`x.pe`) and web seeds (`ws`), BitTorrent v2-only links and
//! files refused with their reason, and trackers' scrapes over HTTP and UDP (BEP 48, BEP 15).

use super::*;

/// A folder `set` of two files, its torrent, and their bytes.
async fn two_files(root: &Path) -> (PathBuf, Vec<u8>, Vec<u8>, Vec<u8>) {
    let src = root.join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    let a: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let b: Vec<u8> = (0..120_001u32).map(|i| (i % 13) as u8).collect();
    std::fs::write(src.join("a.bin"), &a).unwrap();
    std::fs::write(src.join("b.bin"), &b).unwrap();
    let torrent = make_torrent(&src).await;
    (src, torrent, a, b)
}

/// uTP (BEP 29): with TCP turned off on both sides, the whole torrent still comes, and the
/// peer says it came over uTP. Proves librqbit's uTP in DDM's session (on by default).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_comes_over_utp_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent, a, b) = two_files(tmp.path()).await;
    let utp_only = |dir: &str| Config {
        tcp: false,
        ..offline(&tmp.path().join(dir))
    };
    let (seeder, hash) = seeding(utp_only("s1"), &torrent, &src).await;
    let at = seeder.listen_addr().expect("seeder listens");
    // Nothing takes TCP there: the seeder's listener is uTP's UDP socket alone.
    assert!(
        tokio::net::TcpStream::connect(at).await.is_err(),
        "no TCP listener"
    );
    let leecher = Torrents::start(utp_only("s2")).await.unwrap();
    let out = tmp.path().join("got").join("set");
    let h = leecher
        .add(&torrent, &out, None, vec![at], false)
        .await
        .unwrap();
    assert_eq!(h, hash);
    // The peer's kind while it is connected.
    let mut kinds = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    loop {
        for p in leecher.peers(&h) {
            if let Some(k) = p.kind {
                kinds.push(k);
            }
        }
        if leecher.stats(&h).unwrap().phase == Phase::Finished {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "no transfer over uTP");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read(out.join("a.bin")).unwrap(), a);
    assert_eq!(std::fs::read(out.join("b.bin")).unwrap(), b);
    assert!(
        !kinds.is_empty() && kinds.iter().all(|k| k == "utp"),
        "{kinds:?}"
    );
    seeder.stop().await;
    leecher.stop().await;
}

/// The listener takes TCP and uTP on one port by default (DDM's sessions), TCP alone when uTP
/// is off.
#[test]
fn the_listener_takes_tcp_and_utp_unless_utp_is_off() {
    use librqbit::ListenerMode as M;
    let dir = PathBuf::from("x");
    let mode = |utp: bool, tcp: bool| {
        transport(&Config {
            utp,
            tcp,
            ..Config::new(dir.clone())
        })
    };
    assert!(matches!(transport(&Config::new(dir.clone())), M::TcpAndUtp));
    assert!(matches!(mode(false, true), M::TcpOnly));
    assert!(matches!(mode(true, false), M::UtpOnly));
    assert!(matches!(mode(false, false), M::TcpOnly), "never neither");
}

/// A magnet link naming its seeder (`x.pe`, BEP 9) gets its file list from it with no tracker
/// and no DHT at all; the peer is one of the torrent's first peers after, and the files the
/// link selects (`so=`, BEP 53) are told.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_magnets_own_peer_gives_its_file_list() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent, _, b) = two_files(tmp.path()).await;
    let (seeder, hash) = seeding(offline(&tmp.path().join("s1")), &torrent, &src).await;
    let at = seeder.listen_addr().expect("seeder listens");
    // No DHT, no trackers: only the link's peer can answer.
    let leecher = Torrents::start(offline(&tmp.path().join("s2")))
        .await
        .unwrap();
    // b.bin's place in the torrent: librqbit lists its folder in the platform's order (macOS
    // puts b.bin first).
    let b_at = crate::meta::files_from_bytes(&torrent)
        .unwrap()
        .iter()
        .position(|f| f.path.ends_with("b.bin"))
        .unwrap();
    let magnet = format!("magnet:?xt=urn:btih:{hash}&dn=set&x.pe={at}&so={b_at}");
    let lookup = Lookup::default();
    let meta = leecher
        .metadata(
            &Source::Magnet(magnet.clone()),
            Duration::from_secs(20),
            Some(&lookup),
        )
        .await
        .unwrap();
    assert_eq!(meta.info_hash, hash);
    assert!(meta.peers.contains(&at), "{:?}", meta.peers);
    assert!(!meta.private);
    let second = meta
        .files
        .iter()
        .position(|f| f.path.ends_with("b.bin"))
        .unwrap();
    assert_eq!(meta.selected, Some(vec![b_at]));
    assert_eq!(second, b_at, "librqbit's file order: so= counts in it");
    // The same link without its peer finds nothing (proving the peer came from x.pe): the
    // session has no other way to find one.
    let bare = Source::Magnet(format!("magnet:?xt=urn:btih:{hash}&dn=set"));
    assert!(
        leecher
            .metadata(&bare, Duration::from_secs(3), None)
            .await
            .is_err()
    );
    // Downloaded from it: the selected file only.
    let out = meta.folder_in(&tmp.path().join("got"));
    let h = leecher
        .add(
            &meta.torrent,
            &out,
            meta.selected.clone(),
            meta.peers.clone(),
            false,
        )
        .await
        .unwrap();
    finished(&leecher, &h, 30).await;
    assert_eq!(std::fs::read(out.join("b.bin")).unwrap(), b);
    assert!(!out.join("a.bin").exists());
    seeder.stop().await;
    leecher.stop().await;
}

/// A magnet link's web seeds (`ws=`) end up in its .torrent's `url-list` (its info dictionary,
/// so its hash, untouched), where the web seeds' server finds them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_magnets_web_seeds_go_into_its_torrent() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent, _, _) = two_files(tmp.path()).await;
    let (seeder, hash) = seeding(offline(&tmp.path().join("s1")), &torrent, &src).await;
    let at = seeder.listen_addr().expect("seeder listens");
    let leecher = Torrents::start(offline(&tmp.path().join("s2")))
        .await
        .unwrap();
    let magnet = format!(
        "magnet:?xt=urn:btih:{hash}&x.pe={at}&ws=https%3A%2F%2Fmirror.example%2Fpub%2F&ws=ftp://x.example/"
    );
    let meta = leecher
        .metadata(&Source::Magnet(magnet), Duration::from_secs(20), None)
        .await
        .unwrap();
    assert_eq!(
        crate::webseed::listed(&meta.torrent),
        ["https://mirror.example/pub/"]
    );
    let back = librqbit::torrent_from_bytes(&meta.torrent).unwrap();
    assert_eq!(back.info_hash.as_string(), hash);
    seeder.stop().await;
    leecher.stop().await;
}

/// A BitTorrent v2-only link or file is refused at once with its reason (librqbit reads v1
/// torrents and hybrids), never after minutes of asking the swarm.
#[tokio::test]
async fn v2_only_torrents_say_why_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(Config {
        listen: false,
        ..offline(tmp.path())
    })
    .await
    .unwrap();
    let link = "magnet:?xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e&dn=v2";
    let started = std::time::Instant::now();
    let err = t
        .metadata(&Source::Magnet(link.into()), Duration::from_secs(60), None)
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::V2Only), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(2));
    let file = b"d4:infod9:file treed1:ad0:d6:lengthi5e11:pieces root32:\
                 0123456789abcdef0123456789abcdefeee12:meta versioni2e4:name1:a12:piece lengthi16384eee";
    let err = t
        .metadata(&Source::File(file.to_vec()), Duration::from_secs(5), None)
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::V2Only), "{err:?}");
    assert!(matches!(
        files_from_bytes(file).unwrap_err(),
        TorrentError::V2Only
    ));
    t.stop().await;
}

/// A private torrent (BEP 27) says so.
#[test]
fn a_private_torrent_is_told() {
    let open =
        b"d4:infod6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:01234567890123456789ee";
    let private =
        b"d4:infod6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:012345678901234567897:privatei1eee";
    assert!(!is_private(open));
    assert!(is_private(private));
}

/// A tracker on loopback that answers BEP 15's connect and scrape: `(seeds, completed,
/// leechers)` for any torrent; its address.
async fn udp_tracker(counts: (u32, u32, u32)) -> SocketAddr {
    let sock = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = sock.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf).await else {
                continue;
            };
            let q = &buf[..n];
            let mut out = Vec::new();
            if n == 16 && q[..8] == 0x0417_2710_1980u64.to_be_bytes() {
                out.extend(0u32.to_be_bytes());
                out.extend(&q[12..16]);
                out.extend(0x1234_5678_9abc_def0u64.to_be_bytes());
            } else if n >= 36 && q[..8] == 0x1234_5678_9abc_def0u64.to_be_bytes() {
                out.extend(2u32.to_be_bytes());
                out.extend(&q[12..16]);
                out.extend(counts.0.to_be_bytes());
                out.extend(counts.1.to_be_bytes());
                out.extend(counts.2.to_be_bytes());
            } else {
                // A wrong connection id: BEP 15's error.
                out.extend(3u32.to_be_bytes());
                out.extend(q.get(12..16).unwrap_or(&[0; 4]));
                out.extend(b"unknown connection");
            }
            let _ = sock.send_to(&out, from).await;
        }
    });
    addr
}

/// An HTTP tracker on loopback whose scrape answers `body`; its address.
async fn http_tracker(body: Vec<u8>) -> SocketAddr {
    let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let line = String::from_utf8_lossy(&req);
                let (status, body) = if line.starts_with("GET /scrape?info_hash=") {
                    ("200 OK", body)
                } else {
                    ("404 Not Found", Vec::new())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    addr
}

/// Each tracker of a torrent is scraped: an HTTP one (BEP 48) and a UDP one (BEP 15) give their
/// numbers, one that doesn't answer fails with why, and one whose address has no `announce`
/// can't be scraped. Trackers on this computer are asked only by test sessions.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn trackers_are_scraped_over_http_and_udp() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent, _, _) = two_files(tmp.path()).await;
    let hash = librqbit::torrent_from_bytes(&torrent)
        .unwrap()
        .info_hash
        .as_string();
    let raw: Vec<u8> = (0..20)
        .map(|i| u8::from_str_radix(&hash[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let mut body = b"d5:filesd20:".to_vec();
    body.extend(&raw);
    body.extend(b"d8:completei7e10:downloadedi99e10:incompletei3eeee");
    let http = http_tracker(body).await;
    let udp = udp_tracker((11, 250, 4)).await;
    let silent = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let silent_at = silent.local_addr().unwrap();
    let trackers = vec![
        format!("http://{http}/announce"),
        format!("udp://{udp}/announce"),
        format!("udp://{silent_at}/announce"),
        format!("http://{http}/a"),
    ];
    let with = crate::trackers::add(&torrent, &trackers).unwrap();
    // A session with trackers on (offline sessions have none): its announces go nowhere useful,
    // which doesn't matter here.
    let t = Torrents::start(Config {
        listen_ip: Some(Ipv4Addr::LOCALHOST.into()),
        upnp: false,
        lsd: false,
        dht: false,
        ..Config::new(tmp.path().join("s"))
    })
    .await
    .unwrap();
    // `add` drops loopback trackers (#40): straight to the session, as a test may.
    t.session
        .add_torrent(
            AddTorrent::from_bytes(with),
            Some(AddTorrentOptions {
                output_folder: Some(src.to_string_lossy().into_owned()),
                overwrite: true,
                paused: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    // Not a test session: loopback trackers are never asked.
    let got = t.scrape(&hash).await;
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(
        got.iter()
            .all(|(_, s)| matches!(s, Scrape::Skipped | Scrape::Unsupported)),
        "{got:?}"
    );
    t.stop().await;
    drop(t);

    // A test session asks them.
    let t = Torrents::start(Config {
        listen: false,
        ..offline(&tmp.path().join("s2"))
    })
    .await
    .unwrap();
    t.session
        .add_torrent(
            AddTorrent::from_bytes(crate::trackers::add(&torrent, &trackers).unwrap()),
            Some(AddTorrentOptions {
                output_folder: Some(src.to_string_lossy().into_owned()),
                overwrite: true,
                paused: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let got: std::collections::HashMap<String, Scrape> =
        t.scrape(&hash).await.into_iter().collect();
    assert!(started.elapsed() <= scrape::TIMEOUT + Duration::from_secs(1));
    assert_eq!(
        got[&trackers[0]],
        Scrape::Counts(Counts {
            seeds: 7,
            peers: 3,
            downloaded: 99
        })
    );
    assert_eq!(
        got[&trackers[1]],
        Scrape::Counts(Counts {
            seeds: 11,
            peers: 4,
            downloaded: 250
        })
    );
    assert!(matches!(&got[&trackers[2]], Scrape::Failed(_)), "{got:?}");
    assert_eq!(got[&trackers[3]], Scrape::Unsupported);
    drop(silent);
    t.stop().await;
}
