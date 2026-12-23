//! The number of connections changed while a download runs (`Download::set_connections`): more
//! open beside those there, fewer stay, and the file comes whole without a stop.

use mdm_engine::download::{ConnStatus, State};

use super::*;

fn start(s: &LabServer, path: &str, connections: u32) -> (tempfile::TempDir, Download) {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        max_connections: connections,
        ..fast_opts()
    };
    (dir, Download::start(req, opts))
}

fn receiving(dl: &Download) -> usize {
    let snap = dl.snapshot();
    let on = |c: &&mdm_engine::download::ConnView| matches!(c.status, ConnStatus::Receiving);
    snap.connections.iter().filter(on).count()
}

/// Waits until the connections that receive are as `wanted` says.
async fn until(dl: &Download, what: &str, wanted: impl Fn(usize) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !wanted(receiving(dl)) {
        let snap = dl.snapshot();
        assert!(
            std::time::Instant::now() < deadline
                && !matches!(snap.state, State::Done | State::Failed),
            "{what}: {:?}, {} bytes, {:?}",
            snap.connections,
            snap.downloaded,
            snap.events
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn whole(s: &LabServer, dl: Download, seed: u64, size: usize) -> Vec<LogEntry> {
    s.set_faults(Faults::default());
    let out = dl.wait().await.expect("download succeeds");
    let mut want = vec![0; size];
    content::fill(seed, 0, &mut want);
    assert!(std::fs::read(&out.path).unwrap() == want, "content");
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    s.log()
}

#[tokio::test]
async fn more_connections_open_beside_those_there() {
    let s = server("rate=512K").await;
    let (_dir, dl) = start(&s, "/gen/24M/a.bin?seed=71", 2);
    until(&dl, "two at first", |n| n == 2).await;
    dl.set_connections(6);
    until(&dl, "six", |n| n == 6).await;
    // Those there went on: none was asked again.
    let first = dl.snapshot().connections;
    assert!(first.iter().all(|c| c.id < 6), "{first:?}");
    whole(&s, dl, 71, 24 << 20).await;
}

#[tokio::test]
async fn one_connection_becomes_several() {
    let s = server("rate=512K").await;
    let (_dir, dl) = start(&s, "/gen/24M/a.bin?seed=72", 1);
    until(&dl, "one at first", |n| n == 1).await;
    dl.set_connections(4);
    until(&dl, "four", |n| n == 4).await;
    let log = whole(&s, dl, 72, 24 << 20).await;
    assert!(max_concurrent(&log) >= 4);
}

#[tokio::test]
async fn fewer_connections_go_on_with_all_of_the_file() {
    let s = server("rate=512K").await;
    let (_dir, dl) = start(&s, "/gen/24M/a.bin?seed=73", 8);
    until(&dl, "eight at first", |n| n == 8).await;
    dl.set_connections(3);
    until(&dl, "three", |n| n == 3).await;
    // And it stays so: none is opened in the place of one told to end.
    let before = dl.snapshot().downloaded;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    assert!(receiving(&dl) <= 3, "{:?}", dl.snapshot().connections);
    assert!(dl.snapshot().downloaded > before, "it goes on");
    // Up again: to what is wanted then.
    dl.set_connections(5);
    until(&dl, "five", |n| n == 5).await;
    whole(&s, dl, 73, 24 << 20).await;
}

/// A server without ranges brings the file on its first answer: a number changes nothing there,
/// and the first connection is never the one told to end.
#[tokio::test]
async fn a_server_without_ranges_keeps_its_one_connection() {
    let s = server("rate=1M&no_range=true").await;
    let (_dir, dl) = start(&s, "/gen/4M/a.bin?seed=74", 4);
    until(&dl, "one", |n| n == 1).await;
    // Known to have none before `whole` gives the server its ranges back: a range asked for
    // after that would be answered, and the file shared out.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while dl.snapshot().resumable != Some(false) {
        assert!(std::time::Instant::now() < deadline, "never learned");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    dl.set_connections(8);
    dl.set_connections(1);
    let log = whole(&s, dl, 74, 4 << 20).await;
    let whole_answers = log
        .iter()
        .filter(|e| e.status == 200 && e.bytes_sent >= 4 << 20);
    assert_eq!(whole_answers.count(), 1);
}
