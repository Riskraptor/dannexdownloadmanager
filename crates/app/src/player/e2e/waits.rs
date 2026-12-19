//! The player's waits: another sound track or other subtitles while a film streams, the sign a
//! person sees meanwhile, and saving what is watched without being saved.

use std::time::{Duration, Instant};

use serde_json::json;

use super::controls::{shot, windows_allowed};
use super::*;

pub(super) const SECS: u32 = 150;

/// A film as people stream them: two sound tracks (English, German) and two subtitle tracks
/// inside one MKV, about 3 Mbit/s. Made with `MDM_TEST_FFMPEG` (the player's own encoder writes one
/// sound track only); None without it.
pub(super) fn film(dir: &Path) -> Option<Vec<u8>> {
    let Some(exe) = std::env::var_os("MDM_TEST_FFMPEG") else {
        eprintln!("not run: MDM_TEST_FFMPEG isn't set");
        return None;
    };
    for (name, text) in [("en.srt", SRT_EN), ("de.srt", SRT_DE)] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let out = dir.join("film.mkv");
    let picture = format!("testsrc2=duration={SECS}:size=1280x720:rate=24,noise=alls=12:allf=t");
    let (low, high) = (
        format!("sine=frequency=330:duration={SECS}"),
        format!("sine=frequency=660:duration={SECS}"),
    );
    let ok = std::process::Command::new(exe)
        .current_dir(dir)
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i", &picture])
        .args(["-f", "lavfi", "-i", &low, "-f", "lavfi", "-i", &high])
        .args(["-i", "en.srt", "-i", "de.srt"])
        .args([
            "-map", "0", "-map", "1", "-map", "2", "-map", "3", "-map", "4",
        ])
        .args([
            "-c:v", "mpeg4", "-b:v", "3M", "-maxrate", "3M", "-bufsize", "3M",
        ])
        .args(["-g", "48", "-c:a", "aac", "-b:a", "96k", "-c:s", "srt"])
        .args(["-metadata:s:a:0", "language=eng"])
        .args(["-metadata:s:a:1", "language=deu"])
        .args(["-metadata:s:s:0", "language=eng"])
        .args(["-metadata:s:s:1", "language=deu"])
        .arg(&out)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "the film couldn't be made");
    Some(std::fs::read(out).unwrap())
}

/// `prop` set to `value`, then how long until the film has gone on by half a second from where
/// it was.
async fn change(p: &mut Probe, prop: &str, value: Value) -> Duration {
    let from = p.num("time-pos").await;
    let at = Instant::now();
    p.send(&[json!("set_property"), json!(prop), value]).await;
    p.until(
        "it plays on after the change",
        "time-pos",
        Duration::from_secs(60),
        at_least(from + 0.5),
    )
    .await;
    at.elapsed()
}

/// The owner's report: changing the sound or the subtitles hangs. A film left in its middle goes
/// on there, streamed at 1.4 times what it needs; each change plays on soon, none counts as a
/// stall, and the wait is as it was afterwards. Its own subtitle files come in by themselves.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV) and MDM_TEST_FFMPEG"]
async fn another_sound_track_and_other_subtitles_while_it_streams() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("dannexdownloadmanager::app::player=debug")
        .with_test_writer()
        .try_init();
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(film) = film(dir.path()) else { return };
    let need = film.len() as u64 / u64::from(SECS);
    let files = [
        ("Film.mkv", film),
        ("Film.fr.srt", SRT_EN.as_bytes().to_vec()),
        ("Film.en.srt", SRT_EN.as_bytes().to_vec()),
    ];
    let sw = swarm(dir.path(), "Film", &files, Some(need * 14 / 10)).await;
    sw.leecher
        .set_order(
            &sw.hash,
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: true,
            },
        )
        .unwrap();
    let plan = plan_for(9801, &sw.leecher, &sw.hash, None);
    let data = dir.path().join("player-data");
    memory::Memory::edit(&data, |m| {
        m.left(
            &plan.entries[0].key,
            60.0,
            f64::from(SECS),
            super::super::talk::now(),
        );
    })
    .unwrap();
    let (path, _orders, task) = run(plan, &player, &data);
    let mut p = Probe::connect(&path).await;
    let started = Instant::now();
    p.until(
        "it goes on where it was left",
        "time-pos",
        Duration::from_secs(120),
        at_least(60.5),
    )
    .await;
    let first = started.elapsed();
    // Watched a little, as a person does before they change something.
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(60),
        at_least(72.0),
    )
    .await;
    let sound = change(&mut p, "aid", json!(2)).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let subs = change(&mut p, "sid", json!(2)).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let back = change(&mut p, "aid", json!(1)).await;
    println!(
        "a film of {need} B/s at 1.4 times that, from its middle: first picture {first:?}; another sound track {sound:?}, other subtitles {subs:?}, the first sound again {back:?}"
    );
    let tracks = p
        .until(
            "its subtitle files",
            "track-list",
            Duration::from_secs(40),
            |t| sub_langs(t, true).len() == 2,
        )
        .await;
    assert_eq!(sub_langs(&tracks, true), ["en", "fr"], "{tracks}");
    // The person's own choice stays: a file that came later didn't take its place.
    assert_eq!(p.get("sid").await, Some(json!(2)));
    p.until(
        "the wait is as it was",
        "cache-pause-wait",
        Duration::from_secs(20),
        |v| v.as_f64().is_some_and(|w| w >= 2.0),
    )
    .await;
    p.send(&[json!("quit")]).await;
    let measured = tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    println!("{measured:?}");
    assert_eq!(measured.changes, 3, "{measured:?}");
    assert_eq!(measured.stalls, 0, "{measured:?}");
    for took in [sound, subs, back] {
        assert!(took < Duration::from_secs(3), "{sound:?} {subs:?} {back:?}");
    }
    drop(sw.seeder);
}

/// What a person sees while it waits (`user-data/ddm/wait`, and in pictures): the sign with why,
/// from a torrent nobody sends yet to its first picture, then at a place in the film that isn't
/// there. Watched without saving: the mark, Save's menu, and the question once it has ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV) and MDM_TEST_FFMPEG"]
async fn the_sign_of_a_wait_and_save() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(film) = film(dir.path()) else { return };
    let need = film.len() as u64 / u64::from(SECS);
    let files = [("Film.mkv", film), ("readme.txt", b"x".to_vec())];
    let sw = swarm(dir.path(), "Film", &files, Some(1024)).await;
    let mut plan = plan_for(9802, &sw.leecher, &sw.hash, None);
    plan.watch = Some(dir.path().join("Films"));
    let (path, orders, task) = run_in(
        plan,
        &player,
        &dir.path().join("player-data"),
        Tuning::default(),
        args::Window::Offscreen,
    );
    let mut p = Probe::connect(&path).await;
    let wait = "user-data/ddm/wait";
    p.becomes("the sign of its start", wait, json!("start"))
        .await;
    tokio::time::sleep(Duration::from_secs(7)).await;
    shot(&mut p, "wait-1-start").await;
    sw.seeder.set_upload_limit(Some(need * 3));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    shot(&mut p, "wait-2-start-percent").await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(90),
        at_least(2.0),
    )
    .await;
    p.becomes("the sign is gone", wait, json!("")).await;
    // Far ahead, where nothing is yet.
    sw.seeder.set_upload_limit(Some(need / 2));
    p.send(&[json!("seek"), json!(100), json!("absolute")])
        .await;
    p.becomes("the sign of a seek", wait, json!("seek")).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    shot(&mut p, "wait-3-seek").await;
    sw.seeder.set_upload_limit(None);
    p.until(
        "it plays there",
        "time-pos",
        Duration::from_secs(60),
        at_least(101.0),
    )
    .await;
    // Not saved: Save in the bar, and its menu.
    p.key("MOUSE_ENTER").await;
    assert_ne!(p.get("user-data/ddm/unsaved").await, Some(json!("")));
    p.click("save").await;
    p.becomes("Save's menu", "user-data/ddm/menu", json!("save"))
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    shot(&mut p, "save-1-menu").await;
    p.key("ESC").await;
    // To its end: the window stays, and asks.
    p.send(&[
        json!("seek"),
        json!(f64::from(SECS) - 1.5),
        json!("absolute"),
    ])
    .await;
    p.becomes("its end", "eof-reached", json!(true)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    shot(&mut p, "save-2-end").await;
    assert!(!task.is_finished(), "the window stays for the question");
    p.click("end:save").await;
    let asked = Instant::now();
    let kept = loop {
        if let Some(e) = events_for(9802)
            .into_iter()
            .find(|e| matches!(e, Event::Keep { .. }))
        {
            break e;
        }
        assert!(
            asked.elapsed() < Duration::from_secs(10),
            "Save said nothing"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        kept,
        Event::Keep {
            item: 9802,
            folder: Some(dir.path().join("Films"))
        }
    );
    // Told by the app as well: said once, and the window goes by itself (it had ended).
    let _ = orders.send(Order::Kept);
    tokio::time::timeout(Duration::from_secs(15), task)
        .await
        .expect("saved at its end, the player closes")
        .unwrap()
        .unwrap();
    drop(sw.seeder);
}
