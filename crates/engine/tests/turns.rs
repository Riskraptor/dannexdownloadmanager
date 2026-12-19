//! A server that takes only so many connections from one person, and several of DDM's downloads
//! from it at once (`HostLimits`, `download::turns`).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::hosts::HostLimits;
use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, content};

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn start(s: &LabServer, dir: &Path, path: &str, connections: u32, l: &Arc<HostLimits>) -> Download {
    Download::start(
        Request {
            url: s.url(path).parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.to_owned()),
        },
        Options {
            max_connections: connections,
            // A download that only counts its failures ends long before the other one does.
            max_retries: 2,
            retry_delay: Duration::from_millis(20),
            host_limits: Some(l.clone()),
            ..Options::default()
        },
    )
}

async fn got(d: &Download, n: u64) {
    let by = Instant::now() + Duration::from_secs(20);
    while d.snapshot().downloaded < n {
        assert!(Instant::now() < by, "{:?}", d.snapshot().events);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn whole(path: &Path, seed: u64, len: u64) {
    let mut want = vec![0; len as usize];
    content::fill(seed, 0, &mut want);
    assert!(std::fs::read(path).unwrap() == want, "{}", path.display());
}

/// The server takes one connection: the second download waits for the first to end, and fails no
/// more.
#[tokio::test]
async fn a_download_waits_while_another_has_the_servers_only_connection() {
    let s = server("rate=1M&max_conns=1").await;
    let dir = tempfile::tempdir().unwrap();
    let limits = Arc::new(HostLimits::default());
    let one = start(&s, dir.path(), "/gen/2M/one.bin?seed=1", 1, &limits);
    got(&one, 64 << 10).await;
    let two = start(&s, dir.path(), "/gen/64K/two.bin?seed=2", 4, &limits);
    let first = one.wait().await.expect("the first goes on undisturbed");
    let second = two.wait().await.expect("the second comes after it");
    whole(&first.path, 1, 2 << 20);
    whole(&second.path, 2, 64 << 10);
    assert_eq!(limits.held("127.0.0.1"), 0);
}

/// The first download has all four of the server's connections: it gives one up for the second,
/// which is in long before the first ends.
#[tokio::test]
async fn a_download_with_many_connections_gives_one_up_for_another() {
    let s = server("rate=1M&max_conns=4").await;
    let dir = tempfile::tempdir().unwrap();
    let limits = Arc::new(HostLimits::default());
    let big = start(&s, dir.path(), "/gen/24M/big.bin?seed=3", 4, &limits);
    got(&big, 2 << 20).await;
    let small = start(&s, dir.path(), "/gen/256K/small.bin?seed=4", 1, &limits);
    let small = small.wait().await.expect("it gets one");
    assert!(
        big.snapshot().downloaded < 20 << 20,
        "before the big one ends"
    );
    let big = big.wait().await.expect("and the big one goes on");
    whole(&small.path, 4, 256 << 10);
    whole(&big.path, 3, 24 << 20);
    let cap = limits.cap("127.0.0.1");
    assert!(
        cap.is_none_or(|c| c >= 3),
        "never thought lower than it is: {cap:?}"
    );
}
