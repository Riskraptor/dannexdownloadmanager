//! Safe by default, end to end: a download from the browser through the lab server, in the real
//! app (without a window), comes out marked as coming from the internet (on Windows its
//! `Zone.Identifier` stream names the file's address and the page) and with its SHA-256 among
//! the facts File Properties shows, the same as the file's own.
//!
//! It runs the real app, so it runs on request:
//! `cargo test -p mdm-app --test safety_e2e -- --ignored`.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use mdm_labserver::{Config, Faults, LabServer};
use sha2::Digest as _;

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

fn wait_for(app: &mut Child, data: &Path, what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(90);
    while !done() {
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{}", log(data));
        }
        assert!(Instant::now() < until, "no {what}:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn cli(data: &Path, args: &[&str]) -> Output {
    Command::new(APP)
        .arg(mdm_cli::FLAG)
        .args(args)
        .env("MDM_DATA_DIR", data)
        .output()
        .unwrap()
}

/// One request line to the app on `data`, as the browser's native host sends it.
fn send(data: &Path, fields: serde_json::Value) -> String {
    let ep: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("ipc.json")).unwrap()).unwrap();
    let mut line = fields;
    line["token"] = ep["token"].clone();
    let port = ep["port"].as_u64().unwrap() as u16;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut answer = String::new();
    BufReader::new(s).read_line(&mut answer).unwrap();
    answer.trim_end().to_owned()
}

fn stop(mut app: Child, data: &Path) {
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(15);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = app.kill();
    let _ = app.wait();
}

/// The saved list's first download.
fn saved(data: &Path) -> serde_json::Value {
    std::fs::read(data.join("downloads.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .map(|j| j["items"][0].clone())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real app (without a window); run with --ignored"]
async fn a_download_is_marked_and_fingerprinted() {
    let s = LabServer::start(Config {
        faults: Faults::parse("rate=8M").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let url = s.url("/gen/3M/tool.zip?seed=4242");
    let page = s.url("/downloads.html");
    tokio::task::spawn_blocking(move || run(&url, &page))
        .await
        .unwrap();
}

fn run(url: &str, page: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (data, dl) = (dir.path().join("data"), dir.path().join("dl"));
    for d in [&data, &dl] {
        std::fs::create_dir_all(d).unwrap();
    }
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "automation_api": true,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "version": 2, "settings": settings, "items": [] })
            .to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .args(["--headless", "--data"])
        .arg(&data)
        .arg("--downloads")
        .arg(&dl)
        .env("MDM_REMOTE", "off")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for(&mut app, &data, "the app answering", || {
            cli(&data, &["status"]).status.success()
        });
        let answer = send(
            &data,
            serde_json::json!({
                "url": url, "referer": page, "from_browser": "Mozilla Firefox",
            }),
        );
        assert_eq!(answer, "ok");
        wait_for(&mut app, &data, "the download complete and hashed", || {
            let row = saved(&data);
            row["status"] == "Complete" && row["safety"]["sha256"].is_string()
        });
    }));
    stop(app, &data);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
    let row = saved(&data);
    let dest = Path::new(row["dest"].as_str().unwrap()).to_path_buf();
    let bytes = std::fs::read(&dest).unwrap();
    assert_eq!(bytes.len(), 3 << 20);
    // The hash File Properties shows is the file's.
    assert_eq!(
        row["safety"]["sha256"].as_str().unwrap(),
        hex::encode(sha2::Sha256::digest(&bytes)),
        "{row}"
    );
    // The lab server's bytes say nothing of what they are: nothing to tell.
    assert!(row["safety"].get("mismatch").is_none(), "{row}");
    // Marked as coming from the internet, from its address, found on its page.
    #[cfg(windows)]
    {
        let mut stream = dest.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        let zone = std::fs::read_to_string(stream).unwrap();
        assert!(zone.starts_with("[ZoneTransfer]\r\nZoneId=3\r\n"), "{zone}");
        assert!(zone.contains(&format!("HostUrl={url}\r\n")), "{zone}");
        assert!(zone.contains(&format!("ReferrerUrl={page}\r\n")), "{zone}");
    }
}
