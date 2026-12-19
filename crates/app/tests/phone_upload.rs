//! A file from a paired phone, end to end, into the real app: DDM off the screens (MDM_OFFSCREEN),
//! with a data folder of its own, its remote control on 127.0.0.1 only (reach on loopback, so
//! nothing reaches the network), one phone paired beforehand. The "phone" (this test) sends a
//! file in a folder over HTTPS in two pieces with its checksum: DDM says it started (the tray,
//! its window), checks it, saves it under the folder it came in, tells it, remembers it, and
//! lists it as a finished download "From Test phone".
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test phone_upload -- --ignored`.

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use sha2::Digest;

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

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

/// Wait until the log has `line`, failing if the app quits first or `wait` passes.
fn wait_for(app: &mut Child, data: &Path, line: &str, wait: Duration) {
    let until = Instant::now() + wait;
    loop {
        let text = log(data);
        assert!(!text.contains("panicked"), "the app panicked:\n{text}");
        if text.contains(line) {
            return;
        }
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before '{line}':\n{text}");
        }
        assert!(
            Instant::now() < until,
            "no '{line}' after {wait:?}:\n{text}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_file_from_a_phone_lands_in_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let inbox = dir.path().join("from phones");
    std::fs::create_dir_all(data.join("remote")).unwrap();
    let port = free_port();
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true, "language": "en",
        "extension_never_ask": true, "phone_card_shown": true,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
        "remote_on": true, "remote_port": port, "remote_listen": "127.0.0.1",
        "remote_anywhere": false, "phone_files": inbox.display().to_string(),
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    // A phone paired before: the file keeps its token's SHA-256 only.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        data.join("remote").join("devices.json"),
        serde_json::json!([{
            "id": "0a1b2c3d", "name": "Test phone", "added": now, "seen": now,
            "hash": hex::encode(sha2::Sha256::digest(TOKEN.as_bytes())),
        }])
        .to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_REACH", "loopback")
        .spawn()
        .unwrap();
    let wait = Duration::from_secs(60);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for(&mut app, &data, "window opened: main", wait);
        wait_for(&mut app, &data, "remote control: listening on", wait);
        let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 241) as u8).collect();
        let sha = hex::encode(sha2::Sha256::digest(&bytes));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let base = format!("https://127.0.0.1:{port}/");
        let c = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap();
        let status: serde_json::Value = rt.block_on(async {
            let r = c
                .post(format!("{base}api/upload"))
                .bearer_auth(TOKEN)
                .json(&serde_json::json!({
                    "name": "photo.jpg", "size": bytes.len(), "mime": "image/jpeg",
                    "folder": "Trip", "sha256": sha,
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200);
            let s: serde_json::Value = r.json().await.unwrap();
            assert_eq!(s["via"], "local");
            s
        });
        let id = status["id"].as_str().unwrap().to_owned();
        let put = |from: usize, to: usize| {
            rt.block_on(async {
                c.put(format!("{base}api/upload/{id}"))
                    .bearer_auth(TOKEN)
                    .header(
                        "content-range",
                        format!("bytes {from}-{}/{}", to - 1, bytes.len()),
                    )
                    .body(bytes[from..to].to_vec())
                    .send()
                    .await
                    .unwrap()
            })
        };
        assert_eq!(put(0, 150_000).status(), 200);
        // It started: told in the tray, its window opened.
        wait_for(
            &mut app,
            &data,
            "notification: a paired phone started sending a file",
            wait,
        );
        wait_for(&mut app, &data, "window opened: phone-file-", wait);
        let r = put(150_000, bytes.len());
        assert_eq!(r.status(), 200);
        let done: serde_json::Value = rt.block_on(r.json()).unwrap();
        assert_eq!(done["complete"], true);
        assert_eq!(done["saved_in"], "Trip");
        assert_eq!(done["sha256"], sha.as_str());
        let landed = inbox.join("Trip").join("photo.jpg");
        assert_eq!(std::fs::read(&landed).unwrap(), bytes);
        wait_for(
            &mut app,
            &data,
            "notification: a file from a paired phone",
            wait,
        );
        // Remembered with how it came.
        let received = std::fs::read_to_string(data.join("remote").join("received.json")).unwrap();
        assert!(received.contains("photo.jpg") && received.contains("\"via\":\"local\""));
        // Checked as a download is: its hash is in the list, and Windows' mark on the file.
        let until = Instant::now() + wait;
        while !std::fs::read_to_string(data.join("downloads.json")).is_ok_and(|l| l.contains(&sha))
        {
            assert!(
                Instant::now() < until,
                "the file from the phone was not checked"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
        if cfg!(windows) {
            let mut zone = landed.into_os_string();
            zone.push(":Zone.Identifier");
            let mark = std::fs::read_to_string(zone).unwrap();
            assert!(
                mark.contains("ZoneId=3") && mark.contains("about:internet"),
                "{mark}"
            );
        }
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
    // In the list, as a finished download from the phone.
    let list = std::fs::read_to_string(data.join("downloads.json")).unwrap();
    assert!(list.contains("From Test phone"), "{list}");
    assert!(list.contains("photo.jpg"));
}
