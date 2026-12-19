//! A file played while it downloads: what the player waits for comes next, wherever it is, and
//! the finished file is whole, byte for byte against the lab server's generator.

use std::path::PathBuf;
use std::time::{Duration, Instant};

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

fn start(url: String, dir: &std::path::Path, connections: u32) -> Download {
    Download::start(
        Request {
            url: url.parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.to_owned()),
        },
        Options {
            max_connections: connections,
            ..Options::default()
        },
    )
}

fn want(seed: u64, from: u64, len: usize) -> Vec<u8> {
    let mut v = vec![0; len];
    content::fill(seed, from, &mut v);
    v
}

/// Waits until `dl`'s file can be read from `at` for `len` bytes; how long that took.
async fn until_there(dl: &Download, at: u64, len: u64) -> Duration {
    let reading = dl.reading();
    let asked = Instant::now();
    while reading.there_from(at) < at + len {
        assert!(
            asked.elapsed() < Duration::from_secs(30),
            "the part at {at} never came: {:?}",
            dl.snapshot().segments
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    asked.elapsed()
}

async fn until_in(dl: &Download, bytes: u64) {
    let asked = Instant::now();
    while dl.snapshot().downloaded < bytes {
        assert!(asked.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The part file holds what `there_from` says it does.
fn read_part(dl: &Download, at: u64, len: usize) -> Vec<u8> {
    use std::io::{Read, Seek};
    let dest = dl.reading().file().unwrap();
    let part: PathBuf = mdm_engine::naming::part_paths(&dest)
        .into_iter()
        .find(|p| p.is_file())
        .expect("its part file");
    let mut f = std::fs::File::open(part).unwrap();
    f.seek(std::io::SeekFrom::Start(at)).unwrap();
    let mut v = vec![0; len];
    f.read_exact(&mut v).unwrap();
    v
}

/// 48 MiB at 4 x 2 MiB/s: six seconds in all. A player starts, reads the end first (an index
/// there), goes back to the start, then far on: each place comes in a fraction of that, and
/// what follows it goes on ahead of the player.
#[tokio::test(flavor = "multi_thread")]
async fn the_place_played_comes_first() {
    const SIZE: u64 = 48 << 20;
    const PART: u64 = 512 << 10;
    let s = server("rate=2M").await;
    let dir = tempfile::tempdir().unwrap();
    let dl = start(s.url("/gen/48M/film.mp4?seed=51"), dir.path(), 4);
    until_in(&dl, 1 << 20).await;
    let reading = dl.reading();
    assert_eq!(reading.size(), Some(SIZE));
    assert!(!reading.only_in_order());
    for at in [SIZE - PART, 0, 30 << 20] {
        reading.play_from(Some(at));
        let took = until_there(&dl, at, PART).await;
        assert!(took < Duration::from_secs(2), "{at}: {took:?}");
        assert!(read_part(&dl, at, PART as usize) == want(51, at, PART as usize));
    }
    // All connections bring what comes next: 4 MiB of it in about half a second, where one
    // connection alone needs two.
    let took = until_there(&dl, 30 << 20, 4 << 20).await;
    assert!(took < Duration::from_millis(1800), "{took:?}");
    assert!(reading.parts().len() >= 2);
    reading.play_from(None);
    let out = dl.wait().await.expect("it ends");
    assert!(std::fs::read(&out.path).unwrap() == want(51, 0, SIZE as usize));
}

/// A speed limit, and a line far quicker than it: a player that goes far ahead gets the next
/// seconds of the film at the limit's whole speed. (One connection was given all the rest of the
/// file, and brought it at its eighth of the limit: a film at three times its rate stood for
/// eight seconds and more after a seek.)
#[tokio::test(flavor = "multi_thread")]
async fn the_place_played_comes_first_under_a_speed_limit() {
    const LIMIT: u64 = 2 << 20;
    let s = server("").await;
    let dir = tempfile::tempdir().unwrap();
    let dl = start(s.url("/gen/64M/limited.mp4?seed=54"), dir.path(), 8);
    // Set while it runs, its connections' real paces measured by then; or from the start.
    dl.set_speed_limit(Some(LIMIT));
    until_in(&dl, 3 << 20).await;
    let reading = dl.reading();
    for at in [40u64 << 20, 20 << 20] {
        reading.play_from(Some(at));
        let first = until_there(&dl, at, 256 << 10).await;
        let more = first + until_there(&dl, at, 3 << 20).await;
        println!("{at}: the first part after {first:?}, 3 MiB after {more:?}");
        assert!(first < Duration::from_secs(2), "{at}: {first:?}");
        assert!(more < Duration::from_millis(3500), "{at}: {more:?}");
        assert!(read_part(&dl, at, 1 << 20) == want(54, at, 1 << 20));
    }
    dl.set_speed_limit(None);
    reading.play_from(None);
    let out = dl.wait().await.expect("it ends");
    assert!(std::fs::read(&out.path).unwrap() == want(54, 0, 64 << 20));
}

/// A server that ignores ranges sends the file once, from its start: a player that goes ahead
/// must not cost the one answer that brings it.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_without_ranges_goes_on_from_the_start() {
    let s = server("rate=4M&no_range=1").await;
    let dir = tempfile::tempdir().unwrap();
    let dl = start(s.url("/gen/8M/song.mp3?seed=52"), dir.path(), 4);
    until_in(&dl, 1 << 20).await;
    let reading = dl.reading();
    let mut lowest = u64::MAX;
    for _ in 0..20 {
        reading.play_from(Some(7 << 20));
        lowest = lowest.min(dl.snapshot().downloaded);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(lowest >= 1 << 20, "it began again: {lowest}");
    let out = dl.wait().await.expect("it ends");
    assert!(std::fs::read(&out.path).unwrap() == want(52, 0, 8 << 20));
}

/// A file played from its start to its end in many parts, with a seek now and then: whole.
#[tokio::test(flavor = "multi_thread")]
async fn seeking_about_leaves_the_file_whole() {
    const SIZE: u64 = 32 << 20;
    let s = server("rate=3M").await;
    let dir = tempfile::tempdir().unwrap();
    let dl = start(s.url("/gen/32M/about.mkv?seed=53"), dir.path(), 6);
    until_in(&dl, 1 << 20).await;
    let reading = dl.reading();
    for at in [20u64, 5, 31, 12, 3, 25, 0] {
        reading.play_from(Some((at << 20) + 77));
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let out = dl.wait().await.expect("it ends");
    assert!(std::fs::read(&out.path).unwrap() == want(53, 0, SIZE as usize));
    assert_eq!(reading.there_from(0), SIZE);
    assert_eq!(reading.parts(), [(0, SIZE)]);
}
