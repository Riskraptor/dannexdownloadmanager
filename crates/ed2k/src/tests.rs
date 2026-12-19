//! Whole eD2k downloads on a fake network inside the test (127.0.0.1, nothing from the Internet):
//! DDM logs in to a fake server, gets the file's sources, downloads from several fake clients at
//! once (whole and packed blocks, one making it wait in its queue, a low-ID one calling back),
//! checks every part and the file's hash; resumes from its part file after a stop; downloads a
//! wrong block again; takes a link's own source; and shares the parts it has checked.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::fake::{self, Named, Peer};

use crate::*;

fn timings() -> Timings {
    Timings {
        connect: Duration::from_secs(3),
        answer: Duration::from_secs(3),
        sources_again: Duration::from_secs(5),
        reask: Duration::from_secs(1),
        retry_source: Duration::from_millis(300),
        server_retry: Duration::from_millis(300),
        stalled: Duration::from_secs(3),
    }
}

fn server_addr(at: SocketAddrV4) -> ServerAddr {
    ServerAddr::new("127.0.0.1", &at.port().to_string()).unwrap()
}

/// A client on 127.0.0.1 (listening there when `listen`), with the fast test timings.
fn client(servers: Vec<ServerAddr>, listen: bool) -> Client {
    let cfg = Config {
        user_hash: new_user_hash(),
        servers,
        listen,
        listen_on: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        port: 0,
        upload_limit: 8 << 20,
        timings: timings(),
        ..Config::default()
    };
    Client::new(cfg, tokio::runtime::Handle::current())
}

/// `len` bytes that don't repeat (packing doesn't shrink them).
fn data(len: usize, seed: u64) -> Arc<Vec<u8>> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    Arc::new(out)
}

fn link(name: &str, data: &[u8]) -> FileLink {
    let mut h = hash::Hasher::default();
    h.update(data);
    FileLink {
        name: name.into(),
        size: data.len() as u64,
        hash: h.finish().root,
        aich: None,
        part_hashes: Vec::new(),
        web_sources: Vec::new(),
        sources: Vec::new(),
    }
}

/// Waits for the download's end, looking at its view meanwhile.
async fn watch(d: &Download, secs: u64, mut look: impl FnMut(&View)) -> Phase {
    let until = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let v = d.view();
        look(&v);
        if v.phase.ended() {
            return v.phase;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "not done in {secs} s: {v:#?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn until_verified(d: &Download, bytes: u64) {
    let until = tokio::time::Instant::now() + Duration::from_secs(60);
    while d.view().verified < bytes {
        assert!(tokio::time::Instant::now() < until, "{:#?}", d.view());
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn said(v: &View, what: &str) -> bool {
    v.events.iter().any(|(_, e)| e.contains(what))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_comes_from_several_clients_and_its_hash_checks() {
    let bytes = data(2 * PART_SIZE as usize + 54_321, 1);
    let pace = Duration::from_millis(8);
    let plain = Peer {
        pace,
        ..Peer::new(bytes.clone())
    };
    let packed = Peer {
        compress: true,
        queue: Some((3, Duration::from_millis(800))),
        pace,
        ..Peer::new(bytes.clone())
    };
    let low = Peer {
        id: 1234,
        parts: Some(vec![true, false, false]),
        ..Peer::new(bytes.clone())
    };
    let a = plain.clone().listen().await;
    let b = packed.clone().listen().await;
    let server = fake::server(vec![
        Named::Direct(a),
        Named::Direct(b),
        Named::Low(1234, low.clone()),
    ])
    .await;
    let c = client(vec![server_addr(server)], true);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("test.bin");
    let d = c.download(link("test.bin", &bytes), dest.clone(), Options::default());

    let (mut queued, mut logged_in, mut peers) = (false, false, 0);
    let phase = watch(&d, 90, |v| {
        queued |=
            v.queue_rank == Some(3) && v.peers.iter().any(|p| p.state == PeerState::Queued(3));
        logged_in |= v.server.as_ref().is_some_and(|s| s.connected && !s.low_id);
        peers = peers.max(
            v.peers
                .iter()
                .filter(|p| p.state == PeerState::Downloading)
                .count(),
        );
    })
    .await;
    let v = d.view();
    assert_eq!(phase, Phase::Done, "{:#?}", v.events);
    assert_eq!(std::fs::read(&dest).unwrap(), *bytes);
    assert!(said(&v, "matches the link"), "{:#?}", v.events);
    assert!(said(&v, "The server says: Welcome"), "{:#?}", v.events);
    assert!(
        logged_in && queued,
        "logged in: {logged_in}, queued: {queued}"
    );
    assert!(peers >= 2, "at most {peers} client(s) at once");
    // Each client sent some: the plain one, the packed one after its queue, the one that called
    // back (it has only the first part).
    let sent = (plain.sent(), packed.sent(), low.sent());
    assert!(sent.0 > 0 && sent.1 > 0 && sent.2 > 0, "{sent:?}");
    assert_eq!(plain.met().as_deref(), Some(CLIENT_NAME));
    // Nothing left beside the file: no part file, no state.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    c.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_part_that_fails_its_hash_downloads_again() {
    let bytes = data(PART_SIZE as usize + 300_000, 2);
    let wrong = Peer {
        corrupt: Some((1, Arc::new(AtomicBool::new(true)))),
        ..Peer::new(bytes.clone())
    };
    let a = wrong.clone().listen().await;
    let server = fake::server(vec![Named::Direct(a)]).await;
    let c = client(vec![server_addr(server)], false);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("test.bin");
    let d = c.download(link("test.bin", &bytes), dest.clone(), Options::default());
    let phase = watch(&d, 60, |_| {}).await;
    let v = d.view();
    assert_eq!(phase, Phase::Done, "{:#?}", v.events);
    assert!(said(&v, "Part 2's hash was wrong"), "{:#?}", v.events);
    assert_eq!(std::fs::read(&dest).unwrap(), *bytes);
    // The second part came twice.
    assert!(wrong.sent() >= bytes.len() as u64 + 300_000);
    c.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stopped_download_resumes_from_its_part_file() {
    let bytes = data(2 * PART_SIZE as usize + 777, 3);
    let slow = Peer {
        pace: Duration::from_millis(3),
        ..Peer::new(bytes.clone())
    };
    let a = slow.clone().listen().await;
    let server = fake::server(vec![Named::Direct(a)]).await;
    let c = client(vec![server_addr(server)], false);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("test.bin");
    let l = link("test.bin", &bytes);

    let d = c.download(l.clone(), dest.clone(), Options::default());
    until_verified(&d, PART_SIZE).await;
    d.stop();
    assert_eq!(watch(&d, 10, |_| {}).await, Phase::Stopped);
    assert!(!dest.exists());
    // A block on its way at the stop is counted once all of it is written: the count settles
    // first (a busy machine took a moment, and counted it as asked for again).
    let mut before = slow.sent();
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = slow.sent();
        if now == before {
            break;
        }
        before = now;
    }

    let d = c.download(l, dest.clone(), Options::default());
    let phase = watch(&d, 90, |_| {}).await;
    let v = d.view();
    assert_eq!(phase, Phase::Done, "{:#?}", v.events);
    assert!(said(&v, "Resuming: "), "{:#?}", v.events);
    assert_eq!(std::fs::read(&dest).unwrap(), *bytes);
    // Only what was missing came again.
    let again = slow.sent() - before;
    assert!(again <= bytes.len() as u64 - PART_SIZE, "{again}");
    c.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_one_part_file_comes_from_the_links_own_source_beside_a_file_of_its_name() {
    let bytes = data(300_000, 5);
    let packed = Peer {
        compress: true,
        ..Peer::new(bytes.clone())
    };
    let a = packed.clone().listen().await;
    let mut l = link("small.bin", &bytes);
    l.sources = vec![server_addr(a)];
    // No server: the link's source only.
    let c = client(Vec::new(), false);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("small.bin");
    std::fs::write(&dest, b"someone else's").unwrap();
    let d = c.download(l, dest.clone(), Options::default());
    let phase = watch(&d, 60, |_| {}).await;
    let v = d.view();
    assert_eq!(phase, Phase::Done, "{:#?}", v.events);
    // Saved under a free name; the file that was there untouched.
    assert_ne!(v.file, dest);
    assert_eq!(std::fs::read(&v.file).unwrap(), *bytes);
    assert_eq!(std::fs::read(&dest).unwrap(), b"someone else's");
    c.shutdown();
}

/// Downloaded again while its old files are still being deleted: the call returns at once, and
/// nothing is written before they are gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_waits_for_its_old_files_to_go() {
    let bytes = data(300_000, 6);
    let a = Peer::new(bytes.clone()).listen().await;
    let mut l = link("again.bin", &bytes);
    l.sources = vec![server_addr(a)];
    let c = client(Vec::new(), false);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("again.bin");
    let (gone, going) = std::sync::mpsc::channel::<()>();
    let d = c.download_after(l, dest.clone(), Options::default(), move || {
        let _ = going.recv();
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(d.view().phase, Phase::Starting);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    gone.send(()).unwrap();
    assert_eq!(watch(&d, 60, |_| {}).await, Phase::Done);
    assert_eq!(std::fs::read(&dest).unwrap(), *bytes);
    c.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn checked_parts_are_shared_with_other_clients() {
    let bytes = data(2 * PART_SIZE as usize + 1000, 4);
    let first = Peer {
        parts: Some(vec![true, false, false]),
        ..Peer::new(bytes.clone())
    };
    let a = first.clone().listen().await;
    let server = fake::server(vec![Named::Direct(a)]).await;
    let c = client(vec![server_addr(server)], true);
    let dir = tempfile::tempdir().unwrap();
    let l = link("test.bin", &bytes);
    let d = c.download(l.clone(), dir.path().join("test.bin"), Options::default());
    until_verified(&d, PART_SIZE).await;

    let ddm = SocketAddrV4::new(Ipv4Addr::LOCALHOST, c.port());
    let block = (BLOCK_SIZE, 2 * BLOCK_SIZE);
    let (status, got) = fake::fetch_from(ddm, l.hash, block).await.unwrap();
    assert_eq!(status, Some(vec![true, false, false]));
    assert_eq!(got, bytes[block.0 as usize..block.1 as usize]);
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while d.view().uploaded < BLOCK_SIZE {
        assert!(tokio::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    d.stop();
    assert_eq!(watch(&d, 10, |_| {}).await, Phase::Stopped);
    c.shutdown();
}

/// A second address of this computer (Linux: its loopback device) as the chosen adapter, with
/// these addresses. Not on macOS, which holds sockets by the interface's index.
#[cfg(not(target_os = "macos"))]
fn adapter(v4: Option<Ipv4Addr>, v6: Option<std::net::Ipv6Addr>) -> mdm_engine::Route {
    mdm_engine::Route::Bound(Arc::new(mdm_engine::net::Binding {
        label: "Lab adapter".into(),
        name: "lo".into(),
        v4,
        v6,
        loopback_too: true,
        ..Default::default()
    }))
}

#[cfg(not(target_os = "macos"))]
#[tokio::test]
async fn an_address_the_adapter_cant_reach_is_refused() {
    let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let at = l.local_addr().unwrap();
    let down = mdm_engine::Route::Down {
        label: "Lab adapter".into(),
    };
    for route in [adapter(None, Some(std::net::Ipv6Addr::LOCALHOST)), down] {
        let r = crate::peer::connect(at, &route, Duration::from_secs(3)).await;
        assert!(r.is_err(), "{route:?}");
    }
    let came = tokio::time::timeout(Duration::from_millis(300), l.accept()).await;
    assert!(came.is_err(), "connected to around the adapter");
}

#[cfg(not(target_os = "macos"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_client_keeps_to_the_network_adapter() {
    let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let SocketAddr::V4(server) = l.local_addr().unwrap() else {
        unreachable!("loopback IPv4")
    };
    let own = Ipv4Addr::new(127, 0, 0, 2);
    let cfg = Config {
        user_hash: new_user_hash(),
        servers: vec![server_addr(server)],
        listen: true,
        route: adapter(Some(own), None),
        port: 0,
        timings: timings(),
        ..Config::default()
    };
    let c = Client::new(cfg, tokio::runtime::Handle::current());
    let dir = tempfile::tempdir().unwrap();
    let l2 = link("test.bin", &data(1000, 7));
    let _d = c.download(l2, dir.path().join("test.bin"), Options::default());
    let (_login, from) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .expect("it logs in")
        .unwrap();
    // Linux holds it to the device; Windows by the adapter's address.
    if cfg!(windows) {
        assert_eq!(from.ip(), own);
        let mut listened = c.inner.listened.subscribe();
        let _ = listened.wait_for(|v| *v).await;
        let at = |ip: Ipv4Addr| tokio::net::TcpStream::connect((ip, c.port()));
        assert!(at(own).await.is_ok(), "other clients reach it there");
        assert!(at(Ipv4Addr::LOCALHOST).await.is_err(), "and nowhere else");
    }
    c.shutdown();
}
