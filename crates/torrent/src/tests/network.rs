//! The session's network: held to an adapter's address, through a proxy, its port and DHT routers.

use super::*;

/// #143: a session bound to an address (Windows' way of holding it to a network adapter)
/// sends everything from that address: its listener, outgoing peer connections, the DHT, UDP
/// and HTTP trackers. 127.0.0.2 stands for the adapter's address: Windows and Linux route
/// all of 127.0.0.0/8 to loopback (macOS only 127.0.0.1, so not there).
#[cfg(not(target_os = "macos"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bound_session_sends_only_from_its_address() {
    let bound: std::net::IpAddr = Ipv4Addr::new(127, 0, 0, 2).into();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 241) as u8).collect();
    std::fs::write(src.join("a.bin"), &data).unwrap();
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
    let seed_addr = seeder.listen_addr().expect("seeder listens");

    let dht = Recorder::udp().await;
    let udp_tracker = Recorder::udp().await;
    let http_tracker =
        Recorder::tcp(b"HTTP/1.1 200 OK\r\nContent-Length: 27\r\n\r\nd8:intervali1800e5:peers0:e")
            .await;
    let other_peer = Recorder::tcp(b"").await;
    let leecher = Torrents::start(Config {
        upnp: false,
        lsd: false,
        dht: true,
        dht_bootstrap: Some(vec![dht.addr.to_string()]),
        bind: Some(Bind::Address(bound)),
        // What is looked at is where it is sent from; who may be asked is `udp_tracker_filter`'s.
        local_udp_trackers: true,
        ..Config::new(tmp.path().join("s2"))
    })
    .await
    .unwrap();
    assert_eq!(
        leecher.listen_addr().map(|a| a.ip()),
        Some(bound),
        "it listens on its address only"
    );
    // Loopback trackers straight to the session: DDM's own `add` drops them (#40).
    let out = tmp.path().join("got");
    let added = leecher
        .session
        .add_torrent(
            AddTorrent::from_bytes(torrent.clone()),
            Some(AddTorrentOptions {
                output_folder: Some(out.to_string_lossy().into_owned()),
                overwrite: true,
                initial_peers: Some(vec![seed_addr, other_peer.addr]),
                trackers: Some(vec![
                    format!("udp://{}/announce", udp_tracker.addr),
                    format!("http://{}/announce", http_tracker.addr),
                ]),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    let h2 = added.into_handle().unwrap().info_hash().as_string();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let done = leecher.stats(&h2).unwrap().phase == Phase::Finished;
        let all = [&dht, &udp_tracker, &http_tracker, &other_peer]
            .iter()
            .all(|r| !r.seen().is_empty());
        if done && all {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "done {done}; dht {:?} udp {:?} http {:?} peer {:?}",
            dht.seen(),
            udp_tracker.seen(),
            http_tracker.seen(),
            other_peer.seen()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // One file: librqbit writes it straight into the folder.
    let file = [out.join("a.bin"), out.join("set").join("a.bin")]
        .into_iter()
        .find(|p| p.exists())
        .expect("the file was written");
    assert_eq!(std::fs::read(file).unwrap(), data);
    for (what, r) in [
        ("the DHT", &dht),
        ("the UDP tracker", &udp_tracker),
        ("the HTTP tracker", &http_tracker),
        ("a peer", &other_peer),
    ] {
        let seen = r.seen();
        assert!(
            seen.iter().all(|f| f.ip() == bound),
            "{what} was reached from {seen:?}, not only from {bound}"
        );
        eprintln!("#143: {what} reached from {seen:?}");
    }
    seeder.stop().await;
    leecher.stop().await;
}

/// #143: through a SOCKS5 proxy (Torrent settings), the proxy is reached from the bound
/// address too, for peers and HTTP trackers alike.
#[cfg(not(target_os = "macos"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_session_reaches_its_proxy_from_its_address() {
    let bound: std::net::IpAddr = Ipv4Addr::new(127, 0, 0, 2).into();
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.bin"), vec![1u8; 20_000]).unwrap();
    let torrent = make_torrent(&src).await;
    // It answers nothing: what matters is where the connections come from.
    let proxy = Recorder::tcp(b"").await;
    let t = Torrents::start(Config {
        upnp: false,
        lsd: false,
        dht: false,
        proxy: Some(format!("socks5://{}", proxy.addr)),
        bind: Some(Bind::Address(bound)),
        ..Config::new(tmp.path().join("s"))
    })
    .await
    .unwrap();
    t.session
        .add_torrent(
            AddTorrent::from_bytes(torrent),
            Some(AddTorrentOptions {
                output_folder: Some(tmp.path().join("got").to_string_lossy().into_owned()),
                overwrite: true,
                initial_peers: Some(vec![SocketAddr::from((Ipv4Addr::new(10, 9, 8, 7), 6881))]),
                trackers: Some(vec!["http://192.0.2.9/announce".into()]),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while proxy.seen().len() < 2 {
        assert!(
            std::time::Instant::now() < deadline,
            "the proxy saw {:?}",
            proxy.seen()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let seen = proxy.seen();
    assert!(seen.iter().all(|f| f.ip() == bound), "{seen:?}");
    eprintln!("#143: the proxy reached from {seen:?}");
    t.stop().await;
}

/// #143: bound to an address no adapter has (the adapter disconnected): the session doesn't
/// start, says why, and nothing was sent; without a listener and a DHT as well.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gone_address_sends_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    // TEST-NET-1 (RFC 5737): no adapter has it.
    let gone: std::net::IpAddr = Ipv4Addr::new(192, 0, 2, 1).into();
    let dht = Recorder::udp().await;
    for (n, (listen, dht_on)) in [(true, true), (false, false)].into_iter().enumerate() {
        let started = Torrents::start(Config {
            upnp: false,
            lsd: false,
            listen,
            dht: dht_on,
            dht_bootstrap: Some(vec![dht.addr.to_string()]),
            bind: Some(Bind::Address(gone)),
            ..Config::new(tmp.path().join(format!("s{n}")))
        })
        .await;
        let Err(TorrentError::Engine(why)) = started else {
            panic!("started bound to an address that isn't there");
        };
        assert!(why.contains("bind"), "says why: {why}");
        eprintln!("#143: listen {listen}, DHT {dht_on}: {why}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(dht.seen().is_empty(), "nothing was sent");
}

/// #40: a kept torrent keeps only the trackers DDM may contact, in session.json and in its
/// .torrent (whose info, so its hash, stays the same); with a proxy, UDP ones go too.
/// #40: a fixed port is the one listened on; with a proxy nothing listens (incoming
/// connections would go around it). Nothing else of the network is on (no DHT, UPnP, LSD).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_port_and_the_proxy_are_honoured() {
    let tmp = tempfile::tempdir().unwrap();
    let free = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // Not offline (its trackers' and listener's own settings are what is tested), but on
    // loopback: a listener on every address makes Windows Firewall ask about each new
    // test build.
    let quiet = |dir: &str| Config {
        upnp: false,
        dht: false,
        lsd: false,
        listen_ip: Some(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)),
        ..Config::new(tmp.path().join(dir))
    };
    let t = Torrents::start(Config {
        port: Some(free),
        ..quiet("fixed")
    })
    .await
    .unwrap();
    assert_eq!(t.listen_addr().map(|a| a.port()), Some(free));
    assert!(
        t.listen_addr().is_some_and(|a| a.ip().is_loopback()),
        "on loopback: {:?}",
        t.listen_addr()
    );
    t.stop().await;
    let t = Torrents::start(Config {
        proxy: Some("socks5://127.0.0.1:9".into()),
        ..quiet("proxied")
    })
    .await
    .unwrap();
    assert_eq!(t.listen_addr(), None, "nothing listens behind a proxy");
    t.stop().await;
}

/// #650: with no port in Torrent settings, the one picked is kept: the next session
/// listens on it again. When another program has it by then, another one is taken, and kept
/// from then on. A port set in Torrent settings isn't saved.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_picked_port_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    // On loopback: a listener on every address makes Windows Firewall ask about each new
    // test build.
    let cfg = |dir: &str| Config {
        upnp: false,
        dht: false,
        lsd: false,
        listen_ip: Some(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)),
        ..Config::new(tmp.path().join(dir))
    };
    let port = |t: &Torrents| t.listen_addr().expect("listens").port();
    let saved = || saved_port(&tmp.path().join("auto"));

    let t = Torrents::start(cfg("auto")).await.unwrap();
    let first = port(&t);
    assert_eq!(saved(), Some(first));
    t.stop().await;
    drop(t);
    let t = Torrents::start(cfg("auto")).await.unwrap();
    assert_eq!(port(&t), first, "the same port again");
    assert!(
        std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, first)).is_err(),
        "uTP listens on {first} again"
    );
    t.stop().await;
    drop(t);

    let other = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, first)).unwrap();
    let t = Torrents::start(cfg("auto")).await.unwrap();
    let second = port(&t);
    assert_ne!(second, first, "another program has it");
    assert_eq!(saved(), Some(second));
    t.stop().await;
    drop(other);

    let free = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let t = Torrents::start(Config {
        port: Some(free),
        ..cfg("fixed")
    })
    .await
    .unwrap();
    assert_eq!(port(&t), free);
    assert_eq!(saved_port(&tmp.path().join("fixed")), None);
    t.stop().await;
}

/// #650: the DHT starts from several public routers, not librqbit's two alone; a test's
/// own nodes replace them.
#[test]
fn the_dht_has_fallback_routers() {
    let cfg = Config::new(PathBuf::from("state"));
    let nodes = bootstrap_nodes(&cfg);
    for router in [
        "dht.libtorrent.org:25401",
        "dht.transmissionbt.com:6881",
        "router.bittorrent.com:6881",
        "router.utorrent.com:6881",
    ] {
        assert!(nodes.iter().any(|n| n == router), "{router} in {nodes:?}");
    }
    let own = Config {
        dht_bootstrap: Some(vec!["127.0.0.1:6881".into()]),
        ..cfg
    };
    assert_eq!(bootstrap_nodes(&own), ["127.0.0.1:6881"]);
}

/// What a UDP tracker says of a swarm is asked through the adapter the session is held to, as
/// its announces are: by the adapter's address on Windows, by its device on Linux (whose index
/// macOS goes by: no test there).
#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn a_udp_tracker_is_asked_through_the_adapter() {
    let tracker = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let announce = format!("udp://{}/announce", tracker.local_addr().unwrap());
    let ask = |bind: Bind| {
        let announce = announce.clone();
        async move {
            let out = crate::scrape::Udp {
                route: bind.route(),
                from: None,
            };
            let cfg = Config::new(PathBuf::new());
            let client = crate::http::client(&cfg, true, false).unwrap();
            crate::scrape::ask(&announce, &"ab".repeat(20), &client, false, &out, true).await
        }
    };
    let device = |name: &str| Bind::Device {
        name: name.into(),
        index: 0,
        v4_only: true,
    };
    let held = if cfg!(windows) {
        Bind::Address(Ipv4Addr::new(127, 0, 0, 2).into())
    } else {
        device("lo")
    };
    let mut buf = [0u8; 64];
    let asking = tokio::spawn(ask(held));
    let (n, from) = tokio::time::timeout(Duration::from_secs(10), tracker.recv_from(&mut buf))
        .await
        .expect("asked")
        .unwrap();
    assert_eq!(n, 16, "BEP 15's connect");
    if cfg!(windows) {
        assert_eq!(from.ip(), Ipv4Addr::new(127, 0, 0, 2));
    }
    asking.abort();
    let _ = asking.await;
    // An adapter that is gone: refused, instead of asked by another way.
    let gone = if cfg!(windows) {
        // TEST-NET-1: no computer has it.
        Bind::Address(Ipv4Addr::new(192, 0, 2, 77).into())
    } else {
        device("ddm-none0")
    };
    let r = ask(gone).await;
    assert!(matches!(r, Scrape::Failed(_)), "{r:?}");
}

/// A port another program has for UDP (TCP's twin free) is not listened on with TCP
/// only, uTP left off for the session: the saved one is left for one free for both, whose
/// UDP the session then holds. Before, CI runners' sessions met a UDP port taken now and
/// then and never reached a peer on uTP.
/// The port the session moves to was once picked by asking UDP for a number and
/// probing TCP on it, and on Windows the UDP allocator's numbers can run through a range
/// the system has taken from TCP (Hyper-V's, WSL's, which move as they start and stop) —
/// every probe failed, and the choice fell back to this test's saved port, taken for UDP:
/// "the port taken for UDP was kept", once in a full run. Picked from the TCP side now
/// (`free_for_both`), and a session that still loses uTP is started again on another port
/// (`UTP_TRIES`), so the port this test reads is one uTP really holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_port_taken_for_udp_is_left_for_one_free_for_both() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("s");
    std::fs::create_dir_all(&state).unwrap();
    let (taken, port) = loop {
        let udp = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = udp.local_addr().unwrap().port();
        if std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok() {
            break (udp, port);
        }
    };
    std::fs::write(state.join(PORT_FILE), port.to_string()).unwrap();
    let t = Torrents::start(offline(&state)).await.unwrap();
    let got = t.listen_addr().expect("listens").port();
    assert_ne!(got, port, "the port taken for UDP was kept");
    assert_eq!(saved_port(&state), Some(got));
    assert!(
        std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, got)).is_err(),
        "uTP listens on {got} too"
    );
    t.stop().await;
    drop(taken);
}

/// The port picked was free for TCP and UDP, and another program took it for UDP in
/// the moment before librqbit bound it (here, held in that gap and kept, as the issue's
/// script did). librqbit then listened on TCP alone, without uTP, for the whole session, and
/// DDM's check after the start (a UDP bind there failing) took the other program's socket
/// for uTP's. With uTP required, that start fails, and the session listens on another port,
/// where uTP itself holds UDP.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_port_taken_for_udp_in_the_gap_is_left_for_another() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("s");
    std::fs::create_dir_all(&state).unwrap();
    let held: Arc<std::sync::Mutex<Option<std::net::UdpSocket>>> = Default::default();
    let hold = held.clone();
    gap::on(&state, move |port| {
        let mut held = hold.lock().unwrap();
        if held.is_none() && port != 0 {
            *held = Some(std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).unwrap());
        }
    });
    let t = Torrents::start(offline(&state)).await.unwrap();
    let taken = held
        .lock()
        .unwrap()
        .as_ref()
        .expect("a port was picked and held in the gap")
        .local_addr()
        .unwrap()
        .port();
    let got = t.listen_addr().expect("listens").port();
    assert_ne!(got, taken, "the port taken for UDP in the gap was kept");
    assert!(
        std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, got)).is_err(),
        "uTP listens on {got}"
    );
    t.stop().await;
}

/// The TCP probe once bound with the address reuse the socket library sets, as
/// librqbit's own listeners do, and on Windows reuse, where both sockets set it, lets a bind
/// take a port another of DDM's sessions is listening on. A port a parallel session held
/// probed as free, and two sessions could take the same number, the second's uTP left off
/// for its whole run. The probe binds without the reuse now, and refuses it. (Linux refused
/// it either way: there the test holds as well.)
#[tokio::test]
async fn a_port_another_program_listens_on_is_not_free() {
    use librqbit::ListenerMode;
    use librqbit_dualstack_sockets::{BindOpts, TcpListener};
    let l = ListenerOptions {
        mode: ListenerMode::TcpAndUtp,
        listen_addr: (std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 0).into(),
        ipv4_only: true,
        ..Default::default()
    };
    // Held as a parallel session holds it: through the socket library, with the options
    // librqbit's listener gives it (the library adds the reuse to every TCP socket).
    let held = TcpListener::bind_tcp(
        (std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 0).into(),
        BindOpts {
            request_dualstack: !l.ipv4_only,
            reuseport: false,
            ..BindOpts::default()
        },
    )
    .unwrap();
    let port = held.bind_addr().port();
    assert_eq!(free_for_both(&l, port, false), None);
}

/// Torrent settings' encryption reaches the running session, and so does word that the network
/// came back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encryption_is_changed_while_it_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Torrents::start(offline(&tmp.path().join("s")))
        .await
        .unwrap();
    assert_eq!(t.session.encryption(), Encryption::Prefer);
    t.set_encryption(Encryption::Require);
    assert_eq!(t.session.encryption(), Encryption::Require);
    assert!(t.network_changed(), "told, it acts");
    assert!(!t.network_changed(), "told again at once, it waits");
    t.stop().await;
}

/// Two sessions that take only encrypted connections download from each other; one that asks for
/// encryption gets nothing from one that takes none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_encrypted_torrent_downloads() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("set");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 249) as u8).collect();
    std::fs::write(src.join("a.bin"), &data).unwrap();
    let torrent = make_torrent(&src).await;
    let with = |dir: &str, encryption| Config {
        encryption,
        ..offline(&tmp.path().join(dir))
    };
    let (seeder, _) = seeding(with("s1", Encryption::Require), &torrent, &src).await;
    let (bare, _) = seeding(with("s3", Encryption::Disabled), &torrent, &src).await;
    let get = |t: Torrents, from: &Torrents, dir: &str| {
        let addr = from.listen_addr().expect("listens");
        let (torrent, out) = (torrent.clone(), tmp.path().join(dir));
        async move {
            let hash = t
                .add(&torrent, &out, None, vec![addr], false)
                .await
                .unwrap();
            (t, hash, out)
        }
    };
    let both = Torrents::start(with("s2", Encryption::Require))
        .await
        .unwrap();
    let (both, hash, out) = get(both, &seeder, "got").await;
    finished(&both, &hash, 30).await;
    assert_eq!(std::fs::read(out.join("a.bin")).unwrap(), data);
    both.stop().await;
    let asks = Torrents::start(with("s4", Encryption::Require))
        .await
        .unwrap();
    let (asks, hash, _) = get(asks, &bare, "none").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let s = asks.stats(&hash).unwrap();
    assert_ne!(s.phase, Phase::Finished);
    assert_eq!(s.done, 0, "nothing came unencrypted");
    asks.stop().await;
    bare.stop().await;
    seeder.stop().await;
}
