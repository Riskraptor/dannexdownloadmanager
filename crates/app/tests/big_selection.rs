//! A big list with every row selected (Ctrl+A) stays smooth: the buttons and the menus ask at
//! every frame what the selected downloads allow, and that must not look each one up in the whole
//! list. The real app off the screens, with a data folder of its own, 10,000 made-up rows, all
//! selected, scrolling by themselves for five seconds (framestats.rs); its log has the frames'
//! times.
//!
//! It opens a window, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test big_selection -- --ignored --nocapture`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

/// The line of the app's log that has `what`, if it is there yet.
fn logged(data: &Path, what: &str) -> Option<String> {
    let dir = std::fs::read_dir(data.join("logs")).ok()?;
    dir.flatten()
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .find_map(|t| t.lines().find(|l| l.contains(what)).map(str::to_owned))
}

#[test]
#[ignore = "opens the app's window (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn ten_thousand_rows_selected_scroll_smoothly() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true, "language": "en",
        "extension_never_ask": true, "clipboard_autostart": false, "phone_card_shown": true,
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
        .env("MDM_DATA_DIR", &data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_REACH", "loopback")
        .env("MDM_FRAME_STATS", "1")
        .env("MDM_SYNTHETIC_LIST", "10000")
        .env("MDM_BENCH_SCROLL", "5")
        .env("MDM_BENCH_SELECTED", "1")
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(120);
    let line = loop {
        if let Some(l) = logged(&data, "scroll bench:") {
            break Some(l);
        }
        if app.try_wait().unwrap().is_some() || Instant::now() > until {
            break None;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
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
    let line = line.expect("the scroll's frame times in the log");
    println!("{line}");
    // "... ui avg 12.34 ms p50 ...": a build for developers, on a busy computer, has room here;
    // a look through the whole list for each selected row took seconds a frame.
    let avg: f32 = line
        .split("ui avg ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no average in: {line}"));
    assert!(avg < 100.0, "{avg} ms a frame with every row selected");
}
