//! Connection robustness benchmarks (ignored: they take a minute or two): the lab server in the
//! situations a real one goes through, each download timed end to end and checked byte for byte,
//! three runs each; prints a table of medians. Only the engine's public API: the same file runs
//! against an older engine for before-and-after numbers.
//!
//! `cargo test -p mdm-engine --release --test connections_bench -- --ignored --nocapture`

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

/// What happens to the server while the download runs.
enum Then {
    /// Nothing.
    Stays,
    /// After this long, its faults become these.
    After(Duration, &'static str),
}

struct Case {
    name: &'static str,
    faults: &'static str,
    then: Then,
    size_mib: u64,
}

/// One download of `case` from a fresh lab server: its time, the file checked.
async fn run(case: &Case, seed: u64) -> Duration {
    let s = std::sync::Arc::new(server(case.faults).await);
    let dir = tempfile::tempdir().unwrap();
    let url = s.url(&format!("/gen/{}M/f.bin?seed={seed}", case.size_mib));
    let started = Instant::now();
    let dl = Download::start(
        Request {
            url: url.parse().unwrap(),
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        Options {
            retry_delay: Duration::from_millis(300),
            ..Options::default()
        },
    );
    if let Then::After(after, faults) = case.then {
        let (s2, f) = (s.clone(), Faults::parse(faults).unwrap());
        tokio::spawn(async move {
            tokio::time::sleep(after).await;
            s2.set_faults(f);
        });
    }
    let out = dl.wait().await.expect("the download ends whole");
    let took = started.elapsed();
    let mut want = vec![0; (case.size_mib << 20) as usize];
    content::fill(seed, 0, &mut want);
    assert!(std::fs::read(&out.path).unwrap() == want, "{}", case.name);
    took
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a benchmark: minutes; run with --ignored --nocapture"]
async fn connection_robustness_benchmark() {
    let cases = [
        Case {
            name: "steady, 2 MB/s a connection",
            faults: "rate=2M",
            then: Then::Stays,
            size_mib: 48,
        },
        Case {
            name: "busy for 3 s (503 beyond 2), then free",
            faults: "rate=1M&max_conns=2",
            then: Then::After(Duration::from_secs(3), "rate=1M"),
            size_mib: 48,
        },
        Case {
            name: "cuts every 3rd answer after 512 KB",
            faults: "rate=2M&drop_after=512K&drop_every=3",
            then: Then::Stays,
            size_mib: 48,
        },
        Case {
            name: "503 to every 4th request",
            faults: "rate=2M&fail_every=4",
            then: Then::Stays,
            size_mib: 48,
        },
        Case {
            name: "slows one connection in 3 to 16 KB/s",
            faults: "rate=2M&slow_every=3&slow_rate=16K",
            then: Then::Stays,
            size_mib: 48,
        },
    ];
    println!("| Case | Median | MB/s | Runs |");
    println!("|---|---|---|---|");
    for (i, case) in cases.iter().enumerate() {
        let mut times = Vec::new();
        for run_no in 0..3u64 {
            times.push(run(case, 900 + i as u64 * 10 + run_no).await);
        }
        times.sort();
        let median = times[1];
        let rate = case.size_mib as f64 / median.as_secs_f64();
        println!(
            "| {} | {:.1} s | {:.1} | {} |",
            case.name,
            median.as_secs_f64(),
            rate,
            times
                .iter()
                .map(|t| format!("{:.1}", t.as_secs_f64()))
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
}
