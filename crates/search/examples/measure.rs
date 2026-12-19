//! What crawling the DHT costs and gives on this computer and line: runs the crawler for a
//! while within a budget and prints, every half minute, a JSON line of its counters, the
//! index's size, and how many results the probes (legal content only: open films, Linux
//! distributions, public-domain works) find. CPU time and memory are read from outside (the
//! process id is printed first).
//!
//! `cargo run -p mdm-search --example measure -- --minutes 60 --rate 48000 --out <dir>
//!  [--want names|whole] [--fetchers 6] [--port 0]`

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::Route;
use mdm_search::dht::{self, Dht, Rpc, Table};
use mdm_search::{Budget, Counters, Crawler, Filters, Index, Order, Settings, Want};
use tokio_util::sync::CancellationToken;

const PROBES: &[&str] = &[
    "big buck bunny",
    "sintel",
    "tears of steel",
    "elephants dream",
    "cosmos laundromat",
    "spring blender",
    "ubuntu",
    "debian",
    "fedora",
    "linux mint",
    "archlinux",
    "freebsd",
    "kali linux",
    "night of the living dead",
    "librivox",
    "public domain",
    "creative commons",
    "musopen",
    "nasa",
    "wikipedia",
];

/// A line of the measurements: printed, and kept in the output folder's `measure.jsonl`. A
/// failed print (a console gone) never stops the run.
fn emit(_format: &str, v: serde_json::Value) {
    use std::io::Write;
    let line = v.to_string();
    let _ = writeln!(std::io::stdout(), "{line}");
    if let Some(dir) = OUT.get()
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("measure.jsonl"))
    {
        let _ = writeln!(f, "{line}");
    }
}

static OUT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let minutes: u64 = arg(&args, "--minutes")
        .and_then(|m| m.parse().ok())
        .unwrap_or(30);
    let rate: u64 = arg(&args, "--rate")
        .and_then(|m| m.parse().ok())
        .unwrap_or(48_000);
    let fetchers: usize = arg(&args, "--fetchers")
        .and_then(|m| m.parse().ok())
        .unwrap_or(6);
    let port: u16 = arg(&args, "--port")
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    let lookup: u32 = arg(&args, "--lookup")
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    // `--walkers 2 --serve 0`: the crawl as DDM 2.2 ran it (two walkers, read-only), to compare.
    let walkers: usize = arg(&args, "--walkers")
        .and_then(|m| m.parse().ok())
        .unwrap_or(mdm_search::crawler::WALKERS);
    let serve = arg(&args, "--serve").as_deref() != Some("0");
    let want = match arg(&args, "--want").as_deref() {
        Some("whole") => Want::Whole,
        _ => Want::Names,
    };
    let out = std::path::PathBuf::from(arg(&args, "--out").expect("--out <dir>"));
    std::fs::create_dir_all(&out).unwrap();
    let _ = OUT.set(out.clone());
    emit(
        "{}",
        serde_json::json!({"pid": std::process::id(), "minutes": minutes, "rate": rate,
            "want": format!("{want:?}"), "fetchers": fetchers, "lookup": lookup,
            "walkers": walkers, "serve": serve}),
    );

    let stop = CancellationToken::new();
    let counters = Arc::new(Counters::default());
    let budget = Arc::new(Budget::new(rate));
    let rpc = Rpc::bind(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        &Route::Any,
        counters.clone(),
        budget.clone(),
        false,
        stop.clone(),
    )
    .await
    .expect("UDP socket");
    let nodes_file = out.join("nodes.json");
    let saved = Dht::load(&nodes_file, false);
    let dht = Arc::new(Dht::new(
        rpc,
        Table::new(saved),
        dht::BOOTSTRAP.iter().map(|s| s.to_string()).collect(),
    ));
    let t0 = Instant::now();
    let nodes = dht.bootstrap().await;
    emit(
        "{}",
        serde_json::json!({"bootstrap_nodes": nodes, "secs": t0.elapsed().as_secs_f64()}),
    );
    let index = Arc::new(Index::open(&out.join("index.sqlite")).expect("index"));
    let crawler = Crawler::start(
        dht.clone(),
        index.clone(),
        budget,
        Settings {
            max_disk: 2 << 30,
            want,
            fetchers,
            lookup,
            walkers,
            serve,
            nodes_file: Some(nodes_file),
        },
        stop.clone(),
    );
    // As the app does: as many fetches at once as the share keeps busy (`--fetchers` the most;
    // `--fixed` keeps them all, as DDM 2.2 did).
    if !args.iter().any(|a| a == "--fixed") {
        crawler.set_rate(rate);
    }
    let mut first_hit: Vec<Option<f64>> = vec![None; PROBES.len()];
    let end = t0 + Duration::from_secs(minutes * 60);
    while Instant::now() < end {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let secs = t0.elapsed().as_secs_f64();
        let snap = crawler.counters().snapshot();
        let totals = index.totals();
        let mut probes = serde_json::Map::new();
        let mut search_ms: f64 = 0.0;
        for (i, p) in PROBES.iter().enumerate() {
            let t = Instant::now();
            let r = index
                .search(p, &Filters::default(), Order::Relevance, false)
                .unwrap_or_default();
            search_ms = search_ms.max(t.elapsed().as_secs_f64() * 1000.0);
            if r.total > 0 && first_hit[i].is_none() {
                first_hit[i] = Some(secs);
            }
            probes.insert((*p).to_owned(), serde_json::json!(r.total));
        }
        emit(
            "{}",
            serde_json::json!({
                "secs": secs.round(),
                "counters": snap,
                "nodes": dht.nodes(),
                "waiting": crawler.waiting(),
                "index_torrents": totals.torrents,
                "index_bytes": totals.bytes,
                "slowest_probe_ms": search_ms,
                "probes": probes,
            }),
        );
    }
    let secs = t0.elapsed().as_secs_f64();
    let s = crawler.counters().snapshot();
    // How long its tasks take to end (what a search asked meanwhile waited for, when the app's
    // loop waited for it).
    let stopping = Instant::now();
    crawler.stop().await;
    let stop_ms = stopping.elapsed().as_millis() as u64;
    let totals = index.totals();
    let per_hour = |n: u64| n as f64 * 3600.0 / secs;
    let hits: serde_json::Map<String, serde_json::Value> = PROBES
        .iter()
        .zip(&first_hit)
        .map(|(p, f)| ((*p).to_owned(), serde_json::json!(f)))
        .collect();
    let mut examples = serde_json::Map::new();
    for p in PROBES {
        let r = index
            .search(p, &Filters::default(), Order::Relevance, false)
            .unwrap_or_default();
        let names: Vec<String> = r.hits.iter().take(3).map(|h| h.name.clone()).collect();
        if !names.is_empty() {
            examples.insert((*p).to_owned(), serde_json::json!(names));
        }
    }
    emit(
        "{}",
        serde_json::json!({
            "summary": {
                "secs": secs.round(),
                "stop_ms": stop_ms,
                "bytes_total": s.bytes(),
                "bytes_per_sec": s.bytes() as f64 / secs,
                "udp_bytes": s.udp_in + s.udp_out,
                "tcp_bytes": s.tcp_in + s.tcp_out,
                "torrents_per_hour": per_hour(s.indexed),
                "samples_per_hour": per_hour(s.samples),
                "new_hashes_per_hour": per_hour(s.new_hashes),
                "bytes_per_torrent": s.bytes() as f64 / s.indexed.max(1) as f64,
                "metadata_read_per_torrent": s.metadata_bytes as f64 / s.fetched.max(1) as f64,
                "metadata_whole_per_torrent": s.metadata_whole as f64 / s.fetched.max(1) as f64,
                "lookups_with_peers": s.with_peers as f64 / s.lookups.max(1) as f64,
                "peers_connect_rate": s.peers_connected as f64 / s.peers_tried.max(1) as f64,
                "fetch_success": s.fetched as f64 / s.lookups.max(1) as f64,
                "sampling_share": s.sampling_nodes as f64
                    / (s.sampling_nodes + s.non_sampling_nodes).max(1) as f64,
                "reply_rate": s.replies as f64 / s.queries.max(1) as f64,
                "index_torrents": totals.torrents,
                "index_bytes": totals.bytes,
                "index_bytes_per_torrent": totals.bytes as f64 / totals.torrents.max(1) as f64,
                "first_hit_secs": hits,
                "examples": examples,
            }
        }),
    );
}
