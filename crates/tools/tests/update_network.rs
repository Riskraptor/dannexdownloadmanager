//! Update now's download on slow and flaky networks, measured: the lab server (in-process) with
//! its faults (a slow line, latency, connections cut, connections gone quiet, an outage), and
//! the same 8 MiB file fetched three ways:
//! - one plain request (what an updater that just asks for the file does);
//! - 2.0.1's download: DDM's engine, one try, its default retries;
//! - today's (`mdm_tools::update::download`): the engine with more retries per connection, a try
//!   cut off by the network tried again (resuming), a try gone quiet stopped and resumed.
//!
//! It prints a table of times (or why each failed). Not run by default (minutes):
//! `cargo test -p mdm-tools --test update_network -- --ignored --nocapture`
//! (`MDM_UPDATE_NET_ONLY=outage`: only the profiles whose name has that). The quick checks that a
//! flaky network still finishes are mdm-tools' own unit tests (`update::tests`).

use std::path::Path;
use std::time::{Duration, Instant};

use mdm_labserver::{Config, LabServer, content};
use sha2::{Digest, Sha256};

const SIZE: u64 = 8 << 20;

/// The SHA-256 of the lab server's `/gen/<SIZE>?seed=<seed>`.
fn lab_sha256(seed: u64) -> [u8; 32] {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut at = 0;
    while at < SIZE {
        let n = ((SIZE - at) as usize).min(buf.len());
        content::fill(seed, at, &mut buf[..n]);
        hash.update(&buf[..n]);
        at += n as u64;
    }
    hash.finalize().into()
}

/// One plain request, the body written as it comes; a silence of 30 s ends it.
async fn plain(url: &str, path: &Path, expected: [u8; 32]) -> Result<(), String> {
    use std::io::Write;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let mut answer = client
        .get(url)
        .send()
        .await
        .and_then(|a| a.error_for_status())
        .map_err(|e| format!("request: {e}"))?;
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(30), answer.chunk()).await {
            Err(_) => return Err("silent for 30 s".into()),
            Ok(Err(e)) => return Err(format!("cut off: {e}")),
            Ok(Ok(None)) => break,
            Ok(Ok(Some(chunk))) => {
                hash.update(&chunk);
                file.write_all(&chunk).map_err(|e| e.to_string())?;
            }
        }
    }
    let got: [u8; 32] = hash.finalize().into();
    if got == expected {
        Ok(())
    } else {
        Err("incomplete".into())
    }
}

/// 2.0.1's download: the engine once, its default options.
async fn before(url: &str, path: &Path, expected: [u8; 32]) -> Result<(), String> {
    let opts = mdm_engine::Options {
        checksum: Some(mdm_engine::verify::Hash {
            algo: mdm_engine::verify::Algo::Sha256,
            value: expected.to_vec(),
        }),
        ..mdm_tools::net(mdm_engine::Proxy::None)
    };
    let url = url::Url::parse(url).map_err(|e| e.to_string())?;
    mdm_engine::fetch(url, path, opts, |_, _| {})
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Today's: `mdm_tools::update::download`, as Update now runs it.
async fn after(url: &str, path: &Path, expected: [u8; 32]) -> Result<String, String> {
    use mdm_tools::update::{Progress, STALL, TRIES, Try, download};
    let tries = std::sync::Mutex::new(0u32);
    let on = |t: Try| {
        if let Try::Starting(n) = t {
            *tries.lock().unwrap() = n;
        }
    };
    let net = mdm_tools::net(mdm_engine::Proxy::None);
    download(
        url,
        path,
        expected,
        &net,
        &Progress::default(),
        TRIES,
        STALL,
        &on,
    )
    .await
    .map(|_| format!("{} tr", tries.lock().unwrap()))
    .map_err(|e| e.to_string())
}

/// A network: its name, the URL's faults, and an outage (the server's bytes from this offset
/// held back for this many seconds once a run starts).
type Profile = (&'static str, &'static str, Option<(u64, u64)>);

fn secs(t: Instant) -> String {
    format!("{:.1} s", t.elapsed().as_secs_f64())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "minutes: measures the update's download on slow and flaky networks"]
async fn update_download_on_slow_and_flaky_networks() {
    // (name, the URL's faults, an outage: the server's bytes from this offset held back for this
    // long once the run starts).
    // MDM_UPDATE_NET_ONLY=outage: only the profiles whose name has this.
    let only = std::env::var("MDM_UPDATE_NET_ONLY").unwrap_or_default();
    let profiles: [Profile; 7] = [
        ("clean (local)", "", None),
        ("slow: 256 KB/s a connection", "rate=256K", None),
        ("slow + 500 ms latency", "rate=256K&latency_ms=500", None),
        ("cut every 512 KB", "rate=512K&drop_after=512K", None),
        (
            "half go quiet after 256 KB",
            "rate=512K&stall_every=2&stall_after=256K",
            None,
        ),
        ("90 s outage at 3 MB", "rate=512K", Some((3 << 20, 90))),
        ("4 min outage at 3 MB", "rate=512K", Some((3 << 20, 240))),
    ];
    let lab = std::sync::Arc::new(LabServer::start(Config::default()).await.unwrap());
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();
    for (i, (name, faults, outage)) in profiles.iter().enumerate() {
        if !name.contains(only.as_str()) {
            continue;
        }
        let mut cells = Vec::new();
        for way in ["plain", "before", "after"] {
            let seed = (i as u64) * 10 + cells.len() as u64 + 1;
            let url = lab.url(&format!("/gen/8M/update.bin?seed={seed}&{faults}"));
            let path = dir.path().join(format!("{i}-{way}.bin"));
            let expected = lab_sha256(seed);
            // The outage: held back from the start of each run, lifted after its time.
            let lifter = outage.map(|(at, secs)| {
                lab.set_faults(mdm_labserver::faults::Faults {
                    stall_at: Some(at),
                    ..Default::default()
                });
                let lab = lab.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(secs)).await;
                    lab.set_faults(Default::default());
                })
            });
            let t = Instant::now();
            let cell = match way {
                "plain" => plain(&url, &path, expected)
                    .await
                    .map(|_| secs(t))
                    .unwrap_or_else(|e| format!("FAILED after {} ({e})", secs(t))),
                "before" => before(&url, &path, expected)
                    .await
                    .map(|_| secs(t))
                    .unwrap_or_else(|e| format!("FAILED after {} ({e})", secs(t))),
                _ => after(&url, &path, expected)
                    .await
                    .map(|n| format!("{} ({n})", secs(t)))
                    .unwrap_or_else(|e| format!("FAILED after {} ({e})", secs(t))),
            };
            if let Some(l) = lifter {
                l.abort();
                lab.set_faults(Default::default());
            }
            println!("{name:<30} {way:<7} {cell}");
            cells.push(cell);
        }
        rows.push((name.to_string(), cells));
    }
    println!("\n| Network (8 MiB file) | One plain request | 2.0.1 (engine, one try) | Now |");
    println!("|---|---|---|---|");
    for (name, c) in &rows {
        println!("| {name} | {} | {} | {} |", c[0], c[1], c[2]);
    }
}
