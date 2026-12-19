//! The crawler end to end on this computer: a small DHT of nodes on loopback (one that only
//! routes, two that sample the torrents they track, one gone) and a real BitTorrent session
//! (librqbit, as DDM's torrents) seeding torrents of open films and public-domain music made
//! up for the test. The crawler walks the DHT, looks each sampled torrent's peers up, gets its
//! metadata from the session and indexes it; the searches find them. Legal content only.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::Route;
use mdm_search::bencode::{self, Out, Value};
use mdm_search::dht::{Dht, Rpc, Table};
use mdm_search::{Budget, Counters, Crawler, Filters, Id, Index, Order, Settings, Want};
use mdm_torrent::{Config, Phase, Torrents};
use tokio_util::sync::CancellationToken;

/// What a fake node does.
#[derive(Clone, Default)]
struct Behaviour {
    /// Answers `sample_infohashes` with these (else error 204, as a node that doesn't know it).
    samples: Option<Vec<Id>>,
    /// The nodes it names in every answer.
    nodes: Vec<(Id, SocketAddrV4)>,
    /// The peers it gives for a hash.
    peers: HashMap<Id, SocketAddrV4>,
}

/// A DHT node on loopback answering as `b` says (updated through the handle).
async fn node(id: Id) -> (SocketAddrV4, Arc<Mutex<Behaviour>>) {
    let sock = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = match sock.local_addr().unwrap() {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!(),
    };
    let b = Arc::new(Mutex::new(Behaviour::default()));
    let behaviour = b.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf).await else {
                continue;
            };
            let Ok(q) = bencode::decode(&buf[..n]) else {
                continue;
            };
            let tid = q
                .get(b"t")
                .and_then(Value::bytes)
                .unwrap_or_default()
                .to_vec();
            let method = q
                .get(b"q")
                .and_then(Value::bytes)
                .unwrap_or_default()
                .to_vec();
            let args = q.get(b"a");
            // An answer (to the ping below) isn't a query.
            if q.get(b"y").and_then(Value::bytes) != Some(&b"q"[..]) {
                continue;
            }
            let b = behaviour.lock().unwrap().clone();
            let compact: Vec<u8> = b
                .nodes
                .iter()
                .flat_map(|(id, a)| {
                    let mut c = id.0.to_vec();
                    c.extend(a.ip().octets());
                    c.extend(a.port().to_be_bytes());
                    c
                })
                .collect();
            let mut r = vec![
                ("id".to_owned(), Out::bytes(id.0)),
                ("nodes".to_owned(), Out::Bytes(compact)),
            ];
            match method.as_slice() {
                b"sample_infohashes" => match &b.samples {
                    Some(s) => {
                        r.push(("interval".into(), Out::Int(60)));
                        r.push(("num".into(), Out::Int(s.len() as i64)));
                        r.push((
                            "samples".into(),
                            Out::Bytes(s.iter().flat_map(|h| h.0).collect()),
                        ));
                    }
                    None => {
                        let e = Out::dict([
                            (
                                "e",
                                Out::List(vec![Out::Int(204), Out::bytes("Method Unknown")]),
                            ),
                            ("t", Out::Bytes(tid)),
                            ("y", Out::bytes("e")),
                        ]);
                        let _ = sock.send_to(&e.encode(), from).await;
                        continue;
                    }
                },
                b"get_peers" => {
                    let hash = args
                        .and_then(|a| a.get(b"info_hash"))
                        .and_then(Value::bytes)
                        .and_then(Id::from_slice)
                        .unwrap_or_default();
                    r.push(("token".into(), Out::bytes("tk")));
                    if let Some(p) = b.peers.get(&hash) {
                        let mut c = p.ip().octets().to_vec();
                        c.extend(p.port().to_be_bytes());
                        r.push(("values".into(), Out::List(vec![Out::Bytes(c)])));
                    }
                }
                _ => {}
            }
            let reply = Out::dict([
                (
                    "r",
                    Out::Dict(r.into_iter().map(|(k, v)| (k.into_bytes(), v)).collect()),
                ),
                ("t", Out::Bytes(tid)),
                ("y", Out::bytes("r")),
            ]);
            let _ = sock.send_to(&reply.encode(), from).await;
        }
    });
    (addr, b)
}

/// A torrent of `dir`, made by librqbit.
async fn make_torrent(dir: &Path, name: &str) -> Vec<u8> {
    let spawner = mdm_torrent::librqbit::spawn_utils::BlockingSpawner::new(1);
    let made = mdm_torrent::librqbit::create_torrent(
        dir,
        mdm_torrent::librqbit::CreateTorrentOptions {
            name: Some(name),
            trackers: Vec::new(),
            piece_length: Some(16 * 1024),
        },
        &spawner,
    )
    .await
    .unwrap();
    made.as_bytes().unwrap().to_vec()
}

struct Seeded {
    hash: Id,
    name: &'static str,
}

/// The test's torrents, seeded by one session on loopback: two films with subtitles, and an
/// album whose file list alone is longer than a metadata piece (16 KiB).
async fn seed(root: &Path) -> (Torrents, Vec<Seeded>, SocketAddrV4) {
    let seeder = Torrents::start(Config {
        dht: false,
        offline: true,
        ..Config::new(root.join("state"))
    })
    .await
    .unwrap();
    let mut out = Vec::new();
    let sets: [(&'static str, Vec<(String, usize)>); 3] = [
        (
            "Sintel (test copy)",
            vec![
                ("Sintel.mp4".into(), 300_000),
                ("Sintel.en.srt".into(), 2_000),
            ],
        ),
        (
            "Big Buck Bunny (test copy)",
            vec![("big_buck_bunny_1080p.mp4".into(), 200_000)],
        ),
        (
            "Musopen Beethoven Complete Symphonies (test copy)",
            (0..300)
                .map(|i| {
                    (
                        format!(
                            "Disc {} - Track {i:03} - public domain recording, Musopen.flac",
                            i / 30
                        ),
                        64,
                    )
                })
                .collect(),
        ),
    ];
    for (name, files) in sets {
        let dir = root.join("seed").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (f, size) in &files {
            let bytes: Vec<u8> = (0..*size).map(|i| (i * 7 + f.len()) as u8).collect();
            std::fs::write(dir.join(f), bytes).unwrap();
        }
        let torrent = make_torrent(&dir, name).await;
        let hash = seeder
            .add(&torrent, &dir, None, Vec::new(), false)
            .await
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while seeder.stats(&hash).unwrap().phase != Phase::Finished {
            assert!(std::time::Instant::now() < deadline, "{name} never checked");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        out.push(Seeded {
            hash: Id::from_hex(&hash).unwrap(),
            name,
        });
    }
    let at = match seeder.listen_addr().expect("the seeder listens") {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(a) => SocketAddrV4::new(Ipv4Addr::LOCALHOST, a.port()),
    };
    (seeder, out, at)
}

/// A DHT on loopback: a router that doesn't sample, two sampling nodes (the second holds the
/// torrents' peers), a gone node and hashes nobody has.
async fn dht_with(seeded: &[Seeded], peer: SocketAddrV4) -> SocketAddrV4 {
    let (router, r) = node(Id::random()).await;
    let (sampler, s) = node(Id::random()).await;
    let (tracker, t) = node(Id::random()).await;
    let gone = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let gone_addr = match gone.local_addr().unwrap() {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!(),
    };
    drop(gone);
    let nobody = [Id::random(), Id::random()];
    r.lock().unwrap().nodes = vec![(Id::random(), sampler), (Id::random(), gone_addr)];
    {
        let mut s = s.lock().unwrap();
        s.samples = Some(vec![seeded[0].hash, nobody[0], seeded[1].hash]);
        s.nodes = vec![(Id::random(), tracker)];
    }
    {
        let mut t = t.lock().unwrap();
        t.samples = Some(vec![seeded[2].hash, nobody[1]]);
        t.nodes = vec![(Id::random(), sampler)];
        t.peers = seeded.iter().map(|x| (x.hash, peer)).collect();
    }
    router
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_crawler_indexes_what_the_dht_tracks_and_finds_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (seeder, seeded, peer) = seed(tmp.path()).await;
    let router = dht_with(&seeded, peer).await;

    let stop = CancellationToken::new();
    let counters = Arc::new(Counters::default());
    let budget = Arc::new(Budget::new(0));
    let rpc = Rpc::bind(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        &Route::Any,
        counters.clone(),
        budget.clone(),
        true,
        stop.clone(),
    )
    .await
    .unwrap();
    let dht = Arc::new(Dht::new(
        rpc,
        Table::new(Vec::new()),
        vec![router.to_string()],
    ));
    let index = Arc::new(Index::open(&tmp.path().join("search").join("index.sqlite")).unwrap());
    let nodes_file = tmp.path().join("search").join("nodes.json");
    let crawler = Crawler::start(
        dht.clone(),
        index.clone(),
        budget.clone(),
        Settings {
            want: Want::Names,
            fetchers: 3,
            lookup: 8,
            nodes_file: Some(nodes_file.clone()),
            ..Settings::default()
        },
        stop.clone(),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while index.totals().torrents < 3 {
        assert!(
            std::time::Instant::now() < deadline,
            "indexed {} of 3: {:?}",
            index.totals().torrents,
            counters.snapshot()
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let snap = counters.snapshot();
    assert!(
        snap.sampling_nodes >= 2 && snap.non_sampling_nodes >= 1,
        "{snap:?}"
    );
    assert_eq!(
        snap.indexed, 3,
        "the hashes nobody has aren't indexed: {snap:?}"
    );

    // While it crawls it answers other nodes as a BitTorrent client's node does: a ping, and a
    // get_peers whose torrent it then hears of.
    {
        let asker = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let ours = dht.rpc.local_addr().unwrap();
        let ours = SocketAddr::from((Ipv4Addr::LOCALHOST, ours.port()));
        let wanted = Id::random();
        let get_peers = Out::dict([
            (
                "a",
                Out::dict([
                    ("id", Out::bytes([7u8; 20])),
                    ("info_hash", Out::bytes(wanted.0)),
                ]),
            ),
            ("q", Out::bytes("get_peers")),
            ("t", Out::bytes("zz")),
            ("y", Out::bytes("q")),
        ]);
        asker.send_to(&get_peers.encode(), ours).await.unwrap();
        let mut buf = [0u8; 1500];
        let (n, _) = tokio::time::timeout(Duration::from_secs(5), asker.recv_from(&mut buf))
            .await
            .expect("an answer")
            .unwrap();
        let answer = bencode::decode(&buf[..n]).unwrap();
        assert_eq!(answer.get(b"y").and_then(Value::bytes), Some(&b"r"[..]));
        let r = answer.get(b"r").unwrap();
        assert!(r.get(b"token").is_some(), "a token for a later announce");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while counters.snapshot().heard_get_peers == 0 {
            assert!(std::time::Instant::now() < deadline, "heard nothing");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    // Each found by its words, its files with it.
    let f = Filters::default();
    let r = index.search("sintel", &f, Order::Relevance, false).unwrap();
    assert_eq!(r.hits.len(), 1);
    assert_eq!(r.hits[0].name, "Sintel (test copy)");
    let d = index.details(&r.hits[0].hash).unwrap();
    let mut paths: Vec<&str> = d.files.iter().map(|f| f.path.as_str()).collect();
    paths.sort();
    assert_eq!(paths, ["Sintel.en.srt", "Sintel.mp4"]);
    assert_eq!(d.hit.size, 302_000);
    let r = index
        .search("buck bunny", &f, Order::Relevance, false)
        .unwrap();
    assert_eq!(r.hits.len(), 1);
    // The album's names run past the first metadata piece: all of them came (its kind is of
    // all its files), and the index keeps the first ones (the rest come from its peers when it
    // is opened).
    let r = index
        .search("beethoven symphonies", &f, Order::Relevance, false)
        .unwrap();
    let album = index.details(&r.hits[0].hash).unwrap();
    assert_eq!(album.hit.files, 300);
    assert!(
        (5..=12).contains(&album.files.len()),
        "{}",
        album.files.len()
    );
    assert!(album.partial());
    assert_eq!(album.hit.kind, mdm_search::Kind::Audio);
    // Found by a file's name too (the first files' names: a torrent of thousands of files
    // isn't found by every one). The last kept file's track: the torrent's order of files is
    // the platform's listing of the folder it was made from (sorted on Windows only).
    let track = album.files[album.files.len() - 1]
        .path
        .split(" - ")
        .nth(1)
        .unwrap()
        .to_lowercase();
    let r = index.search(&track, &f, Order::Relevance, false).unwrap();
    assert_eq!(r.hits.len(), 1, "{track}");

    crawler.stop().await;
    let saved = Dht::load(&nodes_file, true);
    assert!(!saved.is_empty(), "the nodes are kept for the next start");

    // On demand: the whole metadata of one, checked against its hash, replaces the start.
    let stop2 = CancellationToken::new();
    let rpc = Rpc::bind(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        &Route::Any,
        counters.clone(),
        budget.clone(),
        true,
        stop2.clone(),
    )
    .await
    .unwrap();
    let dht = Dht::new(rpc, Table::new(saved), vec![router.to_string()]);
    let sintel = seeded
        .iter()
        .find(|s| s.name.starts_with("Sintel"))
        .unwrap();
    let got =
        mdm_search::fetch::metadata(&dht, sintel.hash, None, 8, Want::Whole, &budget, &counters)
            .await;
    let got = got.got.expect("Sintel's metadata");
    assert!(got.verified);
    index
        .add(&sintel.hash, &got.torrent, true, 1, None)
        .unwrap();
    assert!(index.details(&sintel.hash).unwrap().hit.verified);
    stop2.cancel();
    seeder.stop().await;
}
