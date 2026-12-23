//! Subscriptions in the real app, off the screens, with a data folder and a download folder of
//! its own: a subscription to the lab server's podcast (crates/labserver/src/podcast.rs, one
//! more episode every few seconds) written in subscriptions.json before the start, asking for
//! its latest episode too. The app checks it by itself, adds that episode to the list and
//! downloads it through the main queue into the subscription's folder under its name; a later
//! episode comes by itself after Check now (`/show subscriptions:check`); no episode is ever
//! added twice; and what the subscription keeps is saved.
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test subscriptions -- --ignored`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

fn log(data: &Path) -> String {
    std::fs::read_to_string(data.join("logs").join("ddm.log")).unwrap_or_default()
}

fn json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn wait_for(what: &str, data: &Path, secs: u64, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(secs);
    while !done() {
        assert!(Instant::now() < until, "no {what}:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn show(data: &Path, what: &str) {
    let status = Command::new(APP)
        .args(["/show", what])
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status()
        .unwrap();
    assert!(status.success(), "/show {what}: {status}");
}

/// The downloads in the saved list that came from the subscription.
fn from_subscription(data: &Path) -> Vec<serde_json::Value> {
    json(&data.join("downloads.json"))
        .and_then(|j| j["items"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i["description"] == "Lab Podcast")
        .collect()
}

#[test]
#[ignore = "opens windows; run on request"]
fn a_podcast_followed_in_the_app() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (data, dl) = (dir.path().join("data"), dir.path().join("dl"));
    for d in [&data, &dl] {
        std::fs::create_dir_all(d).unwrap();
    }
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "torrent_dht": false,
        "torrent_lsd": false, "torrent_upnp": false, "torrent_incoming": false,
        "category_dirs": [["Music", dl.display().to_string()], ["Video", dl.display().to_string()]],
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    // Not the player, which the app would fetch by itself.
    mdm_tools::mpv::set_wanted(&data.join("tools"), false).unwrap();
    // One more episode every 20 s after the feed is first asked for.
    let feed = lab.url("/podcast/feed.xml?upto=2&grow=20&size=96K");
    let subs = serde_json::json!({
        "subs": [{
            "id": 1, "name": "", "address": feed, "source": {"kind": "feed", "url": feed},
            "backlog": 1, "added": 0,
            "opts": {"pattern": "{ep} - {title}"}
        }],
        "minutes": 30
    });
    std::fs::write(data.join("subscriptions.json"), subs.to_string()).unwrap();
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_DOWNLOADS", &dl)
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for("main window", &data, 60, || {
            log(&data).contains("window opened: main")
        });
        let folder = dl.join("Lab Podcast");
        let ep2 = folder.join("S01E02 - Episode 2_ Lab notes.mp3");
        // The first check by itself: the latest episode, downloaded through the queue.
        wait_for("episode 2 downloaded", &data, 90, || {
            std::fs::metadata(&ep2).is_ok_and(|m| m.len() == 96 << 10)
        });
        let s = json(&data.join("subscriptions.json")).unwrap();
        let sub = &s["subs"][0];
        assert_eq!(sub["title"], "Lab Podcast");
        assert!(sub["archive"].as_array().unwrap().len() >= 2, "{sub}");
        assert!(sub["validators"][0][1]["etag"].is_string(), "{sub}");
        // The next episode, after Check now.
        std::thread::sleep(Duration::from_secs(21));
        show(&data, "subscriptions:check");
        let ep3 = folder.join("S01E03 - Episode 3_ Lab notes.mp3");
        wait_for("episode 3 downloaded", &data, 90, || {
            std::fs::metadata(&ep3).is_ok_and(|m| m.len() == 96 << 10)
        });
        // Checked again: nothing added twice, every one done in the list.
        show(&data, "subscriptions:check");
        std::thread::sleep(Duration::from_secs(4));
        wait_for("the list saved", &data, 30, || {
            let items = from_subscription(&data);
            items.len() == 2 && items.iter().all(|i| i["status"] == "Complete")
        });
        assert!(
            !folder.join("S01E01 - Episode 1_ Lab notes.mp3").exists(),
            "never the backlog unasked"
        );
        let s = json(&data.join("subscriptions.json")).unwrap();
        let done = s["subs"][0]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["state"] == "done")
            .count();
        assert_eq!(done, 2, "{s}");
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
