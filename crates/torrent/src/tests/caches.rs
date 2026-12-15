//! Torrent cache websites in a magnet's lookup (`cache`): with Torrent settings' switch on, a
//! cached .torrent brings the file list while the peers are still asked; one that fails leaves
//! the peers' lookup as it was; off, nothing is sent.

use super::*;
use crate::cache::fake::FakeCache;

/// A tracker the session never contacts (offline), kept in the torrent built.
const TRACKER: &str = "https://tracker.example/announce";
const SEED: &str = "https://seed.example/files/";

/// Three files of a folder named `set`, its torrent and info hash.
async fn three_files(tmp: &Path) -> (PathBuf, Vec<u8>, String) {
    let src = tmp.join("seed").join("set");
    std::fs::create_dir_all(&src).unwrap();
    for (k, len) in [40_000usize, 20_001, 5_000].iter().enumerate() {
        let data: Vec<u8> = (0..*len).map(|i| ((i * 7 + k) % 251) as u8).collect();
        std::fs::write(src.join(format!("{k}.bin")), data).unwrap();
    }
    let torrent = make_torrent(&src).await;
    let hash = librqbit::torrent_from_bytes(&torrent)
        .unwrap()
        .info_hash
        .as_string();
    (src, torrent, hash)
}

/// A peer that takes connections and never answers: the peers' lookup never ends on its own.
async fn silent_peer() -> SocketAddr {
    let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((s, _)) = l.accept().await {
            held.push(s);
        }
    });
    addr
}

/// The files' names and sizes in name order: the torrent lists them in the order its folder was
/// read, which Windows sorts and Linux and macOS don't.
fn files(meta: &Meta) -> Vec<(String, u64)> {
    let mut all: Vec<(String, u64)> = meta
        .files
        .iter()
        .map(|f| (f.path.to_string_lossy().into_owned(), f.size))
        .collect();
    all.sort();
    all
}

fn names(meta: &Meta) -> Vec<String> {
    files(meta).into_iter().map(|(name, _)| name).collect()
}

/// The cache wins: its file, the same torrent, lists the files at once; the link's own
/// trackers, web seed, peers and selection are kept, as from the peers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cached_torrent_lists_a_magnets_files_at_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, torrent, hash) = three_files(tmp.path()).await;
    let cache = FakeCache::start(vec![torrent.clone()], Vec::new()).await;
    let peer = silent_peer().await;
    let t = Torrents::start(Config {
        caches: Some(vec![cache.template("ok")]),
        ..offline(&tmp.path().join("state"))
    })
    .await
    .unwrap();
    t.set_cache(true);
    let magnet = Source::Magnet(format!(
        "magnet:?xt=urn:btih:{hash}&dn=set&tr=https%3A%2F%2Ftracker.example%2Fannounce\
         &ws=https%3A%2F%2Fseed.example%2Ffiles%2F&x.pe={peer}&so=1"
    ));
    let lookup = Lookup::default();
    let t0 = std::time::Instant::now();
    let meta = t
        .metadata(&magnet, Duration::from_secs(30), Some(&lookup))
        .await
        .unwrap();
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
    assert_eq!(meta.info_hash, hash);
    assert_eq!(meta.name, "set");
    assert_eq!(
        files(&meta),
        [
            ("0.bin".to_owned(), 40_000),
            ("1.bin".to_owned(), 20_001),
            ("2.bin".to_owned(), 5_000)
        ]
    );
    // The same torrent: its info dictionary byte for byte.
    assert_eq!(
        librqbit::torrent_from_bytes(&meta.torrent)
            .unwrap()
            .info_hash
            .as_string(),
        hash
    );
    assert_eq!(trackers::listed(&meta.torrent), [TRACKER]);
    assert_eq!(webseed::listed(&meta.torrent), [SEED]);
    assert_eq!(meta.peers, [peer]);
    assert_eq!(meta.selected, Some(vec![1]));
    assert_eq!(lookup.status().cache, CacheAsk::Asking);
    assert_eq!(cache.asked().len(), 1);
    t.stop().await;
}

/// The cache fails (another torrent, a web page): the peers' answer is the file list, as
/// without it. Off, the cache is never asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cache_that_fails_leaves_the_peers_lookup_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, torrent, _) = three_files(tmp.path()).await;
    let (seeder, hash) = seeding(offline(&tmp.path().join("s1")), &torrent, &src).await;
    let elsewhere = tmp.path().join("other").join("set");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("x.bin"), b"another torrent").unwrap();
    let other = make_torrent(&elsewhere).await;
    let cache = FakeCache::start(vec![torrent.clone()], other).await;
    let t = Torrents::start(Config {
        caches: Some(vec![cache.template("wrong"), cache.template("html")]),
        ..offline(&tmp.path().join("s2"))
    })
    .await
    .unwrap();
    let magnet = Source::Magnet(format!(
        "magnet:?xt=urn:btih:{hash}&dn=set&tr=https%3A%2F%2Ftracker.example%2Fannounce\
         &x.pe={}",
        seeder.listen_addr().expect("seeder listens")
    ));
    // Off (as at start): from the peers, nothing sent to the cache.
    let lookup = Lookup::default();
    let meta = t
        .metadata(&magnet, Duration::from_secs(20), Some(&lookup))
        .await
        .unwrap();
    assert_eq!(names(&meta), ["0.bin", "1.bin", "2.bin"]);
    assert_eq!(lookup.status().cache, CacheAsk::Off);
    assert!(cache.asked().is_empty(), "{:?}", cache.asked());
    // On: asked, refused, and the peers' file list all the same.
    t.set_cache(true);
    let lookup = Lookup::default();
    let meta = t
        .metadata(&magnet, Duration::from_secs(20), Some(&lookup))
        .await
        .unwrap();
    assert_eq!(meta.info_hash, hash);
    assert_eq!(names(&meta), ["0.bin", "1.bin", "2.bin"]);
    assert_ne!(lookup.status().cache, CacheAsk::Off);
    t.stop().await;
    seeder.stop().await;
}

/// The cache has another torrent and the only peer never answers: the lookup goes on to its
/// time, as without the cache, and says the cache didn't have it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_cached_torrent_is_never_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, torrent, hash) = three_files(tmp.path()).await;
    let cache = FakeCache::start(Vec::new(), torrent).await;
    let peer = silent_peer().await;
    let t = Torrents::start(Config {
        caches: Some(vec![cache.template("wrong")]),
        ..offline(&tmp.path().join("state"))
    })
    .await
    .unwrap();
    t.set_cache(true);
    // Another hash than the cache's torrent's.
    let other = format!(
        "{}{}",
        &hash[..39],
        if hash.ends_with('0') { '1' } else { '0' }
    );
    let magnet = Source::Magnet(format!(
        "magnet:?xt=urn:btih:{other}&tr=https%3A%2F%2Ftracker.example%2Fannounce&x.pe={peer}"
    ));
    let lookup = Lookup::default();
    let t0 = std::time::Instant::now();
    let err = t
        .metadata(&magnet, Duration::from_secs(2), Some(&lookup))
        .await
        .unwrap_err();
    assert!(matches!(err, TorrentError::MetadataTimeout), "{err:?}");
    assert!(t0.elapsed() >= Duration::from_millis(1900), "it went on");
    assert_eq!(lookup.status().cache, CacheAsk::NotThere);
    assert_eq!(cache.asked().len(), 1);
    t.stop().await;
}
