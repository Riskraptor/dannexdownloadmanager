//! The network adapter chosen in Options is known before DDM asks anything of the network, the
//! command that starts DDM among it: with that adapter gone, a link or a magnet handed to a
//! starting DDM reaches no server, and the link is looked up as soon as the adapter is there. The
//! real app, off the screens (MDM_OFFSCREEN), with a data folder of its own; the adapter is the
//! debug builds' test one (`MDM_TEST_ADAPTER=@file`, on 127.0.0.2), the server the lab's on
//! 127.0.0.1.
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test adapter_at_start -- --ignored`.
//!
//! Not on macOS, which answers on 127.0.0.1 only: no second address stands in for an adapter's.
#![cfg(not(target_os = "macos"))]

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use mdm_labserver::{Config, LabServer};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");
const WAIT: Duration = Duration::from_secs(60);

/// The app's log so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

fn wait_until(app: &mut Child, data: &Path, what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + WAIT;
    while !done() {
        let text = log(data);
        assert!(!text.contains("panic"), "the app panicked:\n{text}");
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{text}");
        }
        assert!(Instant::now() < until, "no {what} after {WAIT:?}:\n{text}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Starts DDM with `args` as its first command, held to the adapter "Lab adapter" that `adapter`
/// (a file, `MDM_TEST_ADAPTER`) describes once it exists; `test` is given it, then it exits.
fn run(args: &[&str], test: impl FnOnce(&mut Child, &Path, &Path)) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let adapter = dir.path().join("adapter.txt");
    std::fs::create_dir_all(&data).unwrap();
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true, "language": "en",
        "extension_never_ask": true, "net_adapter": "Lab adapter",
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .args(args)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_TEST_ADAPTER", format!("@{}", adapter.display()))
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        test(&mut app, &data, &adapter);
    }));
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(15);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = app.kill();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
async fn a_link_that_starts_ddm_waits_for_the_chosen_adapter() {
    let server = LabServer::start(Config::default()).await.unwrap();
    let url = server.url("/gen/1M/start.bin?seed=1");
    tokio::task::spawn_blocking(move || {
        run(&["/d", &url], |app, data, adapter| {
            wait_until(app, data, "Download File Info", || {
                log(data).contains("window opened: file-info")
            });
            std::thread::sleep(Duration::from_secs(3));
            let asked = server.log();
            assert!(asked.is_empty(), "asked without the adapter: {asked:?}");
            // The adapter connects: the open window looks its address up by itself. (From which
            // address isn't seen here: a server on this computer is asked directly. The engine's
            // own tests hold connections to the adapter.)
            std::fs::write(adapter, "Lab adapter=127.0.0.2").unwrap();
            wait_until(app, data, "look-up through the adapter", || {
                !server.log().is_empty()
            });
        });
    })
    .await
    .unwrap();
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_magnet_that_starts_ddm_asks_no_peer_without_the_chosen_adapter() {
    let magnet = "magnet:?xt=urn:btih:5b4f0c3a9e1d27f86c0b3a4e9d1f2a7c6e8b0d14&dn=DDM%20test";
    run(&[magnet], |app, data, _| {
        wait_until(app, data, "Add torrent", || {
            log(data).contains("window opened: add-torrent")
        });
        std::thread::sleep(Duration::from_secs(3));
        let text = log(data);
        assert!(
            !text.contains("asking peers"),
            "the swarm was asked without the adapter:\n{text}"
        );
    });
}
