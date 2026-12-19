//! An ordinary download played while it downloads, with the real player: an MP4 whose index is at
//! its end (what a phone or an encoder writes), the hardest case: nothing shows before its last
//! bytes are there.

use std::time::{Duration, Instant};

use serde_json::json;

use super::waits::{SECS, film};
use super::*;
use crate::app::player::web::{Now, Served, WebFile};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV) and MDM_TEST_FFMPEG"]
async fn a_video_from_the_web_plays_while_it_downloads() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("dannexdownloadmanager::app::player=debug")
        .with_test_writer()
        .try_init();
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(_) = film(dir.path()) else { return };
    let site = dir.path().join("site");
    std::fs::create_dir(&site).unwrap();
    let made = std::process::Command::new(std::env::var_os("MDM_TEST_FFMPEG").unwrap())
        .current_dir(dir.path())
        .args(["-v", "error", "-nostdin", "-y", "-i", "film.mkv"])
        .args(["-map", "0:v", "-map", "0:a", "-c", "copy", "site/Film.mp4"])
        .status()
        .is_ok_and(|s| s.success());
    assert!(made, "the MP4 couldn't be made");
    let film = std::fs::read(site.join("Film.mp4")).unwrap();
    let (size, need) = (film.len() as u64, film.len() as u64 / u64::from(SECS));
    let server = mdm_labserver::LabServer::start(mdm_labserver::Config {
        files: Some(site),
        ..Default::default()
    })
    .await
    .unwrap();
    // Three times what the film needs: the whole of it takes a third of its length.
    let got = dir.path().join("got");
    std::fs::create_dir(&got).unwrap();
    let dl = mdm_engine::Download::start(
        mdm_engine::Request {
            url: server.url("/files/Film.mp4").parse().unwrap(),
            headers: Default::default(),
            dest: mdm_engine::Destination::Dir(got),
        },
        mdm_engine::Options {
            max_connections: 8,
            speed_limit: Some(need * 3),
            parts_beside: true,
            ..Default::default()
        },
    );
    while dl.snapshot().downloaded == 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let file = WebFile::new(
        size,
        Now {
            reading: Some(dl.reading()),
            rate: (need * 3) as f64,
            ..Now::default()
        },
    );
    let mut entry = file_entry(&dl.reading().file().unwrap());
    entry.from = From::Remote(0);
    let plan = Plan {
        item: 9820,
        label: "Film.mp4".into(),
        start: 0,
        torrent: None,
        remote: Some(Remote {
            files: Arc::new(Served(file.clone())),
            names: vec![(entry.name.clone(), false)],
        }),
        entries: vec![entry],
        watch: None,
    };
    let began = Instant::now();
    let (path, _orders, task) = run(plan, &player, &dir.path().join("player-data"));
    let mut p = Probe::connect(&path).await;
    let limit = Duration::from_secs(40);
    p.until("it plays", "time-pos", limit, at_least(1.0)).await;
    let first = began.elapsed();
    // Far ahead of what has come.
    let there = dl.reading().there_from(0);
    assert!(there < size * 6 / 10, "{there} of {size} had come already");
    let asked = Instant::now();
    p.send(&[json!("seek"), json!(120), json!("absolute")])
        .await;
    p.until("it plays there", "time-pos", limit, at_least(120.5))
        .await;
    let seek = asked.elapsed();
    println!(
        "a film of {size} bytes at three times its rate: first second after {first:?}, a seek {seek:?}"
    );
    assert!(dl.snapshot().downloaded < size, "it was all there already");
    p.send(&[json!("quit")]).await;
    let measured = tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    println!("{measured:?}");
    assert!(first < Duration::from_secs(12), "{first:?}");
    assert!(seek < Duration::from_secs(5), "{seek:?}");
    // The player gone, the download ends as any other.
    drop(file);
    dl.set_speed_limit(None);
    let out = dl.wait().await.expect("it ends");
    assert!(std::fs::read(out.path).unwrap() == film);
}
