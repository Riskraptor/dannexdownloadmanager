//! Other servers with the same file, end to end (`mdm_engine::sources`): lab servers as the main
//! server and its mirrors (each its own server, named `main.test`, `m1.test`... through
//! `Options::hosts`), found from the main server's `Link: rel=duplicate` headers or a
//! MirrorBrain-like redirect, proven the same file, used beside the main address, and left out
//! when they lie, die or slow down; the file checked byte for byte.

use std::net::IpAddr;
use std::time::Duration;

use mdm_engine::download::State;
use mdm_engine::{Destination, Download, Error, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, LogEntry, content};
use reqwest::header::{self, HeaderMap};
use url::Url;

const SETTLE: Duration = Duration::from_secs(20);

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

/// `path` on `s` under the host name `host`.
fn at(s: &LabServer, host: &str, path: &str) -> String {
    format!("http://{host}:{}{path}", s.addr().port())
}

/// `/gen/{size}/f{seed}.bin?seed=…` on `s` as `host` (a name of its own: the downloads of
/// the tests running together are each other's "same file elsewhere" by name and size), with
/// more query pairs.
fn file(s: &LabServer, host: &str, size: &str, seed: u64, extra: &[(&str, String)]) -> Url {
    let mut u: Url = at(s, host, &format!("/gen/{size}/f{seed}.bin"))
        .parse()
        .unwrap();
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("seed", &seed.to_string());
        for (k, v) in extra {
            q.append_pair(k, v);
        }
    }
    u
}

fn opts() -> Options {
    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    Options {
        multi_source: true,
        retry_delay: Duration::from_millis(50),
        hosts: ["main.test", "m1.test", "m2.test", "m3.test", "red.test"]
            .iter()
            .map(|h| ((*h).to_owned(), vec![lo]))
            .collect(),
        ..Options::default()
    }
}

/// Downloads `url` into `dir` with `headers` and `opts`: the result and the download's log.
async fn download(
    url: Url,
    headers: HeaderMap,
    dir: &std::path::Path,
    opts: Options,
) -> (Result<u64, Error>, Vec<String>) {
    let dl = Download::start(
        Request {
            url,
            headers,
            dest: Destination::File(dir.join("data.bin")),
        },
        opts,
    );
    let mut events = Vec::new();
    loop {
        let snap = dl.snapshot();
        for e in &snap.events {
            if !events.contains(&e.text) {
                events.push(e.text.clone());
            }
        }
        if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (dl.wait().await.map(|o| o.size), events)
}

fn assert_content(dir: &std::path::Path, seed: u64, size: u64) {
    let data = std::fs::read(dir.join("data.bin")).unwrap();
    let mut want = vec![0; size as usize];
    content::fill(seed, 0, &mut want);
    assert!(data == want, "the file differs from seed {seed}");
}

/// Bytes the server sent of the file's ranges (206 answers).
fn ranged_bytes(log: &[LogEntry]) -> u64 {
    log.iter()
        .filter(|e| e.status == 206)
        .map(|e| e.bytes_sent)
        .sum()
}

/// The requests that carried more than a probe's sample (16 KiB; 32 KiB to be clear of it).
fn transfers(log: &[LogEntry]) -> usize {
    log.iter()
        .filter(|e| e.status == 206 && e.body_len > 32 << 10)
        .count()
}

fn has(events: &[String], text: &str) -> bool {
    events.iter().any(|e| e.contains(text))
}

/// The other servers the download joined.
fn joined(events: &[String]) -> usize {
    events
        .iter()
        .filter(|e| e.starts_with("Also downloading from"))
        .count()
}

/// A slow main server naming two fast mirrors (`Link: rel=duplicate`): they bring most of the
/// file, proven by the main server's samples (no hash), and never get the download's cookie,
/// login or referrer.
#[tokio::test]
async fn mirrors_named_by_the_server_bring_most_of_the_file() {
    let (main, m1, m2) = (
        server("rate=128K").await,
        server("rate=1M").await,
        server("rate=1M").await,
    );
    let dups = vec![
        ("dup", file(&m1, "m1.test", "16M", 41, &[]).to_string()),
        ("dup", file(&m2, "m2.test", "16M", 41, &[]).to_string()),
    ];
    let url = file(&main, "main.test", "16M", 41, &dups);
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, "sid=1".parse().unwrap());
    headers.insert(
        header::REFERER,
        "https://site.example/page".parse().unwrap(),
    );
    headers.insert(header::AUTHORIZATION, "Basic dTpw".parse().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, headers, dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 16 << 20);
    assert_content(dir.path(), 41, 16 << 20);
    assert_eq!(joined(&events), 2, "{events:?}");
    for s in [&main, &m1, &m2] {
        tokio::time::timeout(SETTLE, s.settled()).await.unwrap();
    }
    let (lm, l1, l2) = (main.log(), m1.log(), m2.log());
    assert!(
        transfers(&l1) > 0 && transfers(&l2) > 0,
        "both mirrors used"
    );
    assert!(
        ranged_bytes(&l1) + ranged_bytes(&l2) > ranged_bytes(&lm),
        "the mirrors brought most: {} + {} against {}",
        ranged_bytes(&l1),
        ranged_bytes(&l2),
        ranged_bytes(&lm)
    );
    for e in l1.iter().chain(&l2) {
        assert!(
            e.cookie.is_none() && e.referer.is_none() && e.authorization.is_none(),
            "a mirror got the download's credentials: {e:?}"
        );
        assert!(e.if_range.is_none(), "no validator of the main server's");
    }
    assert!(lm.iter().any(|e| e.cookie.as_deref() == Some("sid=1")));
}

/// A mirror with another file of the same size is caught by the samples and never used; the
/// others are.
#[tokio::test]
async fn a_mirror_with_another_file_of_the_same_size_is_never_used() {
    let (main, liar, good) = (
        server("rate=256K").await,
        server("").await,
        server("").await,
    );
    let dups = vec![
        ("dup", file(&liar, "m1.test", "8M", 99, &[]).to_string()),
        ("dup", file(&good, "m2.test", "8M", 42, &[]).to_string()),
    ];
    let url = file(&main, "main.test", "8M", 42, &dups);
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 8 << 20);
    assert_content(dir.path(), 42, 8 << 20);
    assert!(has(&events, "it has another file"), "{events:?}");
    tokio::time::timeout(SETTLE, liar.settled()).await.unwrap();
    assert_eq!(transfers(&liar.log()), 0, "only the probe asked the liar");
    assert!(transfers(&good.log()) > 0);
}

/// A mirror that dies mid-way (its answers cut, then refused) is left out; the download goes
/// on from the others and finishes.
#[tokio::test]
async fn a_mirror_that_dies_midway_is_left_out() {
    let (main, dying, good) = (
        server("rate=512K").await,
        server("die_after=3M&rate=2M").await,
        server("rate=2M").await,
    );
    let dups = vec![
        ("dup", file(&dying, "m1.test", "16M", 43, &[]).to_string()),
        ("dup", file(&good, "m2.test", "16M", 43, &[]).to_string()),
    ];
    let url = file(&main, "main.test", "16M", 43, &dups);
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 16 << 20);
    assert_content(dir.path(), 43, 16 << 20);
    let port = dying.addr().port();
    assert!(
        has(&events, &format!("Other server m1.test:{port}"))
            && has(&events, "not used for the rest of this download"),
        "{events:?}"
    );
}

/// A MirrorBrain-like redirector: the download's address redirects to a mirror, and the
/// redirect names the others and the file's SHA-256 (read by walking the redirect again). The
/// others are used, and the finished file is checked against the hash.
#[tokio::test]
async fn a_redirectors_mirrors_and_hash_are_used() {
    let (red, m1, m2, m3) = (
        server("").await,
        server("rate=512K").await,
        server("").await,
        server("").await,
    );
    let mut url: Url = at(&red, "red.test", "/mirrorbrain/8M/data.bin")
        .parse()
        .unwrap();
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("seed", "44");
        for (s, h) in [(&m1, "m1.test"), (&m2, "m2.test"), (&m3, "m3.test")] {
            q.append_pair("to", file(s, h, "8M", 44, &[]).as_str());
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 8 << 20);
    assert_content(dir.path(), 44, 8 << 20);
    assert!(has(&events, "Checksum verified (SHA-256)"), "{events:?}");
    assert_eq!(joined(&events), 2, "{events:?}");
    tokio::time::timeout(SETTLE, red.settled()).await.unwrap();
    let walked = red.log().iter().filter(|e| e.method == "HEAD").count();
    assert_eq!(walked, 1, "the redirect walked again once, with HEAD");
}

/// A mirror whose first answers pass for the file and whose later ones bring another (no hash):
/// the end's spot checks against the main server catch it, it is left out, and what it sent
/// comes again.
#[tokio::test]
async fn a_mirror_that_starts_lying_is_caught_at_the_end() {
    let (main, liar) = (server("rate=256K").await, server("lie_after=2").await);
    let dups = vec![("dup", file(&liar, "m1.test", "8M", 45, &[]).to_string())];
    let url = file(&main, "main.test", "8M", 45, &dups);
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 8 << 20);
    assert_content(dir.path(), 45, 8 << 20);
    assert!(
        has(&events, "its bytes differ from the main server's"),
        "{events:?}"
    );
}

/// With the main server's own hash, a mirror's damaged byte fails the file's check at the end:
/// the mirrors' parts come again from the main server and the file is right.
#[tokio::test]
async fn a_damaged_copy_fails_the_hash_and_comes_again_from_the_main_server() {
    let (main, damaged) = (
        server("rate=256K").await,
        server("corrupt_at=5000000").await,
    );
    let dups = [("dup", file(&damaged, "m1.test", "8M", 46, &[]).to_string())];
    let url = file(
        &main,
        "main.test",
        "8M",
        46,
        &[dups[0].clone(), ("digest", "sha256".into())],
    );
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 8 << 20);
    assert_content(dir.path(), 46, 8 << 20);
    // Unless a probe's sample fell on the damaged byte (then it was never used).
    assert!(
        has(
            &events,
            "the other servers' parts come again from the main server"
        ) || has(&events, "it has another file"),
        "{events:?}"
    );
}

/// Off (Options' switch), too small, or every mirror unusable: the main address alone, as
/// before.
#[tokio::test]
async fn the_main_address_alone_when_off_small_or_no_mirror_is_good() {
    let (main, m1) = (server("").await, server("").await);
    let dups = |size: &str| vec![("dup", file(&m1, "m1.test", size, 47, &[]).to_string())];
    // Off.
    let dir = tempfile::tempdir().unwrap();
    let off = Options {
        multi_source: false,
        ..opts()
    };
    let url = file(&main, "main.test", "4M", 47, &dups("4M"));
    let (res, events) = download(url, HeaderMap::new(), dir.path(), off).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 4 << 20);
    // Too small to look.
    let dir = tempfile::tempdir().unwrap();
    let url = file(&main, "main.test", "1M", 47, &dups("1M"));
    let (res, _) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap(), 1 << 20);
    tokio::time::timeout(SETTLE, m1.settled()).await.unwrap();
    assert!(m1.log().is_empty(), "never asked: {:?}", m1.log());
    // Every mirror unusable (a refusal, a web page, another size): the main address finishes.
    let (bad1, bad2) = (server("refuse=404").await, server("html=1").await);
    let dups = vec![
        ("dup", file(&bad1, "m1.test", "4M", 48, &[]).to_string()),
        ("dup", file(&bad2, "m2.test", "4M", 48, &[]).to_string()),
        ("dup", file(&m1, "m3.test", "5M", 48, &[]).to_string()),
    ];
    let url = file(&main, "main.test", "4M", 48, &dups);
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(url, HeaderMap::new(), dir.path(), opts()).await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 4 << 20);
    assert_content(dir.path(), 48, 4 << 20);
    assert!(!has(&events, "Also downloading"), "{events:?}");
    assert!(has(&events, "its file has another size"), "{events:?}");
}

/// Addresses the person gave for the file (`sources::Given`): used beside the main one, also when
/// other servers aren't looked for, once they are seen to have the same file; another version's
/// is left out and said.
#[tokio::test]
async fn given_addresses_are_compared_then_used() {
    let (main, good, other) = (
        server("rate=256K").await,
        server("").await,
        server("").await,
    );
    let given = vec![
        file(&other, "m1.test", "8M", 98, &[]),
        file(&good, "m2.test", "8M", 43, &[]),
    ];
    let dir = tempfile::tempdir().unwrap();
    let (res, events) = download(
        file(&main, "main.test", "8M", 43, &[]),
        HeaderMap::new(),
        dir.path(),
        Options {
            multi_source: false,
            finders: vec![std::sync::Arc::new(mdm_engine::sources::Given(given))],
            ..opts()
        },
    )
    .await;
    assert_eq!(res.unwrap_or_else(|e| panic!("{e}; {events:?}")), 8 << 20);
    assert_content(dir.path(), 43, 8 << 20);
    assert!(has(&events, "it has another file"), "{events:?}");
    assert_eq!(joined(&events), 1, "{events:?}");
    tokio::time::timeout(SETTLE, other.settled()).await.unwrap();
    assert_eq!(transfers(&other.log()), 0, "only the probe asked it");
    assert!(transfers(&good.log()) > 0);
}
