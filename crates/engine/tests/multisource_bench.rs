//! Multi-source benchmarks (ignored: they take minutes): lab servers as a main server and its
//! mirrors, each scenario downloaded with Options' switch off (the main address alone, as
//! before) and on, three runs each, rotating; prints a table of medians, the bytes each server
//! sent and the end-to-end time (docs/bench/multisource-2026-11-28.md).
//!
//! `cargo test -p mdm-engine --release --test multisource_bench -- --ignored --nocapture`
//!
//! Also the real-network check, ignored too: an openSUSE file through MirrorCache (its mirrors
//! and hashes from the Metalink beside the file), its hash verified.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdm_engine::download::State;
use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, content};
use reqwest::header::HeaderMap;
use url::Url;

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn gen_url(s: &LabServer, host: &str, size: &str, seed: u64) -> String {
    format!(
        "http://{host}:{}/gen/{size}/b{seed}.bin?seed={seed}",
        s.addr().port()
    )
}

fn opts(on: bool) -> Options {
    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    Options {
        multi_source: on,
        hosts: ["main.test", "m1.test", "m2.test", "m3.test", "red.test"]
            .iter()
            .map(|h| ((*h).to_owned(), vec![lo]))
            .collect(),
        ..Options::default()
    }
}

/// One scenario: its servers (the main one first) and the address downloaded.
struct Scenario {
    name: &'static str,
    servers: Vec<LabServer>,
    url: Url,
    seed: u64,
    size: u64,
}

/// A main server (`main` faults) naming its mirrors (`Link: rel=duplicate`), each with its
/// faults and the seed it serves.
async fn named(
    name: &'static str,
    size: &str,
    seed: u64,
    main: &str,
    mirrors: &[(&str, u64)],
) -> Scenario {
    let m = server(main).await;
    let mut servers = vec![];
    let mut url: Url = gen_url(&m, "main.test", size, seed).parse().unwrap();
    for (k, (faults, s)) in mirrors.iter().enumerate() {
        let srv = server(faults).await;
        let host = format!("m{}.test", k + 1);
        url.query_pairs_mut()
            .append_pair("dup", &gen_url(&srv, &host, size, *s));
        servers.push(srv);
    }
    servers.insert(0, m);
    Scenario {
        name,
        servers,
        url,
        seed,
        size: content::parse_size(size).unwrap(),
    }
}

/// A MirrorBrain-like redirector to `mirrors` (the first is where it sends the download), the
/// file's SHA-256 on the redirect.
async fn redirected(name: &'static str, size: &str, seed: u64, mirrors: &[&str]) -> Scenario {
    let red = server("").await;
    let mut url: Url = format!(
        "http://red.test:{}/mirrorbrain/{size}/r{seed}.bin",
        red.addr().port()
    )
    .parse()
    .unwrap();
    let mut servers = vec![red];
    url.query_pairs_mut().append_pair("seed", &seed.to_string());
    for (k, faults) in mirrors.iter().enumerate() {
        let srv = server(faults).await;
        let host = format!("m{}.test", k + 1);
        url.query_pairs_mut()
            .append_pair("to", &gen_url(&srv, &host, size, seed));
        servers.push(srv);
    }
    Scenario {
        name,
        servers,
        url,
        seed,
        size: content::parse_size(size).unwrap(),
    }
}

/// One run: the time from the start to the complete file, checked, the bytes each server sent
/// of the file (its ranges and whole answers), the log, and when other servers joined.
async fn run(sc: &Scenario, on: bool) -> (Duration, Vec<u64>, Vec<String>, Option<Duration>) {
    for s in &sc.servers {
        s.clear_log();
    }
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let wall = std::time::SystemTime::now();
    let dl = Download::start(
        Request {
            url: sc.url.clone(),
            headers: HeaderMap::new(),
            dest: Destination::File(dir.path().join("f.bin")),
        },
        opts(on),
    );
    let (events, joined) = loop {
        let snap = dl.snapshot();
        if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
            let joined = snap
                .events
                .iter()
                .find(|e| e.text.starts_with("Also downloading"))
                .and_then(|e| e.at.duration_since(wall).ok());
            break (
                snap.events.into_iter().map(|e| e.text).collect::<Vec<_>>(),
                joined,
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let res = dl.wait().await;
    let took = started.elapsed();
    res.unwrap_or_else(|e| panic!("{}: {e}; {events:?}", sc.name));
    let data = std::fs::read(dir.path().join("f.bin")).unwrap();
    let mut want = vec![0u8; sc.size as usize];
    content::fill(sc.seed, 0, &mut want);
    assert!(data == want, "{}: the file differs", sc.name);
    for s in &sc.servers {
        tokio::time::timeout(Duration::from_secs(20), s.settled())
            .await
            .unwrap();
    }
    let sent = sc
        .servers
        .iter()
        .map(|s| {
            s.log()
                .iter()
                .filter(|e| matches!(e.status, 200 | 206))
                .map(|e| e.bytes_sent)
                .sum()
        })
        .collect();
    (took, sent, events, joined)
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn mib(b: u64) -> String {
    format!("{:.1}", b as f64 / (1 << 20) as f64)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "benchmark: minutes; run by hand"]
async fn multisource_scenarios() {
    let fast = "rate=4M&max_conns=4";
    let scenarios = vec![
        named(
            "32 MiB, main server: 2 connections at 1 MB/s; 3 mirrors: 4 connections at 4 MB/s",
            "32M",
            71,
            "rate=1M&max_conns=2",
            &[(fast, 71), (fast, 71), (fast, 71)],
        )
        .await,
        named(
            "the same, one mirror with another file of the same size",
            "32M",
            72,
            "rate=1M&max_conns=2",
            &[(fast, 999), (fast, 72), (fast, 72)],
        )
        .await,
        named(
            "the same, one mirror dies after 8 MiB",
            "32M",
            73,
            "rate=1M&max_conns=2",
            &[("rate=4M&max_conns=4&die_after=8M", 73), (fast, 73), (fast, 73)],
        )
        .await,
        named(
            "64 MiB, a fast main server (4 MB/s a connection), 3 slow mirrors (256 KB/s)",
            "64M",
            74,
            "rate=4M",
            &[("rate=256K", 74), ("rate=256K", 74), ("rate=256K", 74)],
        )
        .await,
        redirected(
            "16 MiB via a redirector (hash on the redirect): one connection at 512 KB/s, 2 mirrors at 4 MB/s",
            "16M",
            75,
            &["rate=512K&max_conns=1", fast, fast],
        )
        .await,
        named(
            "64 MiB, every answer 300 ms late, 1 MB/s a connection; 2 mirrors 30 ms late, 2 MB/s",
            "64M",
            76,
            "latency_ms=300&rate=1M",
            &[("latency_ms=30&rate=2M", 76), ("latency_ms=30&rate=2M", 76)],
        )
        .await,
    ];
    println!(
        "\n| scenario | before (main alone), median ms (runs) | after (other servers), median ms (runs) | before / after | other servers joined after, ms (runs) | MiB from each server, after (main first) |"
    );
    println!("|---|---|---|---|---|---|");
    for sc in &scenarios {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut last_sent = Vec::new();
        let mut last_events = Vec::new();
        let mut joined = Vec::new();
        for round in 0..3 {
            // Rotating which goes first.
            for on in if round % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let (t, sent, events, j) = run(sc, on).await;
                if on {
                    after.push(t);
                    joined.push(j.map_or("-".to_owned(), |d| d.as_millis().to_string()));
                    last_sent = sent;
                    last_events = events;
                } else {
                    before.push(t);
                }
            }
        }
        let list = |v: &[Duration]| {
            v.iter()
                .map(|d| d.as_millis().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (b, a) = (median(before.clone()), median(after.clone()));
        println!(
            "| {} | {} ({}) | {} ({}) | {:.2}x | {} | {} |",
            sc.name,
            b.as_millis(),
            list(&before),
            a.as_millis(),
            list(&after),
            b.as_secs_f64() / a.as_secs_f64(),
            joined.join(", "),
            last_sent
                .iter()
                .map(|b| mib(*b))
                .collect::<Vec<_>>()
                .join(" / ")
        );
        eprintln!("  {}: {:?}", sc.name, last_events);
    }
}

/// A public MirrorCache-served openSUSE file (18 MB, published 2018): its Metalink beside it
/// names mirrors with the file's hashes and piece hashes; the download finds them, uses those
/// that prove the same file, and verifies the file's SHA-512. Polite: one download, two small
/// ranges per mirror looked at. On a line fast enough to bring the file before the search ends
/// (a few seconds), nothing is left for the mirrors: said, not failed.
#[tokio::test]
#[ignore = "real network: download.opensuse.org and its mirrors"]
async fn a_mirrorcache_file_from_its_mirrors_with_its_hash_verified() {
    let url: Url = "https://download.opensuse.org/distribution/leap/15.6/repo/oss/noarch/baekmuk-bitmap-fonts-2.1-1.22.noarch.rpm"
        .parse()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let dl = Download::start(
        Request {
            url,
            headers: HeaderMap::new(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        Options {
            multi_source: true,
            ..Options::default()
        },
    );
    // Every event, as it comes (a long download's log keeps its last 50).
    let mut events: Vec<String> = Vec::new();
    loop {
        let snap = dl.snapshot();
        for e in &snap.events {
            if !events.contains(&e.text) {
                println!("{:>6} ms  {}", started.elapsed().as_millis(), e.text);
                events.push(e.text.clone());
            }
        }
        if matches!(snap.state, State::Done | State::Failed | State::Cancelled) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let done = dl.wait().await.unwrap_or_else(|e| panic!("{e}"));
    let took = started.elapsed();
    assert_eq!(done.size, 18_139_000);
    let found = events
        .iter()
        .any(|e| e.contains("server(s) with this file"));
    let used = events
        .iter()
        .any(|e| e.starts_with("Also downloading from"));
    println!("{took:?}; other servers found: {found}, used: {used}");
    if took > Duration::from_secs(15) {
        assert!(found, "mirrors found");
    }
    if used {
        assert!(
            events.iter().any(|e| e.starts_with("Checksum verified")),
            "the hash verified"
        );
    }
}
