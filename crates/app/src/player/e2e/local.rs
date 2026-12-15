//! On this computer only: a local swarm, the player headless.

use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

/// A series of two 40-second episodes, each with its subtitle file (its language in its name),
/// and a cover: streamed as a playlist from DDM's server. The first plays with its English
/// subtitles and its title; the player moves to the next (its German subtitles, the app told
/// which file plays); played to its end, the player closes. Where the first was left is
/// remembered, and played again it starts there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn a_torrent_streams_as_a_playlist_switched_and_remembered() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_test_writer()
        .try_init();
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("media");
    std::fs::create_dir_all(&media).unwrap();
    let (e1, e2) = (media.join("e1.mkv"), media.join("e2.mkv"));
    let mk = ["--ovc=mpeg4", "--of=matroska"];
    encode(
        &player.exe,
        "av://lavfi:testsrc=duration=40:size=320x240:rate=25",
        &e1,
        &mk,
    );
    encode(
        &player.exe,
        "av://lavfi:testsrc2=duration=40:size=320x240:rate=25",
        &e2,
        &mk,
    );
    let files = [
        ("Show.S01E01.mkv", std::fs::read(&e1).unwrap()),
        ("Show.S01E02.mkv", std::fs::read(&e2).unwrap()),
        ("Show.S01E01.en.srt", SRT_EN.as_bytes().to_vec()),
        ("Show.S01E02.de.srt", SRT_DE.as_bytes().to_vec()),
        ("cover.jpg", vec![0xFF, 0xD8, 0xFF, 0xD9]),
    ];
    // 2 MB/s: streamed as it comes.
    let sw = swarm(dir.path(), "Show", &files, Some(2 << 20)).await;
    let plan = plan_for(9001, &sw.leecher, &sw.hash, None);
    assert_eq!(plan.entries.len(), 2);
    let (keys, e2_index) = (
        plan.entries
            .iter()
            .map(|e| e.key.clone())
            .collect::<Vec<_>>(),
        match plan.entries[1].from {
            From::Torrent(i) => i,
            From::Disk(_) | From::Remote(_) => unreachable!(),
        },
    );
    let data = dir.path().join("player-data");
    let started = Instant::now();
    let (path, _orders, task) = run(plan, &player, &data);
    let mut probe = Probe::connect(&path).await;
    probe
        .until(
            "the first episode plays",
            "time-pos",
            Duration::from_secs(60),
            at_least(1.0),
        )
        .await;
    let first = started.elapsed();
    assert_eq!(probe.get("playlist-count").await, Some(json!(2)));
    assert_eq!(probe.get("playlist-pos").await, Some(json!(0)));
    assert_eq!(
        probe.get("media-title").await,
        Some(json!("Show.S01E01.mkv"))
    );
    // Its subtitle file, from the torrent, in English (added beside the playing).
    let tracks = probe
        .until(
            "its subtitles",
            "track-list",
            Duration::from_secs(30),
            |t| !sub_langs(t, true).is_empty(),
        )
        .await;
    assert_eq!(sub_langs(&tracks, true), ["en"], "{tracks}");
    // The subtitle shown (the interface's language, else English).
    probe
        .until(
            "its subtitles shown",
            "current-tracks/sub/lang",
            Duration::from_secs(10),
            |v| *v == json!("en"),
        )
        .await;
    // To its middle, then the next episode.
    probe
        .send(&[json!("seek"), json!(20), json!("absolute")])
        .await;
    probe
        .until(
            "the seek in the first",
            "time-pos",
            Duration::from_secs(30),
            at_least(20.0),
        )
        .await;
    probe.send(&[json!("playlist-next")]).await;
    let switched = Instant::now();
    probe
        .until(
            "the second episode",
            "playlist-pos",
            Duration::from_secs(30),
            |v| *v == json!(1),
        )
        .await;
    probe
        .until(
            "the second episode plays",
            "time-pos",
            Duration::from_secs(60),
            at_least(1.0),
        )
        .await;
    let next = switched.elapsed();
    assert_eq!(
        probe.get("media-title").await,
        Some(json!("Show.S01E02.mkv"))
    );
    let tracks = probe
        .until(
            "its subtitles",
            "track-list",
            Duration::from_secs(30),
            |t| !sub_langs(t, true).is_empty(),
        )
        .await;
    assert_eq!(sub_langs(&tracks, true), ["de"], "{tracks}");
    // Near its end: it plays to it, and the player closes (the playlist is over).
    probe
        .send(&[json!("seek"), json!(37), json!("absolute")])
        .await;
    let ended = tokio::time::timeout(Duration::from_secs(60), task)
        .await
        .expect("the player closed at the playlist's end")
        .unwrap();
    let measured = ended.expect("it played");
    assert!(measured.first_frame.is_some(), "{measured:?}");
    let events = events_for(9001);
    assert!(
        events.contains(&Event::Playing {
            item: 9001,
            hash: sw.hash.clone(),
            index: e2_index
        }),
        "{events:?}"
    );
    let mem = memory::Memory::load(&data);
    let left = mem
        .start(&keys[0])
        .unwrap_or_else(|| panic!("the first episode's place: {mem:?}"));
    assert!((19.0..=24.0).contains(&left), "{left}");
    assert_eq!(mem.start(&keys[1]), None, "played to its end");
    // Played again from the first: it starts where it was left.
    let plan = plan_for(9002, &sw.leecher, &sw.hash, None);
    assert_eq!(plan.start, 0);
    let (path, orders, task) = run(plan, &player, &data);
    let mut probe = Probe::connect(&path).await;
    let resumed = probe
        .until("it plays again", "time-pos", Duration::from_secs(60), |v| {
            v.as_f64().is_some()
        })
        .await;
    assert!(
        resumed.as_f64().unwrap() >= left - 1.0,
        "{resumed} < {left}"
    );
    // DDM closes: the player quits.
    let _ = orders.send(Order::Quit);
    tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .expect("the player quit when told")
        .unwrap()
        .unwrap();
    println!(
        "series: first episode played after {first:?}, the next {next:?} after playlist-next; first left at {left:.1} s, resumed at {resumed}"
    );
    drop(sw.seeder);
}

/// A slow torrent: the player waits for the first pieces (it stays open, nothing fails) and
/// plays once they come. Two players at once on it; one killed, its session ends and the other
/// plays on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn a_slow_torrent_waits_two_players_play_and_one_is_killed() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("v.mkv");
    encode(
        &player.exe,
        "av://lavfi:testsrc=duration=60:size=320x240:rate=25",
        &video,
        &["--ovc=mpeg4", "--of=matroska"],
    );
    let files = [
        ("Clip.mkv", std::fs::read(&video).unwrap()),
        ("readme.txt", b"x".to_vec()),
    ];
    // 1 KB/s: nothing to play for a long while.
    let sw = swarm(dir.path(), "Clip", &files, Some(1024)).await;
    let data = dir.path().join("player-data");
    let (path_a, _a, task_a) = run(plan_for(9101, &sw.leecher, &sw.hash, None), &player, &data);
    let mut a = Probe::connect(&path_a).await;
    // Ten seconds of waiting: still open, no error, next to nothing played (the session's first
    // bytes come in a burst before its limit holds).
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert!(a.get("pid").await.is_some(), "the player gave up waiting");
    assert!(!task_a.is_finished());
    let early = a
        .get("time-pos")
        .await
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    assert!(early < 5.0, "{early}");
    // The pieces come: it plays.
    sw.seeder.set_upload_limit(None);
    let came = Instant::now();
    a.until(
        "it plays once the pieces come",
        "time-pos",
        Duration::from_secs(60),
        at_least(1.0),
    )
    .await;
    let waited = came.elapsed();
    // A second player at once, on the same torrent: its own server, port, token and pipe.
    let (path_b, _b, task_b) = run(plan_for(9102, &sw.leecher, &sw.hash, None), &player, &data);
    let mut b = Probe::connect(&path_b).await;
    b.until(
        "the second player plays",
        "time-pos",
        Duration::from_secs(60),
        at_least(1.0),
    )
    .await;
    let before = a.get("time-pos").await.and_then(|v| v.as_f64()).unwrap();
    // The first killed: its session ends at once.
    let pid = a.get("pid").await.and_then(|v| v.as_u64()).unwrap();
    let killed = if cfg!(windows) {
        std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output()
    } else {
        std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output()
    };
    assert!(killed.is_ok_and(|o| o.status.success()));
    let res = tokio::time::timeout(Duration::from_secs(15), task_a)
        .await
        .expect("the killed player's session ended")
        .unwrap();
    assert!(res.is_ok(), "{res:?}");
    // The other plays on.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let now = b.get("time-pos").await.and_then(|v| v.as_f64()).unwrap();
    assert!(now > 2.0, "{now}");
    b.send(&[json!("quit")]).await;
    tokio::time::timeout(Duration::from_secs(15), task_b)
        .await
        .expect("the second player closed")
        .unwrap()
        .unwrap();
    println!(
        "slow torrent: waited 10 s open without error; played {waited:?} after the pieces came; the killed player was at {before:.1} s"
    );
}

/// An album (sounds only): its tracks in order, the next one played by the player itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn an_album_plays_its_tracks_in_order() {
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let (t1, t2) = (dir.path().join("t1.flac"), dir.path().join("t2.flac"));
    let flac = ["--oac=flac", "--of=flac"];
    encode(
        &player.exe,
        "av://lavfi:sine=frequency=440:duration=6",
        &t1,
        &flac,
    );
    encode(
        &player.exe,
        "av://lavfi:sine=frequency=660:duration=6",
        &t2,
        &flac,
    );
    let files = [
        ("02 Second.flac", std::fs::read(&t2).unwrap()),
        ("01 First.flac", std::fs::read(&t1).unwrap()),
        ("cover.jpg", vec![0xFF, 0xD8, 0xFF, 0xD9]),
    ];
    let sw = swarm(dir.path(), "Album", &files, None).await;
    let plan = plan_for(9201, &sw.leecher, &sw.hash, None);
    assert_eq!(
        plan.entries
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["01 First.flac", "02 Second.flac"]
    );
    let (path, _o, task) = run(plan, &player, &dir.path().join("data"));
    let mut p = Probe::connect(&path).await;
    p.until(
        "the first track",
        "time-pos",
        Duration::from_secs(30),
        at_least(0.5),
    )
    .await;
    assert_eq!(p.get("playlist-pos").await, Some(json!(0)));
    assert_eq!(p.get("current-tracks/video").await, None, "no picture");
    p.send(&[json!("playlist-next")]).await;
    p.until(
        "the second track",
        "playlist-pos",
        Duration::from_secs(20),
        |v| *v == json!(1),
    )
    .await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(20),
        at_least(0.5),
    )
    .await;
    p.send(&[json!("quit")]).await;
    tokio::time::timeout(Duration::from_secs(15), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
