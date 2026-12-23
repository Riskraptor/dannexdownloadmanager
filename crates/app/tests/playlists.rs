//! A whole playlist in the real app, off the screens, with a data folder and a download folder of
//! its own: a list of the lab server's (crates/labserver/src/lists.rs) left half read when DDM
//! closed, written in playlists.json before the start. The app goes on with it by itself: the
//! videos from that place on are added, numbered by their place, downloaded into the list's
//! folder with the languages wanted beside each, a translation the site refuses at first
//! included; what came without one of them is counted and said once. The same list downloaded
//! again takes only the video that isn't there.
//!
//! It opens windows, which needs OpenGL or Direct3D, and runs the video helper on the PATH (or
//! `MDM_TEST_YTDLP`), so it runs on request:
//! `cargo test -p mdm-app --test playlists -- --ignored`. Nothing leaves this computer.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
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

/// Where `name` is on the PATH.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .find(|f| f.is_file())
}

/// The video helper chosen as the person's own copy (Helpers), so nothing is downloaded. The
/// list's videos are whole files with their subtitles as SubRip: nothing is merged or converted,
/// and any program stands in for the merging one.
fn choose_helpers(data: &Path) {
    let helper = std::env::var_os("MDM_TEST_YTDLP")
        .map(PathBuf::from)
        .or_else(|| on_path("yt-dlp"))
        .expect("a video helper: MDM_TEST_YTDLP, or on the PATH");
    let out = Command::new(&helper).arg("--version").output().unwrap();
    let version = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let other = on_path("ffmpeg")
        .or_else(|| on_path("where"))
        .or_else(|| on_path("true"));
    let mut programs = serde_json::json!({ "yt-dlp": { "version": version, "exe": helper } });
    if let Some(other) = other {
        programs["ffmpeg"] = serde_json::json!({ "version": "8.0", "exe": other });
    }
    let tools = data.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::write(tools.join("programs.json"), programs.to_string()).unwrap();
    // Nor the player, which it would fetch by itself.
    mdm_tools::mpv::set_wanted(&tools, false).unwrap();
}

/// The list of download `batch`, to be read from its video `next` on.
fn job(batch: u64, page: &str, folder: &Path, next: u64) -> serde_json::Value {
    serde_json::json!({
        "id": batch + 1, "batch": batch, "page": page, "title": "List one", "folder": folder,
        "numbers": true, "next": next,
        "how": {
            "selector": "b", "ext": "mp4", "category": "Video", "start_now": true,
            "subs": { "langs": ["fr", "hr", "de"], "automatic": true, "wanted": true }
        }
    })
}

fn start(data: &Path, dl: &Path) -> Child {
    Command::new(APP)
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_DOWNLOADS", dl)
        .spawn()
        .unwrap()
}

fn exit(data: &Path, app: &mut Child) {
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(20);
    while app.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = app.kill();
    let _ = app.wait();
}

/// The names in `dir`, in order.
fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    all.sort();
    all
}

/// What a video of the list leaves in its folder.
fn files_of(i: u32) -> [String; 3] {
    let stem = format!("{i:02} - Film {i} of list one");
    [
        format!("{stem}.fr.srt"),
        format!("{stem}.hr.srt"),
        format!("{stem}.mp4"),
    ]
}

#[test]
#[ignore = "opens windows and runs the video helper; run on request"]
fn a_list_left_half_read_goes_on_with_its_subtitles() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt
        .block_on(mdm_labserver::LabServer::start(Default::default()))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (data, dl) = (dir.path().join("data"), dir.path().join("dl"));
    for d in [&data, &dl] {
        std::fs::create_dir_all(d).unwrap();
    }
    choose_helpers(&data);
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "torrent_dht": false,
        "torrent_lsd": false, "torrent_upnp": false, "torrent_incoming": false,
        "category_dirs": [["Video", dl.display().to_string()]],
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    let page = lab.url("/lists/playlist?id=one&videos=4&subs=srt");
    let folder = dl.join("Lab Channel").join("List one");
    let saved = data.join("playlists.json");
    let write = |store: serde_json::Value| std::fs::write(&saved, store.to_string()).unwrap();
    write(serde_json::json!({
        "last_id": 2, "jobs": [job(1, &page, &folder, 2)],
        "batches": [{ "id": 1, "title": "Lab Channel" }]
    }));

    let mut app = start(&data, &dl);
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // From its second video on; German is nowhere, Croatian only after a refusal.
        wait_for("end of the list", &data, 300, || {
            log(&data)
                .contains("a playlist has ended: 3 added, 0 there already, 3 without subtitles")
        });
        assert_eq!(
            names(&folder),
            [files_of(2), files_of(3), files_of(4)].concat()
        );
        let croatian = std::fs::read_to_string(folder.join(&files_of(3)[1])).unwrap();
        assert!(croatian.contains("Film one-3, in hr"), "{croatian}");
    }));
    exit(&data, &mut app);
    if let Err(e) = first {
        std::panic::resume_unwind(e);
    }
    let mut store = json(&saved).unwrap();
    assert_eq!(store["jobs"].as_array().map(Vec::len), Some(0), "{store}");
    assert_eq!(store["done"].as_array().map(Vec::len), Some(3), "{store}");
    let list = json(&data.join("downloads.json")).unwrap();
    for item in list["items"].as_array().unwrap() {
        assert_eq!(item["status"], "Complete", "{item}");
        assert_eq!(
            item["video"]["list"]["missing"],
            serde_json::json!(["German"]),
            "{item}"
        );
    }

    // The whole list again: only its first video isn't there.
    store["jobs"] = serde_json::json!([job(11, &page, &folder, 1)]);
    store["batches"] = serde_json::json!([{ "id": 11, "title": "Lab Channel" }]);
    write(store);
    let mut app = start(&data, &dl);
    let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for("end of the list downloaded again", &data, 200, || {
            log(&data)
                .contains("a playlist has ended: 1 added, 3 there already, 1 without subtitles")
        });
        let all = [files_of(1), files_of(2), files_of(3), files_of(4)].concat();
        assert_eq!(names(&folder), all);
    }));
    exit(&data, &mut app);
    if let Err(e) = again {
        std::panic::resume_unwind(e);
    }
}
