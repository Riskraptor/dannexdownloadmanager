//! The network goes and comes back: the download goes on at once.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The network between the download and its one peer: every connection goes through it. Down, it
/// cuts those open and refuses new ones; it counts the dials either way.
struct Link {
    addr: SocketAddr,
    up: tokio::sync::watch::Sender<bool>,
    dials: Arc<AtomicUsize>,
}

impl Link {
    async fn to(to: SocketAddr) -> Link {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let up = tokio::sync::watch::Sender::new(true);
        let dials = Arc::new(AtomicUsize::new(0));
        let (state, counter) = (up.subscribe(), dials.clone());
        tokio::spawn(async move {
            while let Ok((mut down, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                if !*state.borrow() {
                    continue;
                }
                let mut state = state.clone();
                tokio::spawn(async move {
                    let Ok(mut peer) = tokio::net::TcpStream::connect(to).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut down, &mut peer) => {}
                        _ = state.wait_for(|up| !*up) => {}
                    }
                });
            }
        });
        Link { addr, up, dials }
    }

    fn dials(&self) -> usize {
        self.dials.load(Ordering::SeqCst)
    }
}

/// Once `done` holds; it fails after `secs`.
async fn until(what: &str, secs: u64, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A network that drops (Wi-Fi, sleep, a VPN switching) kills every connection, and each dead peer
/// waits longer and longer before it is dialed again (10-20 s, then a minute or two, up to an
/// hour): back on the network, the torrent stayed at 0 KB/s. Told that it came back, the session
/// dials its dead peer at once, and once: no burst of connections.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_torrent_goes_on_at_once_when_the_network_is_back() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("seed").join("net");
    std::fs::create_dir_all(&src).unwrap();
    let data: Vec<u8> = (0..1_048_576u32).map(|i| (i % 233) as u8).collect();
    std::fs::write(src.join("data.bin"), &data).unwrap();
    let torrent = make_torrent(&src).await;
    let seeder = Torrents::start(Config {
        utp: false,
        ..offline(&tmp.path().join("s1"))
    })
    .await
    .unwrap();
    let hash = seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    until("the seeder has its file", 20, || {
        seeder.stats(&hash).unwrap().phase == Phase::Finished
    })
    .await;
    // 1 MiB at 64 KiB/s: the download lasts while the network drops and comes back.
    seeder.set_upload_limit(Some(64 * 1024));
    let link = Link::to(seeder.listen_addr().expect("seeder listens")).await;

    // It doesn't listen: the seeder can't reach it around the link.
    let leecher = Torrents::start(Config {
        listen: false,
        utp: false,
        ..offline(&tmp.path().join("s2"))
    })
    .await
    .unwrap();
    let h = leecher
        .add(
            &torrent,
            &tmp.path().join("got"),
            None,
            vec![link.addr],
            false,
        )
        .await
        .unwrap();
    let stats = || leecher.stats(&h).unwrap();
    until("downloading", 30, || {
        let s = stats();
        s.phase == Phase::Downloading && s.peers_live == 1 && s.fetched >= 64 * 1024
    })
    .await;

    // The network drops: the peer dies, and its retry (10-20 s later) is refused, so the next one
    // is a minute or more away.
    link.up.send_replace(false);
    let dead = || {
        let t = leecher
            .session
            .get(crate::session::id(&h).unwrap())
            .unwrap()
            .stats();
        t.live.is_some_and(|l| {
            let p = &l.snapshot.peer_stats;
            (p.queued, p.connecting, p.live, p.dead) == (0, 0, 0, 1)
        })
    };
    until("the peer is dead after the cut", 10, dead).await;
    let cut = link.dials();
    until("the peer is dialed again during the cut", 40, || {
        link.dials() > cut
    })
    .await;
    until("that one is refused", 10, dead).await;
    let stalled = stats();

    // Back: by itself it stays stalled.
    link.up.send_replace(true);
    let dials = link.dials();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(stats().fetched, stalled.fetched, "still stalled");
    assert_eq!(link.dials(), dials, "nobody told it");

    let told = std::time::Instant::now();
    assert!(leecher.network_changed(), "told, it acts");
    until("downloading again", 20, || {
        stats().fetched > stalled.fetched
    })
    .await;
    eprintln!("downloading again {:?} after the network", told.elapsed());
    until("well on again", 30, || {
        stats().done >= stalled.done + 128 * 1024
    })
    .await;
    assert_eq!(link.dials() - dials, 1, "one dial, no storm");
    leecher.stop().await;
    seeder.stop().await;
}
