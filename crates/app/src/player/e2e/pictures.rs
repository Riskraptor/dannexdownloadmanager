//! The Dannex Player as a person sees it, in pictures (`MDM_PLAYER_SHOTS`): its controls over a
//! video, a song's own view, the Settings menu, and the README's picture. Each state is checked
//! too. Off the screens and on a desktop of their own, as the controls' tests
//! (`MDM_TEST_PLAYER_WINDOWS=1`).

use serde_json::json;

use super::controls::{clip, close, playing, shot, windows_allowed};
use super::*;

/// Pictures of the player as a person sees it (`MDM_PLAYER_SHOTS`): the controls over a playing
/// video, right after Forward 10 s and after the arrow key (the seek's own feedback, no stray
/// bar of the player's), paused, each menu open, the playlist open. Each state checked too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_look_in_pictures() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let videos: Vec<PathBuf> = ["Show.S01E01", "Show.S01E02", "Show.S01E03"]
        .iter()
        .map(|n| clip(&player, dir.path(), n, 60, 640, 360))
        .collect();
    let (mut p, task) = playing(&player, dir.path(), 9410, &videos).await;
    let rest = p.rest().await;
    let all = p.shown(rest).await;
    let has = |id: &str| all.iter().any(|(i, _)| i == id);
    // Over the seek bar: its time where the pointer is.
    let bar = all
        .iter()
        .find(|(i, _)| i == "seek")
        .map(|(_, s)| *s)
        .unwrap();
    p.point(bar.along(0.4)).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    shot(&mut p, "1-playing-seekbar-hover").await;
    p.click("forward").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    shot(&mut p, "2-forward-10s").await;
    p.point(rest).await;
    p.key("RIGHT").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    shot(&mut p, "3-right-key").await;
    assert_eq!(
        p.get("options/osd-bar").await,
        Some(json!(false)),
        "the player's own floating bar is off"
    );
    p.click("play").await;
    p.becomes("paused", "pause", json!(true)).await;
    p.point(rest).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    shot(&mut p, "4-paused").await;
    for (id, name) in [
        ("speed", "5-speed-menu"),
        ("subs", "6-subtitles-menu"),
        ("audio", "7-audio-menu"),
    ] {
        if !has(id) {
            eprintln!("no {id} control");
            continue;
        }
        p.click(id).await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        shot(&mut p, name).await;
        p.key("ESC").await;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if has("list") {
        p.click("list").await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        shot(&mut p, "8-playlist").await;
    }
    close(p, task).await;
}

/// A song is never a black window: a sound without a picture of its own gets the song's view
/// (its tile, its title and who sings it from its tags, the bars), the controls over it as for a
/// video; a video keeps its own look.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn a_song_has_its_own_view() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("Utapita.mka");
    encode(
        &player.exe,
        "av://lavfi:sine=frequency=440:duration=60",
        &song,
        &[
            "--oac=flac",
            "--of=matroska",
            "--oset-metadata=title=\"Utapita\",artist=\"Samba Lazaro\",album=\"Utapita\"",
        ],
    );
    let (mut p, task) = playing(&player, dir.path(), 9420, std::slice::from_ref(&song)).await;
    p.until(
        "the song's view",
        "user-data/ddm/mode",
        Duration::from_secs(10),
        |v| *v == json!("song"),
    )
    .await;
    let rest = p.rest().await;
    p.shown(rest).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    shot(&mut p, "9-song").await;
    // Its controls rest: the view stays, the bars moving.
    p.point((rest.0, 20.0)).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    shot(&mut p, "9-song-resting").await;
    assert_eq!(p.get("user-data/ddm/mode").await, Some(json!("song")));
    close(p, task).await;
}

/// Settings: Repeat this file turns repeating on and off (the gear lit while it repeats); the
/// picture's shape goes through its choices with the menu kept open; Esc closes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_settings_menu_repeats_and_shapes_the_picture() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let videos: Vec<PathBuf> = ["Clip.A", "Clip.B"]
        .iter()
        .map(|n| clip(&player, dir.path(), n, 40, 640, 360))
        .collect();
    let (mut p, task) = playing(&player, dir.path(), 9421, &videos).await;
    let rest = p.rest().await;
    p.shown(rest).await;
    p.click("more").await;
    p.becomes("the Settings menu", "user-data/ddm/menu", json!("more"))
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    shot(&mut p, "10-settings-menu").await;
    p.click("menu:more:loop-file").await;
    p.becomes("repeating", "loop-file", json!("inf")).await;
    p.click("more").await;
    p.becomes(
        "the Settings menu again",
        "user-data/ddm/menu",
        json!("more"),
    )
    .await;
    p.click("menu:more:shape").await;
    // The player says the shape as a number (16:9 = 1.777…).
    p.until(
        "16:9",
        "video-aspect-override",
        Duration::from_secs(5),
        |v| v.as_f64().is_some_and(|f| (f - 16.0 / 9.0).abs() < 0.01) || *v == json!("16:9"),
    )
    .await;
    assert_eq!(
        p.get("user-data/ddm/menu").await,
        Some(json!("more")),
        "the shape's row keeps the menu open"
    );
    p.key("ESC").await;
    p.becomes("closed", "user-data/ddm/menu", json!("")).await;
    p.click("more").await;
    p.becomes(
        "the Settings menu once more",
        "user-data/ddm/menu",
        json!("more"),
    )
    .await;
    p.click("menu:more:loop-file").await;
    p.until("not repeating", "loop-file", Duration::from_secs(5), |v| {
        *v == json!(false) || *v == json!("no")
    })
    .await;
    close(p, task).await;
}

/// The README's picture of the player (`MDM_PLAYER_SHOTS`, `readme-player-window.png`): a video
/// playing with its subtitles in five languages, a few seconds in, the controls shown and the
/// pointer resting on the picture. Its picture is made here (northern lights), nobody's film.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_readme_picture() {
    if !windows_allowed() || std::env::var_os("MDM_PLAYER_SHOTS").is_none() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("Northern Lights.mkv");
    encode(
        &player.exe,
        "av://lavfi:gradients=size=1280x720:rate=25:duration=60:speed=0.02:n=6:c0=0x02060f:\
         c1=0x0b3a5c:c2=0x18c48f:c3=0x5b2a9a:c4=0x0a1f3d:c5=0x02060f:type=linear:x0=0:y0=0:\
         x1=1280:y1=720",
        &video,
        &["--ovc=mpeg4", "--ovcopts=qscale=2", "--of=matroska"],
    );
    for (lang, line) in [
        ("en", "Watch it while it downloads."),
        ("de", "Schau es an, während es lädt."),
        ("fr", "Regardez-le pendant le téléchargement."),
        ("es", "Míralo mientras se descarga."),
        ("sw", "Itazame wakati inapakuliwa."),
    ] {
        let srt = format!("1\n00:00:00,500 --> 00:01:00,000\n{line}\n");
        std::fs::write(dir.path().join(format!("Northern Lights.{lang}.srt")), srt).unwrap();
    }
    let (mut p, task) = playing(&player, dir.path(), 9430, std::slice::from_ref(&video)).await;
    p.until(
        "a few seconds in",
        "time-pos",
        Duration::from_secs(20),
        at_least(4.0),
    )
    .await;
    let rest = p.rest().await;
    let all = p.shown(rest).await;
    let at = |id: &str| all.iter().find(|(i, _)| i == id).map(|(_, s)| *s);
    // The pointer rests on the bar's empty part, before the speed button: the bar stays shown
    // while the video plays, nothing under the pointer lit.
    let (play, speed) = (at("play").unwrap(), at("speed").unwrap());
    p.point((speed.x1 - 60.0, play.centre().1)).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    shot(&mut p, "readme-player").await;
    close(p, task).await;
}
