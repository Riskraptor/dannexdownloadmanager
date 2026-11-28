//! The Library in the real app, off the screens, with a data folder of its own: three finished
//! downloads (two episodes of a show and a film, clips made by the player's own encoder), the
//! first episode left at 30 s of its 120 in the player's memory. The app's Library finds them
//! (a show of two episodes, a film, the episode in Continue watching); its Continue watching's
//! first entry played (`/show library:play`) starts the Dannex Player, headless, with the show's
//! two episodes, at the place it was left: stopped a few seconds later, the place it remembers
//! is past 30 s (from the start it would be a few seconds in, and not remembered at all).
//!
//! It opens windows and needs the player, so it runs on request:
//! `MDM_TEST_MPV=<mpv.exe> cargo test -p mdm-app --test library -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

fn log(data: &Path) -> String {
    std::fs::read_to_string(data.join("logs").join("ddm.log")).unwrap_or_default()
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

/// A clip of `secs` seconds from the player's test source, made by the player itself.
fn clip(mpv: &Path, source: &str, secs: u32, out: &Path) {
    let ok = Command::new(mpv)
        .args(["--no-config", "--really-quiet"])
        .arg(format!(
            "av://lavfi:{source}=duration={secs}:size=320x240:rate=25"
        ))
        .arg(format!("--o={}", out.display()))
        .args(["--ovc=mpeg4", "--of=matroska"])
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok && out.is_file(), "the player made {}", out.display());
}

fn finished(id: u64, path: &Path, added: i64) -> serde_json::Value {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    serde_json::json!({
        "id": id, "url": format!("https://files.example/{name}"), "file_name": name,
        "dest": path, "size": 1, "downloaded": 1, "status": "Complete",
        "category": "Video", "description": "", "last_try": null, "error": null,
        "resumable": null, "log": [[added, "Complete"]],
    })
}

/// The players the app started (its children named mpv), ended at once.
fn kill_players(app: &Child) {
    let pid = app.id();
    if cfg!(windows) {
        let script = format!(
            "Get-CimInstance Win32_Process -Filter \"ParentProcessId={pid}\" | \
             Where-Object {{ $_.Name -like 'mpv*' }} | \
             ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}"
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status();
    } else {
        let _ = Command::new("pkill")
            .args(["-9", "-P", &pid.to_string(), "mpv"])
            .status();
    }
}

#[test]
#[ignore = "opens windows and needs the player (MDM_TEST_MPV); run on request"]
fn the_library_plays_from_where_it_was_left() {
    let Some(mpv) = std::env::var_os("MDM_TEST_MPV").map(PathBuf::from) else {
        eprintln!("MDM_TEST_MPV isn't set: skipped");
        return;
    };
    let (major, minor) = mdm_tools::mpv::ask_version(&mpv).expect("MDM_TEST_MPV answers as mpv");
    let dir = tempfile::tempdir().unwrap();
    let (data, media) = (dir.path().join("data"), dir.path().join("media"));
    for d in [
        &data,
        &media,
        &data.join("player"),
        &data.join("tools").join("mpv"),
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    let show_dir = media.join("Northern Lights");
    std::fs::create_dir_all(&show_dir).unwrap();
    let e1 = show_dir.join("Northern.Lights.S01E01.Arrival.mkv");
    let e2 = show_dir.join("Northern.Lights.S01E02.Drift.mkv");
    let film = media.join("Test.Pattern.2026.mkv");
    clip(&mpv, "testsrc", 120, &e1);
    clip(&mpv, "testsrc2", 120, &e2);
    clip(&mpv, "smptebars", 20, &film);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "torrent_dht": false,
        "torrent_lsd": false, "torrent_upnp": false, "torrent_incoming": false,
    });
    let items = [
        finished(1, &e1, now - 300),
        finished(2, &e2, now - 300),
        finished(3, &film, now - 200),
    ];
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 4, "items": items, "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    // The first episode left at 30 s of its 120 (the player's memory, its key the file's path).
    let key = format!("f:{}", e1.display());
    std::fs::write(
        data.join("player").join("memory.json"),
        serde_json::json!({ "places": { key.clone(): { "pos": 30.0, "len": 120.0, "at": now - 60 } } })
            .to_string(),
    )
    .unwrap();
    // The player the app finds: this one, as if DDM had installed it.
    std::fs::write(
        data.join("tools").join("mpv").join("current.json"),
        serde_json::json!({ "version": format!("{major}.{minor}.0"), "exe": mpv }).to_string(),
    )
    .unwrap();
    let mut app = Command::new(APP)
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_PLAYER_HEADLESS", "1")
        .env("MDM_PLAYER_LOG", dir.path().join("mpv.log"))
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_for("main window", &data, 60, || {
            log(&data).contains("window opened: main")
        });
        show(&data, "library");
        wait_for("the Library made", &data, 30, || {
            log(&data).contains("library: 3 file(s) from 3 download(s), 0 gone")
        });
        let started = Instant::now();
        show(&data, "library:play");
        wait_for("the show's episodes played", &data, 30, || {
            let l = log(&data);
            l.contains("library: plays 2 file(s), from the first (where it was left)")
                && l.contains("plays 2 file(s) from the disk")
        });
        // A few seconds of it, then the player is ended (as a person closing it would).
        std::thread::sleep(Duration::from_secs(6));
        kill_players(&app);
        wait_for("the player closed", &data, 30, || {
            log(&data).contains("player: closed")
        });
        let memory: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.join("player").join("memory.json")).unwrap(),
        )
        .unwrap();
        let pos = memory["places"][&key]["pos"]
            .as_f64()
            .unwrap_or_else(|| panic!("the episode's place: {memory}"));
        assert!(
            (31.0..105.0).contains(&pos),
            "played from where it was left, not its start: {pos}"
        );
        println!(
            "library: played from 30 s, left at {pos:.1} s, {:?} after Play",
            started.elapsed()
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
    kill_players(&app);
    let _ = app.kill();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
