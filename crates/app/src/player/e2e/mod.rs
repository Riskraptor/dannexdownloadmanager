//! The Dannex Player end to end with the real player, headless (`--vo=null --ao=null`: no window,
//! no sound): torrents streamed from DDM's loopback server out of real librqbit sessions, the
//! player run by [`super::session`] as the app runs it, and asked over its JSON IPC by a second
//! client (what plays, where, its tracks, its title). Ignored: they need the player
//! (`MDM_TEST_MPV=<mpv.exe>`, else it is installed into a temporary folder, from the network), and
//! the `net_` ones download legal torrents (webtorrent.io's Sintel, Big Buck Bunny and Tears of
//! Steel; archive.org's Sintel MKV and a public-domain album). One at a time:
//!
//!   MDM_TEST_MPV=…\mpv.exe cargo test -p mdm-app player::e2e -- --ignored --nocapture --test-threads=1

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_torrent::{Config, Phase, Torrents};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;

mod advances;
mod controls;
mod local;
mod net;
mod pictures;
mod speed;
mod subs_found;
mod waits;
mod web;

/// The player for the tests: `MDM_TEST_MPV`, else DDM's own install of the newest release in a
/// temporary folder (once per run), else (Linux) the system's.
async fn the_player() -> Found {
    if let Some(exe) = std::env::var_os("MDM_TEST_MPV").map(PathBuf::from) {
        let version = mdm_tools::mpv::ask_version(&exe).expect("MDM_TEST_MPV answers as mpv");
        return Found {
            exe,
            version,
            own: true,
        };
    }
    let dir = std::env::temp_dir().join("ddm-player-e2e-tools");
    let got = if mdm_tools::mpv::installs() {
        mdm_tools::mpv::install_latest(&dir, &mdm_tools::net(mdm_engine::Proxy::None), None)
            .await
            .expect("the player installs")
    } else {
        mdm_tools::mpv::installed(&dir).expect("the system's mpv (install it)")
    };
    let version = mdm_tools::mpv::ask_version(&got.exe).expect("it says its version");
    Found {
        exe: got.exe,
        version,
        own: true,
    }
}

/// A second client of a player's JSON IPC, for the test's questions.
struct Probe {
    lines: tokio::io::Lines<BufReader<tokio::io::ReadHalf<Box<dyn ipc::Conn>>>>,
    write: tokio::io::WriteHalf<Box<dyn ipc::Conn>>,
    next: u64,
}

impl Probe {
    async fn connect(path: &str) -> Probe {
        let conn = ipc::connect(path, &mut || true, Duration::from_secs(30))
            .await
            .expect("the player's pipe");
        let (read, write) = tokio::io::split(conn);
        Probe {
            lines: BufReader::new(read).lines(),
            write,
            next: 1000,
        }
    }

    async fn send(&mut self, args: &[Value]) {
        let _ = self
            .write
            .write_all(ipc::command(args, None).as_bytes())
            .await;
    }

    /// Property `name` now (None: unavailable, or the player is gone).
    async fn get(&mut self, name: &str) -> Option<Value> {
        self.next += 1;
        let id = self.next;
        let ask = ipc::command(&[json!("get_property"), json!(name)], Some(id));
        self.write.write_all(ask.as_bytes()).await.ok()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            let line = tokio::time::timeout(left, self.lines.next_line())
                .await
                .ok()?
                .ok()??;
            if let Some(ipc::Msg::Reply { id: got, data }) = ipc::parse(&line)
                && got == id
            {
                return data.ok();
            }
        }
    }

    /// Property `name` once `ok` holds for it, within `within`; the test fails with `what`.
    async fn until(
        &mut self,
        what: &str,
        name: &str,
        within: Duration,
        ok: impl Fn(&Value) -> bool,
    ) -> Value {
        let start = Instant::now();
        loop {
            if let Some(v) = self.get(name).await
                && ok(&v)
            {
                return v;
            }
            assert!(
                start.elapsed() < within,
                "{what}: {name} never came in {within:?}"
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

fn at_least(n: f64) -> impl Fn(&Value) -> bool {
    move |v| v.as_f64().is_some_and(|p| p >= n)
}

/// The external (or embedded, `external: false`) subtitle tracks of `tracks`: their languages.
fn sub_langs(tracks: &Value, external: bool) -> Vec<String> {
    tracks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "sub" && t["external"].as_bool() == Some(external))
        .map(|t| t["lang"].as_str().unwrap_or("?").to_owned())
        .collect()
}

/// Make a test video or sound with the player's own encoder (no ffmpeg needed).
fn encode(player: &Path, source: &str, out: &Path, codec: &[&str]) {
    let ok = std::process::Command::new(player)
        .args(["--no-config", "--really-quiet", source])
        .arg(format!("--o={}", out.display()))
        .args(codec)
        .status()
        .is_ok_and(|s| s.success());
    assert!(
        ok && out.is_file(),
        "the player couldn't make {}",
        out.display()
    );
}

/// A torrent of `files` (its folder `name`) seeded on this computer, and a second session
/// downloading it from that seeder alone (no DHT, no trackers, loopback only).
struct Swarm {
    seeder: Torrents,
    leecher: Arc<Torrents>,
    hash: String,
}

async fn swarm(dir: &Path, name: &str, files: &[(&str, Vec<u8>)], rate: Option<u64>) -> Swarm {
    let data = dir.join("seed").join(name);
    for (path, bytes) in files {
        let p = data.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
    }
    let spawner = mdm_torrent::librqbit::spawn_utils::BlockingSpawner::new(2);
    let torrent = mdm_torrent::librqbit::create_torrent(
        &data,
        mdm_torrent::librqbit::CreateTorrentOptions {
            name: None,
            trackers: Vec::new(),
            piece_length: Some(64 << 10),
        },
        &spawner,
    )
    .await
    .unwrap()
    .as_bytes()
    .unwrap()
    .to_vec();
    let offline = |state: PathBuf| Config {
        dht: false,
        upnp: false,
        lsd: false,
        offline: true,
        ..Config::new(state)
    };
    let seeder = Torrents::start(offline(dir.join("seed-state")))
        .await
        .unwrap();
    seeder.set_upload_limit(rate);
    let hash = seeder
        .add(&torrent, &data, None, Vec::new(), false)
        .await
        .unwrap();
    for _ in 0..600 {
        if seeder
            .stats(&hash)
            .is_ok_and(|s| s.phase == Phase::Finished)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let peer: SocketAddr = seeder.listen_addr().expect("the seeder listens");
    let leecher = Torrents::start(offline(dir.join("leech-state")))
        .await
        .unwrap();
    let got = dir.join("got").join(name);
    leecher
        .add(&torrent, &got, None, vec![peer], false)
        .await
        .unwrap();
    for _ in 0..600 {
        if leecher.seen_files(&hash).is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Swarm {
        seeder,
        leecher: Arc::new(leecher),
        hash,
    }
}

/// The plan for torrent `hash` in `t` (its whole play order), starting at `picked` or as Play
/// would.
fn plan_for(item: u64, t: &Arc<Torrents>, hash: &str, picked: Option<usize>) -> Plan {
    let (files, chosen, _) = t.seen_files(hash).expect("its files");
    let entries = torrent_entries(hash, &files, &From::Torrent);
    let start = pick_start(
        &entries,
        &files,
        chosen.as_deref(),
        picked,
        &memory::Memory::default(),
    );
    Plan {
        item,
        label: format!("e2e {item}"),
        entries,
        start,
        torrent: Some(Streamed {
            torrents: t.clone(),
            hash: hash.to_owned(),
            names: files
                .iter()
                .map(|f| (file_name(&f.path), f.padding))
                .collect(),
            sizes: files.iter().map(|f| f.size).collect(),
        }),
        remote: None,
        watch: None,
    }
}

/// A player session for `plan`, headless, its data in `data`: its IPC path, its orders and its
/// run.
fn run(
    plan: Plan,
    player: &Found,
    data: &Path,
) -> (
    String,
    tokio::sync::mpsc::UnboundedSender<Order>,
    tokio::task::JoinHandle<Result<Measured, String>>,
) {
    run_tuned(plan, player, data, Tuning::default())
}

fn run_tuned(
    plan: Plan,
    player: &Found,
    data: &Path,
    tuning: Tuning,
) -> (
    String,
    tokio::sync::mpsc::UnboundedSender<Order>,
    tokio::task::JoinHandle<Result<Measured, String>>,
) {
    run_in(plan, player, data, tuning, args::Window::Headless)
}

fn run_in(
    plan: Plan,
    player: &Found,
    data: &Path,
    tuning: Tuning,
    window: args::Window,
) -> (
    String,
    tokio::sync::mpsc::UnboundedSender<Order>,
    tokio::task::JoinHandle<Result<Measured, String>>,
) {
    let ipc = ipc::new_path();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = tokio::runtime::Handle::current();
    let (player, data, path) = (player.clone(), data.to_owned(), ipc.clone());
    let task = tokio::spawn(async move {
        session(&handle, plan, player, window, rx, Some(data), path, tuning).await
    });
    (ipc, tx, task)
}

/// The events said for `item` so far.
fn events_for(item: u64) -> Vec<Event> {
    take_events()
        .into_iter()
        .filter(|e| match e {
            Event::Playing { item: i, .. }
            | Event::Keep { item: i, .. }
            | Event::Ended { item: i, .. }
            | Event::Failed { item: i, .. }
            | Event::FindSubs { item: i, .. } => *i == item,
        })
        .collect()
}

const SRT_EN: &str = "1\n00:00:00,500 --> 00:00:30,000\nHello, this is episode one.\n";
const SRT_DE: &str = "1\n00:00:00,500 --> 00:00:30,000\nHallo, das ist Folge zwei.\n";

/// The bytes of a .torrent on the web.
async fn fetch(url: &str) -> Vec<u8> {
    reqwest::Client::builder()
        .user_agent(mdm_tools::USER_AGENT)
        .build()
        .unwrap()
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .unwrap()
        .bytes()
        .await
        .unwrap()
        .to_vec()
}

/// A torrent from the web in a session as DDM's (DHT, trackers, web seeds), `only` its files
/// (None: all).
async fn from_the_web(
    dir: &Path,
    url: &str,
    only: impl Fn(&[mdm_torrent::FileEntry]) -> Option<Vec<usize>>,
) -> (Arc<Torrents>, String) {
    let bytes = fetch(url).await;
    let files = mdm_torrent::files_from_bytes(&bytes).unwrap();
    let t = Torrents::start(Config::new(dir.join("state")))
        .await
        .unwrap();
    let hash = t
        .add(&bytes, &dir.join("got"), only(&files), Vec::new(), false)
        .await
        .unwrap();
    for _ in 0..1200 {
        if t.seen_files(&hash).is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    (Arc::new(t), hash)
}
