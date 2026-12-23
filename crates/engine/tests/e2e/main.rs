//! End-to-end: the engine downloads from a labserver (with faults) and the file is verified
//! byte for byte against the generator.

use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, LogEntry, content};

mod checksums;
mod connections;
mod disk;
mod links;
mod number;
mod ranges;
mod redirects;
mod redownload;
mod remote;
mod resume;
mod speed;

/// How long a test waits for the lab server's log to take in every request (`settled`).
const SETTLE: std::time::Duration = std::time::Duration::from_secs(20);

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn fast_opts() -> Options {
    Options {
        retry_delay: std::time::Duration::from_millis(50),
        ..Options::default()
    }
}

/// Download `path` from `s` into a temp dir; returns the log and the verified size.
async fn fetch(s: &LabServer, path: &str, seed: u64, opts: Options) -> (Vec<LogEntry>, u64) {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let out = Download::start(req, opts)
        .wait()
        .await
        .expect("download succeeds");
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; data.len()];
    content::fill(seed, 0, &mut want);
    assert!(data == want, "content mismatch");
    assert_eq!(data.len() as u64, out.size);
    // The server logs a request when its response body is dropped, which can trail the client:
    // wait until every one is in the log (and its connection slot is free).
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("every request ends");
    (s.log(), out.size)
}

fn max_concurrent(log: &[LogEntry]) -> usize {
    let mut edges: Vec<(u64, i32)> = log
        .iter()
        .flat_map(|e| [(e.t_start_ms, 1), (e.t_end_ms, -1)])
        .collect();
    edges.sort();
    edges
        .iter()
        .scan(0, |n, (_, d)| {
            *n += d;
            Some(*n)
        })
        .max()
        .unwrap_or(0) as usize
}

/// Start a download, cancel it once some data is on disk; returns (dir, state file). The server
/// holds the byte at 4 MiB back meanwhile, so the download can't finish before it is stopped
/// however busy the machine (#123: on a slow CI runner the whole file could arrive before the
/// stop). On return the server's faults are as before and every request of the stopped
/// download is in its log.
async fn paused(s: &LabServer, path: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let faults = s.faults();
    s.set_faults(Faults {
        stall_at: Some(4 << 20),
        ..faults.clone()
    });
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        save_interval: std::time::Duration::from_millis(100),
        ..fast_opts()
    };
    let dl = Download::start(req, opts);
    // Wait for the real condition (not a fixed time: a busy machine is slower): the probe is
    // done and a MiB is in (the server holds back only what follows its stall point).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let file = loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let snap = dl.snapshot();
        if let Some(f) = snap.file.filter(|_| snap.downloaded >= 1 << 20) {
            break f;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the download never started"
        );
    };
    dl.cancel();
    let stopped = dl.wait().await;
    assert!(
        matches!(stopped, Err(mdm_engine::Error::Cancelled)),
        "{:?}",
        stopped.map(|o| o.size)
    );
    // The held-back responses go on (into connections the download closed), and end.
    s.set_faults(faults);
    tokio::time::timeout(SETTLE, s.settled())
        .await
        .expect("the stopped download's requests end");
    (dir, mdm_engine::state::state_path(&file))
}

/// Point a paused download's state at its own address plus the fault overrides `faults`.
fn with_faults(state: &std::path::Path, faults: &str) {
    let mut saved = mdm_engine::state::ResumeState::load(state).unwrap();
    for url in [&mut saved.url, &mut saved.final_url] {
        let q = format!("{}&{faults}", url.query().unwrap_or(""));
        url.set_query(Some(&q));
    }
    std::fs::write(state, serde_json::to_vec(&saved).unwrap()).unwrap();
}
