//! What people expect of a player beyond playing: going past a series' opening, the next episode
//! offered, the sound and subtitles chosen for a show kept for its next episode, subtitles and
//! sound set as they like them, small pictures on the seek bar, and plain words for a file that
//! can't be played.

use std::time::Duration;

use serde_json::json;

use super::controls::{playing, shot, windows_allowed};
use super::*;

const SECS: u32 = 300;

/// An episode of 5 minutes: its chapters (Recap, Opening, the story, Ending), two sound tracks
/// and two subtitle tracks (English, German), made with `MDM_TEST_FFMPEG`; None without it.
fn episode(dir: &Path, name: &str) -> Option<PathBuf> {
    let Some(exe) = std::env::var_os("MDM_TEST_FFMPEG") else {
        eprintln!("not run: MDM_TEST_FFMPEG isn't set");
        return None;
    };
    let mut lines = String::from(";FFMETADATA1\n");
    for (from, to, title) in [
        (0, 10, "Recap"),
        (10, 60, "Opening"),
        (60, 250, "The garden"),
        (250, 300, "Ending"),
    ] {
        lines.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1\nSTART={from}\nEND={to}\ntitle={title}\n"
        ));
    }
    for (name, text) in [
        ("en.srt", SRT_EN),
        ("de.srt", SRT_DE),
        ("chapters.txt", lines.as_str()),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let out = dir.join(name);
    let ok = std::process::Command::new(exe)
        .current_dir(dir)
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("testsrc2=duration={SECS}:size=640x360:rate=10"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=330:duration={SECS}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=660:duration={SECS}"))
        .args(["-i", "en.srt", "-i", "de.srt", "-i", "chapters.txt"])
        .args(["-map", "0", "-map", "1", "-map", "2"])
        .args(["-map", "3", "-map", "4", "-map_metadata", "5"])
        .args(["-c:v", "mpeg4", "-b:v", "400k", "-g", "20"])
        .args(["-c:a", "aac", "-b:a", "64k", "-c:s", "srt"])
        .args(["-metadata:s:a:0", "language=eng"])
        .args(["-metadata:s:a:1", "language=deu"])
        .args(["-metadata:s:s:0", "language=eng"])
        .args(["-metadata:s:s:1", "language=deu"])
        .arg(&out)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "the episode couldn't be made");
    Some(out)
}

/// The language of the track of `kind` that plays.
async fn language(p: &mut Probe, kind: &str) -> Option<String> {
    let list = p.get("track-list").await?;
    list.as_array()?
        .iter()
        .find(|t| t["type"] == kind && t["selected"] == true)
        .and_then(|t| t["lang"].as_str().map(str::to_owned))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV) and MDM_TEST_FFMPEG"]
async fn a_series_as_people_watch_one() {
    if !windows_allowed() {
        return;
    }
    let _ = tracing_subscriber::fmt()
        .with_env_filter("dannexdownloadmanager::app::player=debug")
        .with_test_writer()
        .try_init();
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(one) = episode(dir.path(), "Night.Garden.S01E01.mkv") else {
        return;
    };
    let two = dir.path().join("Night.Garden.S01E02.mkv");
    std::fs::copy(&one, &two).unwrap();
    let both = [one, two.clone()];
    let (mut p, task) = playing(&player, dir.path(), 9901, &both).await;

    // Past the recap, then past the opening.
    let card = "user-data/ddm/card";
    p.becomes("Skip recap is offered", card, json!("skip"))
        .await;
    p.click("skip").await;
    p.until(
        "the recap skipped",
        "time-pos",
        Duration::from_secs(5),
        at_least(10.0),
    )
    .await;
    p.click("skip").await;
    p.until(
        "the opening skipped",
        "time-pos",
        Duration::from_secs(5),
        at_least(60.0),
    )
    .await;
    p.becomes("nothing to skip in the story", card, json!(""))
        .await;

    // The seek bar's small picture, made from the file beside the playing.
    let rest = p.rest().await;
    let bar = p.spot("seek", rest).await;
    p.point(bar.along(0.5)).await;
    p.until(
        "the small picture",
        "user-data/ddm/peek",
        Duration::from_secs(15),
        |v| v.as_str().is_some_and(|s| !s.is_empty()),
    )
    .await;
    shot(&mut p, "series-1-peek").await;
    p.point(rest).await;
    p.becomes("gone with the pointer", "user-data/ddm/peek", json!(""))
        .await;

    // German sound and subtitles, larger, the sound louder: in the menus.
    p.click("audio").await;
    p.click("menu:audio:2").await;
    p.becomes("the German sound", "aid", json!(2)).await;
    p.click("subs").await;
    p.click("menu:subs:2").await;
    p.becomes("the German subtitles", "sid", json!(2)).await;
    p.click("subs").await;
    p.click("menu:subs:size:more").await;
    p.until("larger", "sub-scale", Duration::from_secs(5), |v| {
        v.as_f64().is_some_and(|s| s > 1.05)
    })
    .await;
    shot(&mut p, "series-2-subtitles").await;
    p.key("ESC").await;
    tokio::time::sleep(Duration::from_secs(1)).await;

    // Near its end the next episode is offered, and played by its button.
    p.send(&[json!("seek"), json!(285), json!("absolute")])
        .await;
    p.becomes("the next episode is offered", card, json!("next"))
        .await;
    shot(&mut p, "series-3-next").await;
    p.click("next-now").await;
    p.becomes("the next episode", "playlist-pos", json!(1))
        .await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(15),
        at_least(0.5),
    )
    .await;
    assert_eq!(language(&mut p, "audio").await.as_deref(), Some("deu"));
    super::controls::close(p, task).await;

    // Another day: the second episode alone starts with what was chosen in the first.
    let (mut p, task) = playing(&player, dir.path(), 9902, std::slice::from_ref(&two)).await;
    assert_eq!(language(&mut p, "audio").await.as_deref(), Some("deu"));
    assert_eq!(language(&mut p, "sub").await.as_deref(), Some("deu"));
    assert!(p.num("sub-scale").await > 1.05, "the subtitles' size");
    super::controls::close(p, task).await;
    let kept = memory::Memory::load(&dir.path().join("player-data"));
    assert_eq!(kept.tracks.len(), 1, "{:?}", kept.tracks);
    assert!(
        !dir.path().join("player-data/peek").exists()
            || std::fs::read_dir(dir.path().join("player-data/peek"))
                .unwrap()
                .next()
                .is_none(),
        "the small pictures go with their player"
    );
}

/// A file that isn't a video: alone, the player closes and DDM says why; before a good one, it
/// is said in the player, which plays the good one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn a_file_that_cant_be_played_says_so() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("Broken.mkv");
    std::fs::write(&bad, vec![7u8; 200_000]).unwrap();
    let good = super::controls::clip(&player, dir.path(), "Good", 20, 320, 180);
    let plan = |item: u64, files: &[&PathBuf]| Plan {
        item,
        label: "a list".to_owned(),
        entries: files.iter().map(|f| file_entry(f)).collect(),
        start: 0,
        torrent: None,
        remote: None,
        watch: None,
    };
    let data = dir.path().join("player-data");
    let offscreen = args::Window::Offscreen;
    let (_, _orders, task) = run_in(
        plan(9903, &[&bad]),
        &player,
        &data,
        Tuning::default(),
        offscreen,
    );
    let why = tokio::time::timeout(Duration::from_secs(30), task)
        .await
        .expect("it closes by itself")
        .unwrap()
        .expect_err("nothing of it played");
    println!("{why}");
    assert!(why.contains("Broken.mkv"), "{why}");

    let (path, _orders, task) = run_in(
        plan(9904, &[&bad, &good]),
        &player,
        &data,
        Tuning::default(),
        offscreen,
    );
    let mut p = Probe::connect(&path).await;
    p.until(
        "the good one plays",
        "time-pos",
        Duration::from_secs(30),
        at_least(0.2),
    )
    .await;
    let said = p.get("user-data/ddm/toast").await;
    assert!(
        said.as_ref()
            .and_then(Value::as_str)
            .is_some_and(|t| t.contains("Broken.mkv")),
        "{said:?}"
    );
    p.send(&[json!("quit")]).await;
    tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .unwrap()
        .unwrap()
        .expect("the good one played");
}
