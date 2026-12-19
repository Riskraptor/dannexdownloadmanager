//! Torrents the service has already (#44), against the lab server's fake services: each service
//! says which torrents it holds (Real-Debrid can't), a check that takes too long gives up in time
//! (AllDebrid's magnet it added is then taken away), a cached torrent is ready at once through the
//! service, and it plays while it downloads: from the service's link with ranges (seeking), or,
//! when the link can't seek, from the disk as it comes. No real account, no sign-in.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_debrid::cache::Cached;
use mdm_debrid::torrents::{Order, RemoteTorrent};
use mdm_debrid::{Account, Credential, Debrid, Http, ServiceKind, Services};
use mdm_engine::Options;
use mdm_engine::download::State;
use mdm_labserver::{Config, LabServer, content, debrid::seed};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use url::Url;

/// Cached torrents' hashes (`ca5e…`, one a test: the fake's list is shared by the tests running
/// at once), one the services haven't (`1234…`), one whose checks are slow (`f00d…`): 40 hex
/// digits each.
const CACHED: &str = "ca5e000000000000000000000000000000000001";
const CACHED_RUN: &str = "ca5e000000000000000000000000000000000004";
const CACHED_PLAY: &str = "ca5e000000000000000000000000000000000005";
const CACHED_DISK: &str = "ca5e000000000000000000000000000000000006";
const MISSING: &str = "1234000000000000000000000000000000000002";
const SLOW: &str = "f00d000000000000000000000000000000000003";

async fn setup(service: ServiceKind, faults: &str) -> (LabServer, Debrid) {
    let lab = LabServer::start(Config {
        faults: mdm_labserver::Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let base = Url::parse(&lab.url("/")).unwrap();
    let http = Arc::new(Http::new(&Options::default(), Services::at(&base)).unwrap());
    let d = Debrid::default();
    d.set_accounts(
        vec![Account {
            id: 7,
            service,
            credential: Credential::Token {
                token: "good".into(),
            },
        }],
        http,
    );
    (lab, d)
}

fn magnet(hash: &str) -> Url {
    format!("magnet:?xt=urn:btih:{hash}&dn=Lab%20Show")
        .parse()
        .unwrap()
}

/// The info hashes the fake accounts still hold.
async fn held(lab: &LabServer) -> Vec<String> {
    let body = reqwest::get(lab.url("/_debrid/torrents?hashes"))
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

const CHECKERS: [ServiceKind; 3] = [
    ServiceKind::TorBox,
    ServiceKind::Premiumize,
    ServiceKind::AllDebrid,
];

#[tokio::test]
async fn each_service_says_which_torrents_it_has() {
    let within = Duration::from_secs(3);
    for service in CHECKERS {
        let (lab, d) = setup(service, "").await;
        assert_eq!(d.cache_account(), Some((7, service)));
        match d.cached(7, &magnet(CACHED), within).await {
            // AllDebrid's check added it: the torrent continues from that id.
            Cached::Yes { transfer: Some(id) } => {
                assert_eq!(service, ServiceKind::AllDebrid);
                assert!(held(&lab).await.contains(&CACHED.to_owned()));
                d.discard(7, &id).await.unwrap();
                assert!(!held(&lab).await.contains(&CACHED.to_owned()));
            }
            Cached::Yes { transfer: None } => assert_ne!(service, ServiceKind::AllDebrid),
            other => panic!("{service:?}: {other:?}"),
        }
        assert_eq!(
            d.cached(7, &magnet(MISSING), within).await,
            Cached::No,
            "{service:?}"
        );
        // Nothing left on the account's list (AllDebrid's miss deleted at once).
        assert!(
            !held(&lab).await.contains(&MISSING.to_owned()),
            "{service:?}"
        );
    }
    // Real-Debrid can't say: the torrent goes as it always did.
    let (_lab, d) = setup(ServiceKind::RealDebrid, "").await;
    assert_eq!(d.cache_account(), None);
    assert_eq!(d.cached(7, &magnet(CACHED), within).await, Cached::Unknown);
}

#[tokio::test]
async fn a_slow_check_gives_up_in_time() {
    for service in CHECKERS {
        let (lab, d) = setup(service, "").await;
        let t = Instant::now();
        let c = d.cached(7, &magnet(SLOW), Duration::from_millis(300)).await;
        assert_eq!(c, Cached::Unknown, "{service:?}");
        assert!(t.elapsed() < Duration::from_millis(1500), "{service:?}");
        // AllDebrid's upload answers late, ready: nobody takes it, so it goes.
        tokio::time::sleep(Duration::from_millis(2600)).await;
        assert!(!held(&lab).await.contains(&SLOW.to_owned()), "{service:?}");
    }
}

/// `order` through the service until it ends; the snapshots on the way.
async fn run(d: &Debrid, order: Order) -> (RemoteTorrent, mdm_engine::Snapshot) {
    let t = RemoteTorrent::start(d, order);
    for _ in 0..600 {
        let s = t.snapshot();
        if matches!(s.state, State::Done | State::Failed | State::Cancelled) {
            return (t.clone(), s);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("not finished: {:?}", t.snapshot().events);
}

fn order(folder: &Path, hash: &str, transfer: Option<String>) -> Order {
    Order {
        account: 7,
        magnet: magnet(hash),
        transfer,
        folder: folder.to_owned(),
        wanted: None,
        written: Some(Vec::new()),
        net: Options {
            max_retries: 1,
            retry_delay: Duration::from_millis(50),
            ..Options::default()
        },
        // As the app asks: the first answer comes at once, the next ones later.
        poll: Duration::from_secs(5),
    }
}

/// The bytes the fake host gives for `name` of `size`.
fn expected(size: &str, name: &str, len: usize) -> Vec<u8> {
    let mut want = vec![0; len];
    content::fill(
        seed(&format!("hoster.test/file/{size}/{name}")),
        0,
        &mut want,
    );
    want
}

#[tokio::test]
async fn a_cached_torrent_is_ready_at_once_through_the_service() {
    for service in CHECKERS {
        let (lab, d) = setup(service, "").await;
        let dir = tempfile::tempdir().unwrap();
        let transfer = match d
            .cached(7, &magnet(CACHED_RUN), Duration::from_secs(3))
            .await
        {
            Cached::Yes { transfer } => transfer,
            other => panic!("{service:?}: {other:?}"),
        };
        let t0 = Instant::now();
        let (t, s) = run(&d, order(dir.path(), CACHED_RUN, transfer.clone())).await;
        assert_eq!(s.state, State::Done, "{service:?}: {:?}", s.error);
        // No wait at the service: done well before its first 5 s poll would have come.
        assert!(t0.elapsed() < Duration::from_secs(4), "{service:?}");
        let log: Vec<String> = s.events.iter().map(|e| e.text.clone()).collect();
        assert!(
            !log.iter().any(|e| e.contains("is downloading the torrent")),
            "{service:?}: {log:?}"
        );
        let video = std::fs::read(dir.path().join("Lab Show").join("video.mkv")).unwrap();
        assert_eq!(video, expected("2M", "video.mkv", 2 << 20), "{service:?}");
        // AllDebrid: the check's magnet is the one downloaded (nothing sent twice), and gone after.
        if let Some(id) = transfer {
            assert_eq!(t.transfer().as_ref(), Some(&id));
        }
        assert!(
            !held(&lab).await.contains(&CACHED_RUN.to_owned()),
            "{service:?}"
        );
    }
}

#[tokio::test]
async fn a_cached_torrent_plays_from_the_services_link_and_seeks() {
    for service in [ServiceKind::TorBox, ServiceKind::Premiumize] {
        // Slow enough that the player reads while the file downloads.
        let (_lab, d) = setup(service, "rate=1M").await;
        let dir = tempfile::tempdir().unwrap();
        let t = RemoteTorrent::start(&d, order(dir.path(), CACHED_PLAY, None));
        let files = loop {
            if let Some(f) = t.play_files() {
                break f;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert_eq!(files.len(), 2, "{service:?}");
        assert!(files[0].path.ends_with("video.mkv"));
        assert_eq!(t.seeks(0).await, Some(true), "{service:?}");
        let want = expected("2M", "video.mkv", 2 << 20);
        let mut r = t.open(0).await.unwrap();
        assert_eq!(r.seek(std::io::SeekFrom::End(0)).await.unwrap(), 2 << 20);
        // Straight to its last quarter, as a player seeking does: there at once.
        let from = 3 << 19;
        r.seek(std::io::SeekFrom::Start(from)).await.unwrap();
        let mut tail = vec![0; 4096];
        let t1 = Instant::now();
        r.read_exact(&mut tail).await.unwrap();
        assert!(t1.elapsed() < Duration::from_secs(1), "{service:?}");
        assert_eq!(tail, want[from as usize..from as usize + 4096]);
        // And back to its start.
        r.seek(std::io::SeekFrom::Start(0)).await.unwrap();
        let mut head = vec![0; 4096];
        r.read_exact(&mut head).await.unwrap();
        assert_eq!(head, want[..4096]);
        t.cancel();
    }
}

#[tokio::test]
async fn a_link_that_cant_seek_plays_from_the_disk_as_it_comes() {
    let (_lab, d) = setup(ServiceKind::TorBox, "rate=1M&no_range=true").await;
    let dir = tempfile::tempdir().unwrap();
    let t = RemoteTorrent::start(&d, order(dir.path(), CACHED_DISK, None));
    while t.play_files().is_none() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(t.seeks(0).await, Some(false));
    let mut r = t.open(0).await.unwrap();
    let mut all = Vec::new();
    r.read_to_end(&mut all).await.unwrap();
    assert_eq!(all, expected("2M", "video.mkv", 2 << 20));
    t.cancel();
}
