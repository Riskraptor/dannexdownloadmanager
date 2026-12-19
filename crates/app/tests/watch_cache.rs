//! What Watch now leaves behind, in the real app: off the screens, with a data folder of its own
//! and a torrents folder holding what earlier runs left there. At its start DDM clears away what
//! is finished or old, keeps the rest, moves what was saved, and touches nothing else:
//!
//! - an unfinished film left 20 days ago goes, and is in Watch later;
//! - one left yesterday stays;
//! - one watched to its end two hours ago goes, and isn't in Watch later;
//! - one saved just before DDM was closed is in the usual folder;
//! - one its owner moved elsewhere stays there, whatever the list still says;
//! - a list naming the whole torrents folder as a temporary one removes nothing.
//!
//! It opens a window, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test watch_cache -- --ignored`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

const DAY: i64 = 24 * 3600;

fn log(data: &Path) -> String {
    std::fs::read_to_string(data.join("logs").join("ddm.log")).unwrap_or_default()
}

fn json(path: &Path) -> serde_json::Value {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn wait_for(app: &mut Child, data: &Path, what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(60);
    while !done() {
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{}", log(data));
        }
        assert!(Instant::now() < until, "no {what}:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// One film watched without saving, as an earlier run left it.
struct Film {
    id: u64,
    name: &'static str,
    hash: String,
    /// Where its file is.
    folder: PathBuf,
}

impl Film {
    fn new(id: u64, name: &'static str, torrents: &Path) -> Film {
        let hash = format!("{id:040x}");
        let folder = torrents.join(".ddm-watch").join(&hash);
        Film {
            id,
            name,
            hash,
            folder,
        }
    }

    fn file(&self) -> PathBuf {
        self.folder.join(self.name)
    }

    fn write(&self) {
        std::fs::create_dir_all(&self.folder).unwrap();
        std::fs::write(self.file(), b"a film").unwrap();
    }

    fn item(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "url": format!("magnet:?xt=urn:btih:{}", self.hash),
            "file_name": self.name, "dest": self.file(), "size": 100, "downloaded": 6,
            "status": "Stopped", "category": "Video", "description": "", "last_try": null,
            "error": null, "resumable": null, "log": [],
            "torrent": { "hash": self.hash, "files": null, "folder": self.folder },
        })
    }

    fn watched(&self, usual: &Path, left: i64, seen: bool, kept: bool) -> serde_json::Value {
        serde_json::json!({
            "hash": self.hash, "folder": usual.join(".ddm-watch").join(&self.hash),
            "usual": usual, "kept": kept, "title": self.name, "film": null, "left": left,
            "size": 6, "seen": seen, "on": if seen { None } else { Some(self.name) }, "percent": 40,
        })
    }
}

#[test]
#[ignore = "opens a window; run on request"]
fn what_was_watched_is_cleared_away_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (data, usual) = (dir.path().join("data"), dir.path().join("Torrents"));
    std::fs::create_dir_all(data.join("player")).unwrap();
    let mine = usual.join("My own film.mkv");
    std::fs::create_dir_all(&usual).unwrap();
    std::fs::write(&mine, b"not DDM's").unwrap();

    let old = Film::new(1, "Old.mkv", &usual);
    let recent = Film::new(2, "Recent.mkv", &usual);
    let seen = Film::new(3, "Seen.mkv", &usual);
    let saved = Film::new(4, "Saved.mkv", &usual);
    let mut moved = Film::new(5, "Moved.mkv", &usual);
    moved.folder = dir.path().join("Elsewhere");
    let films = [&old, &recent, &seen, &saved, &moved];
    for f in films {
        f.write();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let wrong = serde_json::json!({
        "hash": format!("{:040x}", 9), "folder": usual, "usual": usual, "left": now - 90 * DAY,
    });
    let watching = serde_json::json!([
        old.watched(&usual, now - 20 * DAY, false, false),
        recent.watched(&usual, now - DAY, false, false),
        seen.watched(&usual, now - 7200, true, false),
        saved.watched(&usual, 0, false, true),
        moved.watched(&usual, now - 20 * DAY, false, false),
        wrong,
    ]);
    let list = data.join("player").join("watching.json");
    std::fs::write(&list, watching.to_string()).unwrap();
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "torrent_dht": false,
        "torrent_lsd": false, "torrent_upnp": false, "torrent_incoming": false,
    });
    let items: Vec<_> = films.iter().map(|f| f.item()).collect();
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 10, "items": items, "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();

    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for(&mut app, &data, "only the recent one waiting", || {
            json(&list).as_array().is_some_and(|l| l.len() == 1)
        });
        wait_for(
            &mut app,
            &data,
            "the old and the seen one's folders gone",
            || !old.folder.exists() && !seen.folder.exists() && !saved.folder.exists(),
        );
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

    assert_eq!(json(&list)[0]["hash"], recent.hash);
    assert!(recent.file().is_file(), "the recent one stays");
    assert!(moved.file().is_file(), "the one moved by its owner stays");
    assert!(mine.is_file(), "what isn't DDM's stays");
    assert!(usual.join("Saved.mkv").is_file(), "the saved one moved");
    let ids: Vec<u64> = json(&data.join("downloads.json"))["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["id"].as_u64())
        .collect();
    assert_eq!(
        ids,
        [2, 4, 5],
        "the list keeps the recent, saved and moved ones"
    );
    let later = json(&data.join("later.json")).to_string();
    assert!(
        later.contains(&old.hash),
        "the old one is in Watch later: {later}"
    );
    for other in [&recent, &seen, &saved, &moved] {
        assert!(
            !later.contains(&other.hash),
            "{} isn't: {later}",
            other.name
        );
    }
}
