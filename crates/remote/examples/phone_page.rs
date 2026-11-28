//! The remote control's page served on this computer only (127.0.0.1) with a stand-in app, for
//! the headless browser check of the phone's side and its screenshots
//! (`tools/remote/phone-check.mjs`). Not part of DDM.
//!
//!   cargo run -p mdm-remote --example phone_page
//!
//! It prints `URL <address with a pairing code>`, then `SEEN <command>` for each command the page
//! sends, and offers a sample file once a device paired (`OFFERED <id>`). The page's texts come
//! from the app's catalogs (`i18n/<lang>.tsv`), as DDM's own page has them.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use mdm_remote::{Config, PageTexts, Remote, Status};

/// The catalog of `lang` (`de`, `ar`…): its plain texts and its units.
fn catalog(lang: &str) -> BTreeMap<String, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../i18n");
    let text = std::fs::read_to_string(root.join(format!("{lang}.tsv"))).unwrap_or_default();
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with('@') {
            continue;
        }
        let mut f = line.splitn(3, '\t');
        let (Some(ctx), Some(src), Some(tr)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        if tr.is_empty() {
            continue;
        }
        match ctx {
            "" => {
                out.insert(src.to_owned(), tr.to_owned());
            }
            "unit" => {
                out.insert(format!("unit:{src}"), tr.to_owned());
            }
            _ => {}
        }
    }
    out
}

fn main() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
    std::thread::spawn(move || {
        while let Ok(inc) = rx.recv() {
            let cmd = inc.cmd;
            let answer = if cmd.query.as_deref() == Some("list") {
                list()
            } else if let Some(url) = &cmd.url {
                let video = url.contains("youtu");
                if video && cmd.video_quality.as_deref() == Some("") {
                    serde_json::json!({ "video": true })
                } else if video {
                    serde_json::json!({ "pending": true, "quality": cmd.video_quality })
                } else {
                    serde_json::json!({ "id": 9 })
                }
            } else {
                serde_json::json!({ "done": [], "skipped": [] })
            };
            println!(
                "SEEN {}",
                serde_json::json!({
                    "query": cmd.query, "url": cmd.url, "quality": cmd.video_quality,
                    "title": cmd.video_title, "later": cmd.later, "remote": cmd.remote,
                })
            );
            let _ = std::io::stdout().flush();
            if let Some(r) = inc.reply {
                let _ = r.send(answer.to_string());
            }
        }
    });
    let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
    let texts: mdm_remote::Texts = Arc::new(|langs: &str| {
        let lang = langs
            .split(',')
            .map(|t| {
                t.split(['-', ';'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .find(|t| matches!(t.as_str(), "de" | "ar" | "en"))
            .unwrap_or_else(|| "en".into());
        PageTexts {
            rtl: lang == "ar",
            texts: if lang == "en" {
                BTreeMap::new()
            } else {
                catalog(&lang)
            },
            lang,
        }
    });
    let remote = Remote::new(rt.handle().clone(), dir.path().join("remote"), sink, texts);
    let port = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    remote.apply(Config {
        on: true,
        port,
        listen: "127.0.0.1".into(),
        hosts: Vec::new(),
    });
    let Status::Listening(addrs) = remote.status() else {
        panic!("not listening: {:?}", remote.status());
    };
    let code = remote.start_pairing();
    println!("URL https://127.0.0.1:{}/#pair={code}", addrs[0].port());
    let _ = std::io::stdout().flush();
    // A file to offer once a device paired.
    let sample = dir.path().join("Holiday video.mp4");
    std::fs::write(&sample, vec![0u8; 3_400_000]).unwrap();
    let mut offered = false;
    loop {
        std::thread::sleep(Duration::from_millis(200));
        if !offered && !remote.devices().is_empty() {
            offered = true;
            let id = remote.offer(&sample).unwrap();
            println!("OFFERED {id}");
            let _ = std::io::stdout().flush();
        }
    }
}

/// A list as the app answers it: a download running, one finished, one failed.
fn list() -> serde_json::Value {
    serde_json::json!({
        "downloads": [
            { "id": 1, "file": "Ubuntu 24.04 desktop amd64.iso", "url": "https://x.test/u.iso", "path": "",
              "status": "Downloading", "size": 6_114_656_256u64, "downloaded": 2_431_000_000u64,
              "speed": 11_800_000, "category": "compressed" },
            { "id": 2, "file": "Concert recording.mp3", "url": "https://x.test/c.mp3", "path": "",
              "status": "Complete", "size": 48_200_000, "downloaded": 48_200_000, "speed": 0,
              "category": "music" },
            { "id": 3, "file": "Lecture 4 - Signals.mp4", "url": "https://x.test/l.mp4", "path": "",
              "status": "Error", "size": 812_000_000, "downloaded": 120_000_000, "speed": 0,
              "category": "video", "error": "The server refused the connection" }
        ],
        "speed": 11_800_000,
        "queues": [
            { "name": "Main download queue", "running": true, "ids": [1] },
            { "name": "Synchronization queue", "running": false, "ids": [] }
        ],
        "categories": [
            { "key": "general", "name": "General" }, { "key": "video", "name": "Video" },
            { "key": "music", "name": "Music" }
        ],
        "free": 412_000_000_000u64
    })
}
