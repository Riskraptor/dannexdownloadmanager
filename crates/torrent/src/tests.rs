//! The crate's tests, by subject; their helpers (a recorder of connections, torrents of a
//! folder, offline sessions, a DHT node on this computer) here.

use crate::session::ports::*;
use crate::session::saved::*;
use crate::session::start::*;
use crate::stats::*;
use crate::*;

mod back;
mod caches;
mod magnets;
mod network;
mod numbers;
mod protocols;
mod remove;
mod saved;
mod share;
mod transfer;

/// Where packets and connections to it came from: a UDP socket (`udp`) or a TCP listener
/// that answers each connection with `reply`, on 127.0.0.1.
struct Recorder {
    addr: SocketAddr,
    from: Arc<std::sync::Mutex<Vec<SocketAddr>>>,
}

impl Recorder {
    async fn udp() -> Recorder {
        let sock = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let from = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (addr, seen) = (sock.local_addr().unwrap(), from.clone());
        tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            loop {
                if let Ok((_, f)) = sock.recv_from(&mut buf).await {
                    seen.lock().unwrap().push(f);
                }
            }
        });
        Recorder { addr, from }
    }

    // Its tests bind 127.0.0.2, which macOS hasn't.
    #[cfg(not(target_os = "macos"))]
    async fn tcp(reply: &'static [u8]) -> Recorder {
        let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let from = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (addr, seen) = (l.local_addr().unwrap(), from.clone());
        tokio::spawn(async move {
            while let Ok((mut s, f)) = l.accept().await {
                seen.lock().unwrap().push(f);
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    let mut buf = [0u8; 4096];
                    let _ = s.read(&mut buf).await;
                    let _ = s.write_all(reply).await;
                });
            }
        });
        Recorder { addr, from }
    }

    fn seen(&self) -> Vec<SocketAddr> {
        self.from.lock().unwrap().clone()
    }
}

/// A torrent of `dir`'s files, made by librqbit.
async fn make_torrent(dir: &Path) -> Vec<u8> {
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
    let made = librqbit::create_torrent(
        dir,
        librqbit::CreateTorrentOptions {
            name: Some("set"),
            trackers: Vec::new(),
            piece_length: Some(16 * 1024),
        },
        &spawner,
    )
    .await
    .unwrap();
    made.as_bytes().unwrap().to_vec()
}

/// A seeding session for `src`'s torrent, its files checked: the session and the info hash.
async fn seeding(cfg: Config, torrent: &[u8], src: &Path) -> (Torrents, String) {
    let seeder = Torrents::start(cfg).await.unwrap();
    let hash = seeder
        .add(torrent, src, None, Vec::new(), false)
        .await
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while seeder.stats(&hash).unwrap().phase != Phase::Finished {
        assert!(std::time::Instant::now() < deadline, "seeder never checked");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (seeder, hash)
}

/// Waits until `hash` is finished in `t`, at most `secs`.
async fn finished(t: &Torrents, hash: &str, secs: u64) -> Stats {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let s = t.stats(hash).unwrap();
        if s.phase == Phase::Finished {
            return s;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "never finished: {s:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub(super) fn offline(state: &Path) -> Config {
    Config {
        dht: false,
        offline: true,
        ..Config::new(state.to_owned())
    }
}

/// A .torrent with one 5-byte file at `folder/<name>`, written by hand (librqbit makes only
/// valid ones).
fn torrent_naming(name: &str) -> Vec<u8> {
    let mut t = b"d4:infod5:filesld6:lengthi5e4:pathl6:folder".to_vec();
    t.extend(format!("{}:{name}", name.len()).bytes());
    t.extend(b"eee4:name4:test12:piece lengthi16384e6:pieces20:");
    t.extend([0u8; 20]);
    t.extend(b"ee");
    t
}

/// A DHT node on loopback for tests: it answers every query with itself and the `gone` nodes
/// as the nodes it knows (their ids next to the target, so they get asked), and a
/// `get_peers` with `peer` (BEP 5, enough for librqbit).
async fn dht_node_with(peer: SocketAddr, gone: Vec<SocketAddr>) -> SocketAddr {
    dht_node_counting(peer, gone, Arc::default()).await
}

/// [`dht_node_with`], which adds to `named` each time it answers with the peer.
async fn dht_node_counting(
    peer: SocketAddr,
    gone: Vec<SocketAddr>,
    named: Arc<std::sync::atomic::AtomicUsize>,
) -> SocketAddr {
    let sock = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = sock.local_addr().unwrap();
    let compact = |a: SocketAddr| match a {
        SocketAddr::V4(a) => [a.ip().octets().as_slice(), &a.port().to_be_bytes()].concat(),
        SocketAddr::V6(_) => unreachable!("loopback IPv4"),
    };
    tokio::spawn(async move {
        let id = [0x42u8; 20];
        let mut buf = [0u8; 2048];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf).await else {
                continue;
            };
            let q = &buf[..n];
            // The transaction id: "1:t" then its length and bytes.
            let Some(at) = q.windows(3).position(|w| w == b"1:t") else {
                continue;
            };
            let rest = &q[at + 3..];
            let Some(colon) = rest.iter().position(|b| *b == b':') else {
                continue;
            };
            let Some(len) = std::str::from_utf8(&rest[..colon])
                .ok()
                .and_then(|l| l.parse::<usize>().ok())
                .filter(|l| colon + 1 + l <= rest.len())
            else {
                continue;
            };
            let mut nodes = id.to_vec();
            nodes.extend(compact(addr));
            let target = q
                .windows(11)
                .position(|w| w == b"6:target20:")
                .and_then(|i| q.get(i + 11..i + 31));
            if let Some(target) = target {
                for (k, g) in gone.iter().enumerate() {
                    let mut near = target.to_vec();
                    near[19] ^= k as u8 + 1;
                    nodes.extend(near);
                    nodes.extend(compact(*g));
                }
            }
            let mut r = b"d1:rd2:id20:".to_vec();
            r.extend(id);
            r.extend(format!("5:nodes{}:", nodes.len()).as_bytes());
            r.extend(nodes);
            if q.windows(11).any(|w| w == b"9:get_peers") {
                r.extend(b"5:token2:tk6:valuesl6:");
                r.extend(compact(peer));
                r.extend(b"e");
                named.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            r.extend(format!("e1:t{len}:").as_bytes());
            r.extend(&rest[colon + 1..colon + 1 + len]);
            r.extend(b"1:y1:re");
            let _ = sock.send_to(&r, from).await;
        }
    });
    addr
}
