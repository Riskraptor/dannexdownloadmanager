//! What LAN Boost's end-to-end tests share: a "computer" (a data folder, a remote control
//! listening on 127.0.0.1 only, LAN Boost with discovery between the test's computers on
//! 127.0.0.1), the lab server as the internet, downloads through the real engine.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::download::State;
use mdm_engine::{Destination, Download, Error, Options, Request};
use mdm_labserver::{Config, Faults, LabServer, LogEntry, content};
use mdm_lan::{Discovery, Entry, Lan, PairView};
use url::Url;

/// The most a test waits for something that comes in a moment: a computer busy with other work
/// (a build beside it, no memory left) takes many seconds for it.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// A free UDP port on 127.0.0.1.
pub fn free_udp() -> SocketAddr {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

/// One computer with its own data folder.
pub struct Machine {
    pub name: String,
    pub lan: Lan,
    pub remote: mdm_remote::Remote,
    pub dir: tempfile::TempDir,
    pub udp: SocketAddr,
}

impl Machine {
    /// A computer named `name`, LAN Boost on, its discovery at `udp` sending to `to`.
    pub fn new(name: &str, udp: SocketAddr, to: Vec<SocketAddr>) -> Machine {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
        std::mem::forget(_rx);
        let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
        let texts: mdm_remote::Texts = Arc::new(|_: &str| mdm_remote::PageTexts::default());
        let rt = tokio::runtime::Handle::current();
        let remote = mdm_remote::Remote::new(rt.clone(), dir.path().join("remote"), sink, texts);
        remote.apply(mdm_remote::Config {
            on: false,
            port: 0,
            listen: "127.0.0.1".into(),
            hosts: Vec::new(),
        });
        let lan = Lan::new(rt, dir.path().join("lan"), remote.clone(), None);
        let m = Machine {
            name: name.into(),
            lan,
            remote,
            dir,
            udp,
        };
        m.on(to);
        m
    }

    pub fn on(&self, to: Vec<SocketAddr>) {
        self.lan.apply(mdm_lan::Config {
            on: true,
            name: self.name.clone(),
            discovery: Discovery::Fixed { bind: self.udp, to },
        });
    }

    pub fn off(&self) {
        self.lan.apply(mdm_lan::Config {
            on: false,
            name: self.name.clone(),
            discovery: Discovery::Off,
        });
    }

    pub fn downloads(&self) -> PathBuf {
        let d = self.dir.path().join("Downloads");
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}

/// Two computers paired through the real pairing: both open Pair…, B picks A, both see the same
/// code and approve.
pub async fn paired(a_name: &str, b_name: &str) -> (Machine, Machine) {
    let (ua, ub) = (free_udp(), free_udp());
    let a = Machine::new(a_name, ua, vec![ub]);
    let b = Machine::new(b_name, ub, vec![ua]);
    a.lan.open_pairing();
    b.lan.open_pairing();
    let until = Instant::now() + PATIENCE;
    let found = loop {
        if let PairView::Looking(l) = b.lan.pairing()
            && let Some(f) = l.iter().find(|f| f.id == a.lan.id())
        {
            break f.clone();
        }
        assert!(
            Instant::now() < until,
            "B never saw A: {:?}",
            b.lan.pairing()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(found.name, a_name);
    b.lan.pair_with(&found);
    let code = |m: &Machine| match m.lan.pairing() {
        PairView::Code { code, .. } => Some(code),
        _ => None,
    };
    let until = Instant::now() + PATIENCE;
    let (ca, cb) = loop {
        if let (Some(x), Some(y)) = (code(&a), code(&b)) {
            break (x, y);
        }
        assert!(
            Instant::now() < until,
            "no code: {:?} / {:?}",
            a.lan.pairing(),
            b.lan.pairing()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(ca, cb, "both screens show the same code");
    a.lan.approve();
    b.lan.approve();
    let until = Instant::now() + PATIENCE;
    while !(matches!(a.lan.pairing(), PairView::Paired(_))
        && matches!(b.lan.pairing(), PairView::Paired(_)))
    {
        assert!(
            Instant::now() < until,
            "not paired: {:?} / {:?}",
            a.lan.pairing(),
            b.lan.pairing()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    a.lan.close_pairing();
    b.lan.close_pairing();
    (a, b)
}

pub async fn lab(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

/// `/gen/{size}/{name}?seed=…` on the lab server.
pub fn file(s: &LabServer, size: &str, name: &str, seed: u64, extra: &str) -> Url {
    format!(
        "http://127.0.0.1:{}/gen/{size}/{name}?seed={seed}{extra}",
        s.addr().port()
    )
    .parse()
    .unwrap()
}

/// What a download did.
pub struct Done {
    pub result: Result<u64, Error>,
    pub took: Duration,
    pub events: Vec<String>,
}

pub fn opts(m: &Machine) -> Options {
    Options {
        retry_delay: Duration::from_millis(50),
        finders: m.lan.finder().into_iter().collect(),
        ..Options::default()
    }
}

/// Starts downloading `url` to `dest` on `m` (LAN Boost's finder in its options when on).
pub fn start(m: &Machine, url: &Url, dest: &Path) -> Download {
    Download::start(
        Request {
            url: url.clone(),
            headers: Default::default(),
            dest: Destination::File(dest.to_owned()),
        },
        opts(m),
    )
}

/// Waits for `dl` to end; `each` sees every snapshot.
pub async fn finish(dl: Download, mut each: impl FnMut(&mdm_engine::Snapshot)) -> Done {
    let started = Instant::now();
    let mut events = Vec::new();
    loop {
        let snap = dl.snapshot();
        each(&snap);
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
    let result = dl.wait().await.map(|o| o.size);
    Done {
        result,
        took: started.elapsed(),
        events,
    }
}

pub fn assert_content(path: &Path, seed: u64, size: u64) {
    let data = std::fs::read(path).unwrap();
    let mut want = vec![0; size as usize];
    content::fill(seed, 0, &mut want);
    assert!(
        data.len() == want.len() && data == want,
        "{path:?} differs from seed {seed}"
    );
}

/// The SHA-256 (hex) of the file at `path`.
pub fn sha256(path: &Path) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(std::fs::read(path).unwrap()))
}

/// Bytes of the file the lab server sent (its 206 and 200 answers), to the peer `who` (any
/// when None).
pub fn sent(log: &[LogEntry]) -> u64 {
    log.iter()
        .filter(|e| e.status == 206 || e.status == 200)
        .map(|e| e.bytes_sent)
        .sum()
}

/// A finished file as the app lists it.
pub fn finished(path: &Path, url: &Url, size: u64, sha: Option<String>) -> Entry {
    Entry {
        path: path.to_owned(),
        url: url.clone(),
        size,
        complete: true,
        sha256: sha,
    }
}

/// A download under way as the app lists it.
pub fn running(path: &Path, url: &Url, size: u64) -> Entry {
    Entry {
        path: path.to_owned(),
        url: url.clone(),
        size,
        complete: false,
        sha256: None,
    }
}

pub fn has(events: &[String], text: &str) -> bool {
    events.iter().any(|e| e.contains(text))
}
