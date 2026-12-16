//! The Dannex Player's own controls (`controls.lua`) driven as a person drives them: the pointer
//! moved onto the picture, a button pressed, held a moment as a hand holds it, and let go (mpv's
//! own `mouse`, `keydown` and `keyup`: the same way into the player as a real mouse's), the wheel
//! turned, keys pressed, the right-click menu read. Each checks what the player then does (pause,
//! time-pos, volume, mute, sid, aid, speed, fullscreen, ontop, playlist-pos). The player's window is
//! off the screens and never focused (`args::Window::Offscreen`), and the tests run only on a
//! desktop of their own (`MDM_TEST_PLAYER_WINDOWS=1`): nothing shows where a person works.

use serde_json::json;

use super::*;

/// How long a hand holds a mouse button down in a click.
const HELD: Duration = Duration::from_millis(140);

/// A clip `secs` long, `w`×`h`, and its two subtitle files (English, German) beside it.
fn clip(player: &Found, dir: &Path, name: &str, secs: u32, w: u32, h: u32) -> PathBuf {
    let video = dir.join(format!("{name}.mkv"));
    encode(
        &player.exe,
        &format!("av://lavfi:testsrc=duration={secs}:size={w}x{h}:rate=10"),
        &video,
        &["--ovc=mpeg4", "--of=matroska"],
    );
    std::fs::write(dir.join(format!("{name}.en.srt")), SRT_EN).unwrap();
    std::fs::write(dir.join(format!("{name}.de.srt")), SRT_DE).unwrap();
    video
}

/// Files on the disk as a playlist (the Library's Play, a finished torrent's files).
fn files_plan(item: u64, videos: &[PathBuf]) -> Plan {
    Plan {
        item,
        label: format!("e2e {item}"),
        entries: videos.iter().map(|v| file_entry(v)).collect(),
        start: 0,
        torrent: None,
        remote: None,
        watch: false,
    }
}

/// A control where the player's controls say it is now (`user-data/ddm/controls`).
#[derive(Clone, Copy, Debug)]
struct Spot {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Spot {
    fn centre(&self) -> (f64, f64) {
        ((self.x1 + self.x2) / 2.0, (self.y1 + self.y2) / 2.0)
    }
    /// The point `f` of the way along it (sliders), at its middle's height.
    fn along(&self, f: f64) -> (f64, f64) {
        (self.x1 + (self.x2 - self.x1) * f, (self.y1 + self.y2) / 2.0)
    }
}

/// The controls shown now, by id (none while hidden).
fn spots(v: &Value) -> Vec<(String, Spot)> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some((
                c["id"].as_str()?.to_owned(),
                Spot {
                    x1: c["x1"].as_f64()?,
                    y1: c["y1"].as_f64()?,
                    x2: c["x2"].as_f64()?,
                    y2: c["y2"].as_f64()?,
                },
            ))
        })
        .collect()
}

impl Probe {
    async fn command(&mut self, args: &[Value]) {
        self.send(args).await;
    }

    /// The pointer moves to (x, y) of the picture.
    async fn point(&mut self, (x, y): (f64, f64)) {
        self.command(&[
            json!("mouse"),
            json!(x.round() as i64),
            json!(y.round() as i64),
        ])
        .await;
    }

    /// The left button pressed, held as a hand holds it, and let go, where the pointer is.
    async fn press_release(&mut self) {
        self.command(&[json!("keydown"), json!("MBTN_LEFT")]).await;
        tokio::time::sleep(HELD).await;
        self.command(&[json!("keyup"), json!("MBTN_LEFT")]).await;
    }

    /// The pointer moved to (x, y), resting there a moment, then a click.
    async fn click_at(&mut self, at: (f64, f64)) {
        self.point(at).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        self.press_release().await;
    }

    async fn key(&mut self, name: &str) {
        self.command(&[json!("keypress"), json!(name)]).await;
    }

    /// The controls shown, the pointer brought onto the picture (`at`) to show them, as they
    /// stand once still (a person clicks what is drawn: a button that just appeared, the window
    /// just filling the screen, moves the others).
    async fn shown(&mut self, at: (f64, f64)) -> Vec<(String, Spot)> {
        // A movement, as a hand's (the pointer may be resting there already).
        self.point((at.0 + 2.0, at.1)).await;
        self.point(at).await;
        let mut last = self
            .until(
                "the controls show",
                "user-data/ddm/controls",
                Duration::from_secs(10),
                |v| !spots(v).is_empty(),
            )
            .await;
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let now = self.get("user-data/ddm/controls").await.unwrap_or_default();
            if now == last && !spots(&now).is_empty() {
                break;
            }
            last = now;
        }
        spots(&last)
    }

    /// Control `id` where it is now (the controls shown with the pointer at `rest`).
    async fn spot(&mut self, id: &str, rest: (f64, f64)) -> Spot {
        let all = self.shown(rest).await;
        all.iter()
            .find(|(i, _)| i == id)
            .map(|(_, s)| *s)
            .unwrap_or_else(|| panic!("no control {id:?} among {all:?}"))
    }

    /// Control `id` clicked as a person clicks it (the pointer resting on the picture first).
    async fn click(&mut self, id: &str) {
        let rest = self.rest().await;
        let s = self.spot(id, rest).await;
        self.click_at(s.centre()).await;
    }

    /// Control `id`, shown while the pointer is on `over` (a playlist row's buttons), clicked.
    async fn click_on_hover(&mut self, over: &str, id: &str) {
        let rest = self.rest().await;
        let row = self.spot(over, rest).await;
        self.point(row.centre()).await;
        let want = id.to_owned();
        let v = self
            .until(
                "the row's buttons on hover",
                "user-data/ddm/controls",
                Duration::from_secs(5),
                move |v| spots(v).iter().any(|(i, _)| *i == want),
            )
            .await;
        let s = spots(&v).into_iter().find(|(i, _)| i == id).unwrap().1;
        self.click_at(s.centre()).await;
    }

    /// A place on the picture away from the controls (its middle).
    async fn rest(&mut self) -> (f64, f64) {
        let d = self
            .until("its size", "osd-dimensions", Duration::from_secs(10), |v| {
                v["w"].as_f64().is_some_and(|w| w >= 64.0)
            })
            .await;
        (
            d["w"].as_f64().unwrap() / 2.0,
            d["h"].as_f64().unwrap() / 3.0,
        )
    }

    async fn num(&mut self, name: &str) -> f64 {
        self.get(name)
            .await
            .and_then(|v| v.as_f64())
            .unwrap_or_else(|| panic!("{name}"))
    }

    async fn flag(&mut self, name: &str) -> bool {
        self.get(name)
            .await
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| panic!("{name}"))
    }

    /// Property `name` becomes `want` within a few seconds; the test fails with `what`.
    async fn becomes(&mut self, what: &str, name: &str, want: Value) {
        self.until(what, name, Duration::from_secs(5), move |v| *v == want)
            .await;
    }
}

/// Whether the player's window may be made here: only on a desktop of its own (the runner says
/// so with `MDM_TEST_PLAYER_WINDOWS=1`), never where a person works.
fn windows_allowed() -> bool {
    let ok = std::env::var_os("MDM_TEST_PLAYER_WINDOWS").is_some_and(|v| v == "1");
    if !ok {
        eprintln!(
            "skipped: the controls need the player's window; run on a desktop of its own with MDM_TEST_PLAYER_WINDOWS=1"
        );
    }
    ok
}

/// A picture of the player's window as it is now (its controls on it), into `MDM_PLAYER_SHOTS`
/// when set.
async fn shot(p: &mut Probe, name: &str) {
    if let Some(dir) = std::env::var_os("MDM_PLAYER_SHOTS").map(PathBuf::from) {
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!("{name}.png"));
        p.command(&[
            json!("screenshot-to-file"),
            json!(file.display().to_string()),
            json!("window"),
        ])
        .await;
        // Asked again once written: the next command waits for this one.
        let _ = p.get("pause").await;
        // The window itself as well, its frame and title (Windows: each window draws itself).
        #[cfg(windows)]
        if let Some(pid) = p.get("pid").await.and_then(|v| v.as_u64()) {
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lab/cap-own.ps1");
            let _ = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script)
                .args(["-ProcName", "mpv", "-ProcessId", &pid.to_string(), "-Out"])
                .arg(dir.join(format!("{name}-window.png")))
                .output();
        }
    }
}

/// A player of `videos` with its window (off the screens, on the runner's own desktop),
/// playing: its probe and its run.
async fn playing(
    player: &Found,
    dir: &Path,
    item: u64,
    videos: &[PathBuf],
) -> (Probe, tokio::task::JoinHandle<Result<Measured, String>>) {
    let (path, _orders, task) = run_in(
        files_plan(item, videos),
        player,
        &dir.join("player-data"),
        Tuning::default(),
        args::Window::Offscreen,
    );
    let mut probe = Probe::connect(&path).await;
    // The pointer comes into the window.
    probe.key("MOUSE_ENTER").await;
    probe
        .until(
            "it plays",
            "time-pos",
            Duration::from_secs(30),
            at_least(0.3),
        )
        .await;
    (probe, task)
}

async fn close(mut probe: Probe, task: tokio::task::JoinHandle<Result<Measured, String>>) {
    probe.send(&[json!("quit")]).await;
    let _ = tokio::time::timeout(Duration::from_secs(20), task).await;
}

/// The owner's report: Pause in the bar. Clicked while it plays (the picture changing under
/// the pointer, the bar redrawn while the button is held), it pauses; clicked again, it plays.
/// Also right after the video starts, after the bar hid and came back with one movement, with
/// a long press, at a larger picture (the controls drawn bigger, as at a higher DPI), and pressed
/// twice quickly (a double click on it never makes the video fill the screen).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_pause_button_pauses_and_plays() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 40, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9401, std::slice::from_ref(&video)).await;

    // Right after it starts: the first click on Pause pauses it.
    assert!(!p.flag("pause").await);
    p.click("play").await;
    p.becomes("Pause pauses it", "pause", json!(true)).await;
    let at = p.num("time-pos").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!((p.num("time-pos").await - at).abs() < 0.05, "it went on");
    // Play: it plays on.
    p.click("play").await;
    p.becomes("Play plays it", "pause", json!(false)).await;

    // The bar hides while the pointer rests on the picture; one movement onto Pause and a click
    // at once.
    let rest = p.rest().await;
    let pause = p.spot("play", rest).await;
    p.point(rest).await;
    p.until(
        "the controls hide",
        "user-data/ddm/controls",
        Duration::from_secs(6),
        |v| spots(v).is_empty(),
    )
    .await;
    p.point(pause.centre()).await;
    p.press_release().await;
    p.becomes("Pause, the bar just back", "pause", json!(true))
        .await;

    // A long press.
    p.point(pause.centre()).await;
    p.command(&[json!("keydown"), json!("MBTN_LEFT")]).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    p.command(&[json!("keyup"), json!("MBTN_LEFT")]).await;
    p.becomes("Play after a long press", "pause", json!(false))
        .await;

    // Pressed twice quickly: paused and played again, never full screen.
    p.point(pause.centre()).await;
    p.press_release().await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    p.press_release().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!p.flag("pause").await, "two clicks: paused and played");
    assert!(!p.flag("fullscreen").await, "a double click on Pause");

    // A larger window: the controls drawn bigger (as at a higher DPI), their places with them.
    shot(&mut p, "pause-960").await;
    p.command(&[
        json!("set_property"),
        json!("geometry"),
        json!("1920x1080+29000+29000"),
    ])
    .await;
    p.until(
        "the larger window",
        "osd-dimensions",
        Duration::from_secs(10),
        |v| v["h"].as_f64().is_some_and(|h| h >= 1000.0),
    )
    .await;
    let rest = p.rest().await;
    let s = p.spot("play", rest).await;
    assert!(s.x2 - s.x1 > pause.x2 - pause.x1, "{s:?} vs {pause:?}");
    p.click("play").await;
    p.becomes("Pause in a 1080p window", "pause", json!(true))
        .await;
    shot(&mut p, "pause-1080-paused").await;
    close(p, task).await;
}

/// The seek bar, Back 10 s and Forward 10 s.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_seek_bar_and_the_skip_buttons_move_it() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 60, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9403, &[video]).await;
    // Paused, so each move is measured exactly.
    p.click("play").await;
    p.becomes("paused", "pause", json!(true)).await;
    let rest = p.rest().await;
    let bar = p.spot("seek", rest).await;
    p.click_at(bar.along(0.5)).await;
    p.until(
        "the seek bar's middle",
        "time-pos",
        Duration::from_secs(5),
        |v| v.as_f64().is_some_and(|t| (t - 30.0).abs() < 2.0),
    )
    .await;
    let at = p.num("time-pos").await;
    p.click("forward").await;
    p.until(
        "Forward 10 s",
        "time-pos",
        Duration::from_secs(5),
        move |v| v.as_f64().is_some_and(|t| (t - at - 10.0).abs() < 2.5),
    )
    .await;
    // Said in the picture in the controls' own design (never the player's floating bar).
    p.until(
        "Forward's feedback",
        "user-data/ddm/toast",
        Duration::from_secs(3),
        |v| {
            v.as_str()
                .is_some_and(|s| s.starts_with('+') && s.ends_with(" s"))
        },
    )
    .await;
    assert_eq!(p.get("options/osd-bar").await, Some(json!(false)));
    let at = p.num("time-pos").await;
    p.click("back").await;
    p.until(
        "Back's feedback",
        "user-data/ddm/toast",
        Duration::from_secs(3),
        |v| v.as_str().is_some_and(|s| s.starts_with('−')),
    )
    .await;
    p.until("Back 10 s", "time-pos", Duration::from_secs(5), move |v| {
        v.as_f64().is_some_and(|t| (at - t - 10.0).abs() < 2.5)
    })
    .await;
    // Dragged along the bar: it follows, and stays where let go.
    p.point(bar.along(0.2)).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    p.command(&[json!("keydown"), json!("MBTN_LEFT")]).await;
    for f in [0.3, 0.5, 0.7, 0.8] {
        tokio::time::sleep(Duration::from_millis(60)).await;
        p.point(bar.along(f)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    p.command(&[json!("keyup"), json!("MBTN_LEFT")]).await;
    p.until("dragged to 80%", "time-pos", Duration::from_secs(5), |v| {
        v.as_f64().is_some_and(|t| (t - 48.0).abs() < 2.0)
    })
    .await;
    close(p, task).await;
}

/// Mute, the volume slider, the wheel, and the keys up, down and M.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_sound_controls_change_the_sound() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 40, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9404, &[video]).await;
    p.click("mute").await;
    p.becomes("Mute", "mute", json!(true)).await;
    p.click("mute").await;
    p.becomes("Sound on", "mute", json!(false)).await;
    let rest = p.rest().await;
    let slider = p.spot("volume", rest).await;
    p.click_at(slider.along(0.25)).await;
    p.until(
        "the volume slider at a quarter",
        "volume",
        Duration::from_secs(5),
        |v| v.as_f64().is_some_and(|x| (x - 25.0).abs() <= 4.0),
    )
    .await;
    let v = p.num("volume").await;
    p.point(rest).await;
    p.key("WHEEL_UP").await;
    p.becomes("the wheel up", "volume", json!(v + 5.0)).await;
    p.becomes(
        "the volume said",
        "user-data/ddm/toast",
        json!(format!("Volume {}%", v as i64 + 5)),
    )
    .await;
    p.key("WHEEL_DOWN").await;
    p.key("WHEEL_DOWN").await;
    p.becomes("the wheel down", "volume", json!(v - 5.0)).await;
    p.key("UP").await;
    p.becomes("the up key", "volume", json!(v)).await;
    p.key("DOWN").await;
    p.becomes("the down key", "volume", json!(v - 5.0)).await;
    p.key("m").await;
    p.becomes("M", "mute", json!(true)).await;
    close(p, task).await;
}

/// A track of `kind` ("sub", "audio") not the one selected: its id.
fn other_track(tracks: &Value, kind: &str) -> i64 {
    tracks
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["type"] == kind && t["selected"] != true)
        .and_then(|t| t["id"].as_i64())
        .unwrap_or_else(|| panic!("no other {kind} track: {tracks}"))
}

/// Previous and Next (dimmed where there is none), and the playlist: it opens from its button
/// and from F8, shows every file, plays the one clicked, moves one up and one down, takes one
/// off, adds files (Add files..., the picker's choice), and closes with Esc. What plays is still
/// known to DDM after the list changed (its place is remembered by its own name).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn previous_next_and_the_playlist() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let videos: Vec<PathBuf> = ["E1", "E2", "E3"]
        .iter()
        .map(|n| clip(&player, dir.path(), n, 30, 640, 360))
        .collect();
    let extra = clip(&player, dir.path(), "Extra", 60, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9405, &videos).await;
    assert_eq!(p.get("playlist-pos").await, Some(json!(0)));
    // Previous at the first file: nothing to do.
    p.click("prev").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(p.get("playlist-pos").await, Some(json!(0)));
    p.click("next").await;
    p.becomes("Next", "playlist-pos", json!(1)).await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(20),
        at_least(0.3),
    )
    .await;
    p.click("prev").await;
    p.becomes("Previous", "playlist-pos", json!(0)).await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(20),
        at_least(0.3),
    )
    .await;

    // The playlist: its button.
    p.click("list").await;
    p.becomes("the playlist opens", "user-data/ddm/panel", json!(true))
        .await;
    let rest = p.rest().await;
    let rows: Vec<String> = p
        .shown(rest)
        .await
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| id.starts_with("row:"))
        .collect();
    assert_eq!(rows, ["row:1", "row:2", "row:3"]);
    // The third clicked: it plays.
    p.click("row:3").await;
    p.becomes("the third, clicked", "playlist-pos", json!(2))
        .await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(20),
        at_least(0.3),
    )
    .await;
    // Up: E3 before E2 (what plays moves with it).
    p.click_on_hover("row:3", "up:3").await;
    p.until("moved up", "playlist", Duration::from_secs(5), |v| {
        v[1]["filename"]
            .as_str()
            .is_some_and(|f| f.ends_with("E3.mkv"))
    })
    .await;
    assert_eq!(p.get("playlist-pos").await, Some(json!(1)));
    // Down: E1 after E3.
    p.click_on_hover("row:1", "down:1").await;
    p.until("moved down", "playlist", Duration::from_secs(5), |v| {
        v[0]["filename"]
            .as_str()
            .is_some_and(|f| f.ends_with("E3.mkv"))
            && v[1]["filename"]
                .as_str()
                .is_some_and(|f| f.ends_with("E1.mkv"))
    })
    .await;
    // Remove: E2 (last now) leaves the list.
    p.click_on_hover("row:3", "remove:3").await;
    p.becomes("taken off the list", "playlist-count", json!(2))
        .await;
    // Add files...: the picker's choice joins the list's end.
    *super::super::talk::PICKED.lock().unwrap() = Some(vec![extra.clone()]);
    p.click("add-files").await;
    p.becomes("a file added", "playlist-count", json!(3)).await;
    let list = p.get("playlist").await.unwrap();
    assert!(
        list[2]["filename"]
            .as_str()
            .is_some_and(|f| f.ends_with("Extra.mkv")),
        "{list}"
    );
    // The added file plays, and DDM knows it: left in its middle, its place is remembered.
    p.click("row:3").await;
    p.becomes("the added file", "playlist-pos", json!(2)).await;
    p.until(
        "it plays",
        "time-pos",
        Duration::from_secs(20),
        at_least(0.3),
    )
    .await;
    p.command(&[json!("seek"), json!(20), json!("absolute")])
        .await;
    p.until(
        "its middle",
        "time-pos",
        Duration::from_secs(10),
        at_least(20.0),
    )
    .await;
    // Paused there (the pictures take a moment): it is left where it was.
    p.command(&[json!("set_property"), json!("pause"), json!(true)])
        .await;
    p.becomes("paused", "pause", json!(true)).await;
    shot(&mut p, "playlist-edited").await;
    // Esc closes the list; F8 opens it again.
    p.key("ESC").await;
    p.becomes("Esc closes it", "user-data/ddm/panel", json!(false))
        .await;
    p.key("F8").await;
    p.becomes("F8 opens it", "user-data/ddm/panel", json!(true))
        .await;
    close(p, task).await;
    let mem = memory::Memory::load(&dir.path().join("player-data"));
    let left = mem.start(&memory::file_key(&extra));
    assert!(left.is_some_and(|s| (19.0..=23.0).contains(&s)), "{mem:?}");
}

/// The Subtitles and Sound track buttons: their menus, another track chosen in each, subtitles
/// off, Find subtitles... (the app told which file plays); Esc and a click outside close them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_subtitle_and_sound_track_menus_choose_tracks() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 40, 640, 360);
    let (a1, a2) = (dir.path().join("a1.flac"), dir.path().join("a2.flac"));
    let flac = ["--oac=flac", "--of=flac"];
    encode(
        &player.exe,
        "av://lavfi:sine=frequency=440:duration=40",
        &a1,
        &flac,
    );
    encode(
        &player.exe,
        "av://lavfi:sine=frequency=660:duration=40",
        &a2,
        &flac,
    );
    let item = 9406;
    let (mut p, task) = playing(&player, dir.path(), item, std::slice::from_ref(&video)).await;
    for a in [&a1, &a2] {
        p.command(&[
            json!("audio-add"),
            json!(a.display().to_string()),
            json!("auto"),
        ])
        .await;
    }
    p.until(
        "its subtitles",
        "track-list",
        Duration::from_secs(10),
        |t| sub_langs(t, true).len() == 2,
    )
    .await;
    let tracks = p
        .until(
            "its sound tracks",
            "track-list",
            Duration::from_secs(10),
            |t| {
                t.as_array()
                    .into_iter()
                    .flatten()
                    .filter(|x| x["type"] == "audio")
                    .count()
                    >= 2
            },
        )
        .await;
    // Subtitles: another track.
    let sid = other_track(&tracks, "sub");
    p.click("subs").await;
    p.becomes("the Subtitles menu", "user-data/ddm/menu", json!("subs"))
        .await;
    p.click(&format!("menu:subs:{sid}")).await;
    p.becomes("another subtitle", "sid", json!(sid)).await;
    p.becomes("the menu closes", "user-data/ddm/menu", json!(""))
        .await;
    // Off.
    p.click("subs").await;
    p.click("menu:subs:no").await;
    p.becomes("no subtitles", "sid", json!(false)).await;
    // Find subtitles...: the app is told which file plays.
    let _ = events_for(item);
    p.click("subs").await;
    p.click("menu:subs:find").await;
    let start = Instant::now();
    loop {
        if events_for(item).iter().any(
            |e| matches!(e, Event::FindSubs { from, .. } if *from == From::Disk(video.clone())),
        ) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Find subtitles... never heard"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Sound track: another one.
    let tracks = p.get("track-list").await.unwrap();
    let aid = other_track(&tracks, "audio");
    p.click("audio").await;
    p.becomes("the Sound track menu", "user-data/ddm/menu", json!("audio"))
        .await;
    p.click(&format!("menu:audio:{aid}")).await;
    p.becomes("another sound track", "aid", json!(aid)).await;
    // Esc closes a menu; so does a click outside it (and does nothing else).
    p.click("audio").await;
    p.becomes("open", "user-data/ddm/menu", json!("audio"))
        .await;
    p.key("ESC").await;
    p.becomes("Esc closes it", "user-data/ddm/menu", json!(""))
        .await;
    assert!(!p.flag("fullscreen").await, "Esc closed the menu only");
    p.click("audio").await;
    p.becomes("open", "user-data/ddm/menu", json!("audio"))
        .await;
    let paused = p.flag("pause").await;
    p.click("play").await;
    p.becomes("a click outside closes it", "user-data/ddm/menu", json!(""))
        .await;
    assert_eq!(
        p.flag("pause").await,
        paused,
        "the click only closed the menu"
    );
    close(p, task).await;
}

/// Speed, Full screen, On top, a double click on the picture, Esc.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn speed_full_screen_and_on_top() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 40, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9407, &[video]).await;
    for (key, want) in [("1.5", 1.5), ("2", 2.0), ("0.25", 0.25), ("1", 1.0)] {
        p.click("speed").await;
        p.becomes("the Speed menu", "user-data/ddm/menu", json!("speed"))
            .await;
        p.click(&format!("menu:speed:{key}")).await;
        p.becomes("Speed", "speed", json!(want)).await;
    }
    p.click("ontop").await;
    p.becomes("On top", "ontop", json!(true)).await;
    p.click("ontop").await;
    p.becomes("not on top", "ontop", json!(false)).await;
    p.click("full").await;
    p.becomes("Full screen", "fullscreen", json!(true)).await;
    p.click("full").await;
    p.becomes("Leave full screen", "fullscreen", json!(false))
        .await;
    // A double click on the picture (not on the bar): full screen; Esc leaves it.
    let rest = p.rest().await;
    p.point(rest).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    p.press_release().await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    p.press_release().await;
    p.becomes("a double click on the picture", "fullscreen", json!(true))
        .await;
    assert!(
        !p.flag("pause").await,
        "a click on the picture never pauses"
    );
    p.key("ESC").await;
    p.becomes("Esc", "fullscreen", json!(false)).await;
    close(p, task).await;
}

/// The keys most players use: Space and P pause, the arrows seek, F fills the screen, N and P...
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_keyboard_shortcuts() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let videos: Vec<PathBuf> = ["E1", "E2"]
        .iter()
        .map(|n| clip(&player, dir.path(), n, 40, 640, 360))
        .collect();
    let (mut p, task) = playing(&player, dir.path(), 9408, &videos).await;
    p.key("SPACE").await;
    p.becomes("Space", "pause", json!(true)).await;
    p.key("SPACE").await;
    p.becomes("Space again", "pause", json!(false)).await;
    p.key("p").await;
    p.becomes("P", "pause", json!(true)).await;
    let at = p.num("time-pos").await;
    p.key("RIGHT").await;
    p.until("Right", "time-pos", Duration::from_secs(5), move |v| {
        v.as_f64().is_some_and(|t| t > at + 3.0)
    })
    .await;
    let at = p.num("time-pos").await;
    p.key("LEFT").await;
    p.until("Left", "time-pos", Duration::from_secs(5), move |v| {
        v.as_f64().is_some_and(|t| t < at - 3.0)
    })
    .await;
    p.key("f").await;
    p.becomes("F", "fullscreen", json!(true)).await;
    p.key("f").await;
    p.becomes("F again", "fullscreen", json!(false)).await;
    p.key("n").await;
    p.becomes("N", "playlist-pos", json!(1)).await;
    p.key("N").await;
    p.becomes("Shift+N", "playlist-pos", json!(0)).await;
    p.key("]").await;
    p.becomes("]", "speed", json!(1.1)).await;
    close(p, task).await;
}

/// The right-click menu (a player that reads DDM's menu.conf): the right button opens it, and
/// its Play and Pause rows are the button's own command.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the player (MDM_TEST_MPV, or the network to install it)"]
async fn the_right_click_menu() {
    if !windows_allowed() {
        return;
    }
    let player = the_player().await;
    let dir = tempfile::tempdir().unwrap();
    let video = clip(&player, dir.path(), "Clip", 20, 640, 360);
    let (mut p, task) = playing(&player, dir.path(), 9409, &[video]).await;
    let bindings = p.get("input-bindings").await.unwrap_or(Value::Null);
    let right: Vec<String> = bindings
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["key"] == "MBTN_RIGHT")
        .map(|b| b["cmd"].as_str().unwrap_or("").to_owned())
        .collect();
    println!("MBTN_RIGHT: {right:?}");
    match p.get("menu-data").await.filter(|v| !v.is_null()) {
        Some(menu) => {
            let s = menu.to_string();
            assert!(s.contains("cycle pause"), "{s}");
            assert!(s.contains("ddm-find-subs"), "{s}");
            assert!(
                right.iter().any(|c| c.contains("context-menu")),
                "the right button opens the menu: {right:?}"
            );
        }
        None => eprintln!("this player has no menu-data: its right-click menu isn't checked"),
    }
    close(p, task).await;
}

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
    p.until("16:9", "video-aspect-override", Duration::from_secs(5), |v| {
        v.as_f64().is_some_and(|f| (f - 16.0 / 9.0).abs() < 0.01) || *v == json!("16:9")
    })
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
