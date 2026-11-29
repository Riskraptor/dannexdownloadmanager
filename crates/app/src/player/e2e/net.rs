//! From the network: legal torrents (webtorrent.io's films, archive.org's public-domain items).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

/// webtorrent.io's Sintel (its film and its subtitle files, with web seeds): it plays with its
/// subtitles in their languages, and a seek near its end plays there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "network: streams webtorrent.io's Sintel torrent"]
async fn net_sintel_streams_with_its_subtitles_and_seeks_near_the_end() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let (t, hash) = from_the_web(
        dir.path(),
        "https://webtorrent.io/torrents/sintel.torrent",
        |_| None,
    )
    .await;
    let plan = plan_for(9301, &t, &hash, None);
    assert_eq!(plan.entries[plan.start].name, "Sintel.mp4");
    let subs = plan.entries[plan.start].subs.len();
    let started = Instant::now();
    let (path, _o, task) = run(plan, &player, &dir.path().join("data"));
    let mut p = Probe::connect(&path).await;
    p.until(
        "Sintel plays",
        "time-pos",
        Duration::from_secs(240),
        at_least(2.0),
    )
    .await;
    let first = started.elapsed();
    let tracks = p
        .until(
            "its subtitles",
            "track-list",
            Duration::from_secs(120),
            |t| sub_langs(t, true).len() >= subs,
        )
        .await;
    let langs = sub_langs(&tracks, true);
    assert_eq!(langs.len(), subs, "{tracks}");
    assert!(
        langs.len() >= 5 && langs.contains(&"en".to_owned()),
        "{langs:?}"
    );
    assert_eq!(p.get("media-title").await, Some(json!("Sintel.mp4")));
    let len = p.get("duration").await.and_then(|v| v.as_f64()).unwrap();
    let seek = Instant::now();
    p.send(&[json!("seek"), json!(len - 30.0), json!("absolute")])
        .await;
    p.until(
        "near the end",
        "time-pos",
        Duration::from_secs(240),
        at_least(len - 28.0),
    )
    .await;
    let seeked = seek.elapsed();
    p.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    println!(
        "Sintel: played after {first:?}; {} subtitle tracks {langs:?}; a seek to {:.0} s of {len:.0} played after {seeked:?}",
        langs.len(),
        len - 30.0
    );
}

/// webtorrent.io's Big Buck Bunny and Tears of Steel each start playing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "network: streams webtorrent.io's Big Buck Bunny and Tears of Steel torrents"]
async fn net_big_buck_bunny_and_tears_of_steel_play() {
    let player = the_player().await;
    for (n, url) in [
        "https://webtorrent.io/torrents/big-buck-bunny.torrent",
        "https://webtorrent.io/torrents/tears-of-steel.torrent",
    ]
    .iter()
    .enumerate()
    {
        let dir = tempfile::tempdir().unwrap();
        let (t, hash) = from_the_web(dir.path(), url, |_| None).await;
        let plan = plan_for(9400 + n as u64, &t, &hash, None);
        let name = plan.entries[plan.start].name.clone();
        let started = Instant::now();
        let (path, _o, task) = run(plan, &player, &dir.path().join("data"));
        let mut p = Probe::connect(&path).await;
        p.until(&name, "time-pos", Duration::from_secs(240), at_least(2.0))
            .await;
        let first = started.elapsed();
        let subs = sub_langs(&p.get("track-list").await.unwrap(), true);
        p.send(&[json!("quit")]).await;
        let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
        println!("{name}: played after {first:?}, subtitles {subs:?}");
    }
}

/// archive.org's Sintel MKV (1080p, ten subtitle tracks inside it): only it chosen from the item's
/// torrent, it plays with its embedded subtitles.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "network: streams archive.org's Sintel MKV"]
async fn net_an_mkv_plays_with_its_embedded_subtitles() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let mkv = |files: &[mdm_torrent::FileEntry]| {
        files
            .iter()
            .position(|f| f.path.to_string_lossy().ends_with(".mkv"))
    };
    let (t, hash) = from_the_web(
        dir.path(),
        "https://archive.org/download/sintel.-2010.1080p/sintel.-2010.1080p_archive.torrent",
        |f| mkv(f).map(|i| vec![i]),
    )
    .await;
    let (files, _, _) = t.seen_files(&hash).unwrap();
    let picked = mkv(&files).expect("the item's MKV");
    let plan = plan_for(9501, &t, &hash, Some(picked));
    let started = Instant::now();
    let (path, _o, task) = run(plan, &player, &dir.path().join("data"));
    let mut p = Probe::connect(&path).await;
    p.until(
        "the MKV plays",
        "time-pos",
        Duration::from_secs(300),
        at_least(2.0),
    )
    .await;
    let first = started.elapsed();
    let tracks = p.get("track-list").await.unwrap();
    let inside = sub_langs(&tracks, false);
    assert!(inside.len() >= 5, "{tracks}");
    p.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    println!("Sintel MKV: played after {first:?}; embedded subtitles {inside:?}");
}

/// A public-domain album from archive.org: its tracks in order, the next one played by the
/// player.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "network: streams a public-domain album from archive.org"]
async fn net_an_album_from_archive_org_plays_in_order() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let id = std::env::var("MDM_TEST_ALBUM").unwrap_or_else(|_| ALBUM.to_owned());
    // Its first three tracks by name only (the whole album is gigabytes).
    let mp3s = |files: &[mdm_torrent::FileEntry]| {
        let mut list: Vec<usize> = (0..files.len())
            .filter(|&i| {
                files[i]
                    .path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".mp3")
            })
            .collect();
        list.sort_by(|&a, &b| {
            mdm_torrent::media::natural_cmp(
                &files[a].path.to_string_lossy(),
                &files[b].path.to_string_lossy(),
            )
        });
        list.truncate(3);
        (!list.is_empty()).then_some(list)
    };
    let (t, hash) = from_the_web(
        dir.path(),
        &format!("https://archive.org/download/{id}/{id}_archive.torrent"),
        mp3s,
    )
    .await;
    let mut plan = plan_for(9601, &t, &hash, None);
    // The tracks chosen (the rest of the album isn't downloaded).
    let (_, chosen, _) = t.seen_files(&hash).unwrap();
    let chosen = chosen.unwrap_or_default();
    plan.entries
        .retain(|e| matches!(e.from, From::Torrent(i) if chosen.contains(&i)));
    plan.start = 0;
    assert!(plan.entries.len() >= 2, "{:?}", plan.entries);
    assert!(plan.entries.iter().all(|e| !e.video));
    let names: Vec<String> = plan.entries.iter().map(|e| e.name.clone()).collect();
    let (path, _o, task) = run(plan, &player, &dir.path().join("data"));
    let mut p = Probe::connect(&path).await;
    p.until(
        "the first track",
        "time-pos",
        Duration::from_secs(240),
        at_least(1.0),
    )
    .await;
    p.send(&[json!("playlist-next")]).await;
    p.until(
        "the second track",
        "playlist-pos",
        Duration::from_secs(60),
        |v| *v == json!(1),
    )
    .await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(240),
        at_least(1.0),
    )
    .await;
    p.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    println!(
        "album {id}: {} tracks, played the first two: {:?}",
        names.len(),
        &names[..2]
    );
}

/// The album: Musopen's Complete Chopin Collection on archive.org (CC0, public domain;
/// `MDM_TEST_ALBUM` picks another item).
const ALBUM: &str = "musopen-chopin";

/// The real window once, off the screens (`Window::Offscreen`: far below and right of them), for
/// the report: Sintel streamed from its torrent, paused on a line of its subtitles with the
/// controls shown, captured by tools/lab/cap-own.ps1 (each window draws itself: nothing of the
/// screen). `MDM_SHOT=<file.png>` names the picture.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "network and a window (off the screens): the report's picture"]
async fn net_the_window_off_screen_for_the_report() {
    let Some(out) = std::env::var_os("MDM_SHOT").map(PathBuf::from) else {
        return;
    };
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let (t, hash) = from_the_web(
        dir.path(),
        "https://webtorrent.io/torrents/sintel.torrent",
        |_| None,
    )
    .await;
    let plan = plan_for(9801, &t, &hash, None);
    let ipc = ipc::new_path();
    let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = tokio::runtime::Handle::current();
    let (p2, data, path) = (player.clone(), dir.path().join("data"), ipc.clone());
    let task = tokio::spawn(async move {
        session(
            &handle,
            plan,
            p2,
            args::Window::Offscreen,
            rx,
            Some(data),
            path,
            Tuning::default(),
        )
        .await
    });
    let mut p = Probe::connect(&ipc).await;
    p.until(
        "Sintel plays",
        "time-pos",
        Duration::from_secs(240),
        at_least(1.0),
    )
    .await;
    // A line of its subtitles ("What brings you to the land of the gatekeepers?").
    p.send(&[json!("seek"), json!(108), json!("absolute")])
        .await;
    p.until(
        "the line",
        "time-pos",
        Duration::from_secs(240),
        at_least(110.5),
    )
    .await;
    p.send(&[json!("set_property"), json!("pause"), json!(true)])
        .await;
    // DDM's controls shown (as the pointer resting nowhere on them would leave them).
    p.send(&[
        json!("script-message"),
        json!("ddm-controls-test"),
        json!("-1"),
        json!("-1"),
    ])
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    // What the player shows, drawn by itself (its picture, the subtitle, its controls): sure to
    // come out on a desktop nobody sees (`*-picture.png`).
    let picture = out.with_file_name(format!(
        "{}-picture.png",
        out.file_stem().unwrap().to_string_lossy()
    ));
    p.send(&[
        json!("screenshot-to-file"),
        json!(picture.display().to_string()),
        json!("window"),
    ])
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let pid = p.get("pid").await.and_then(|v| v.as_u64()).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lab/cap-own.ps1");
    let shot = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .args(["-ProcName", "mpv", "-ProcessId", &pid.to_string(), "-Out"])
        .arg(&out)
        .output()
        .unwrap();
    println!(
        "{}{}",
        String::from_utf8_lossy(&shot.stdout),
        String::from_utf8_lossy(&shot.stderr)
    );

    p.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
    assert!(out.is_file());
}
