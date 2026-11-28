//! `/exit`, as the Windows setup runs it before it replaces or removes the program: the running
//! copy saves its list and quits, and `/exit` returns once it has, crash monitor and all. It is
//! told by its exit event (win32.rs `listen_for_exit`), so it is reached when the ipc.json the
//! asking process reads isn't the one the copy wrote: Windows keeps a packaged (MSIX) app's
//! AppData apart, and a setup started from one (an AI app's terminal on the owner's PC) read a
//! days-old ipc.json, reached nothing, and the setup gave up on a DDM still running. One copy's
//! `/exit` never closes another (each data folder its own event), and with nothing running it
//! starts nothing. The real app, off the screens (MDM_OFFSCREEN), with data folders of its own.
//! Windows only, and it opens windows (OpenGL or Direct3D), so it runs on request:
//! `cargo test -p mdm-app --test exit_signal -- --ignored`.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

/// The app, ended and reaped however the test leaves it (a failed assert too).
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The app's log so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

/// The app's environment: off the screens, its own data folder.
fn env<'a>(cmd: &'a mut Command, data: &Path) -> &'a mut Command {
    cmd.env("MDM_DATA_DIR", data)
        .env_remove("DDM_DATA_DIR")
        .env("MDM_OFFSCREEN", "1")
}

/// A data folder whose first start asks nothing and checks nothing; its proxy answers nothing,
/// so the video helpers DDM would get by itself aren't downloaded by a test.
fn data(dir: &Path, name: &str) -> PathBuf {
    let data = dir.join(name);
    std::fs::create_dir_all(&data).unwrap();
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "language": "en", "clipboard_autostart": false,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
        "proxy_mode": 3, "proxy_host": "127.0.0.1", "proxy_port": "9",
        "proxy_http": true, "proxy_https": true,
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    data
}

/// Start the app on `data` and wait until its command channel listens (its ipc.json names it).
fn start(data: &Path) -> Process {
    let mut app = Process(env(&mut Command::new(APP), data).spawn().unwrap());
    let pid = app.0.id();
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let ipc: Option<serde_json::Value> = std::fs::read(data.join("ipc.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if ipc.is_some_and(|v| v["pid"] == pid) && log(data).contains("starting") {
            break;
        }
        if let Some(status) = app.0.try_wait().unwrap() {
            panic!("the app closed ({status}):\n{}", log(data));
        }
        assert!(Instant::now() < until, "not listening:\n{}", log(data));
        std::thread::sleep(Duration::from_millis(200));
    }
    // Its window's first pass (the list is the window's; a command waits for it).
    std::thread::sleep(Duration::from_secs(2));
    app
}

/// Run the program on `data` with `args` and wait for it; how long it took.
fn run(data: &Path, args: &[&str]) -> Duration {
    let started = Instant::now();
    let status = env(&mut Command::new(APP), data)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "{args:?}: {status}");
    started.elapsed()
}

/// DDM's processes whose command line names `data` (the crash monitor's `--data`).
fn monitors_of(data: &Path) -> usize {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='dannexdownloadmanager.exe'\" | ForEach-Object CommandLine",
        ])
        .output()
        .unwrap();
    let name = data.display().to_string();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("--crash-monitor") && l.contains(&name))
        .count()
}

fn list(data: &Path) -> String {
    std::fs::read_to_string(data.join("downloads.json")).unwrap_or_default()
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn exit_reaches_the_copy_when_its_channel_file_is_not_the_one_it_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let data = data(dir.path(), "copy");
    let mut app = start(&data);
    let pid = app.0.id();
    assert_eq!(monitors_of(&data), 1, "its crash monitor runs beside it");
    // A download added to the running copy (the main queue, not started): in its memory only.
    let url = "http://127.0.0.1:9/added-while-running.zip";
    run(&data, &["/d", url, "/a", "/n"]);
    let until = Instant::now() + Duration::from_secs(10);
    while !log(&data).contains("command") && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(1));
    // What a packaged app's terminal reads: the ipc.json of a copy long gone.
    std::fs::write(
        data.join("ipc.json"),
        r#"{"port":9,"token":"0000000000000000000000000000000000000000000000000000000000000000","pid":4}"#,
    )
    .unwrap();
    let took = run(&data, &["/exit"]);
    // `/exit` came back once the copy had quit: it is gone by now, its monitor too.
    let status = app.0.try_wait().unwrap();
    assert!(
        status.is_some(),
        "/exit returned after {took:?} with the app (process {pid}) still running:\n{}",
        log(&data)
    );
    assert!(status.unwrap().success());
    assert_eq!(monitors_of(&data), 0, "its crash monitor quit too");
    let text = log(&data);
    assert!(
        text.contains("exit asked by its signal"),
        "told by its event:\n{text}"
    );
    assert!(
        list(&data).contains(url),
        "it saved its list first:\n{}",
        list(&data)
    );
    assert!(took < Duration::from_secs(40), "{took:?}");
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn one_copys_exit_never_closes_another() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (data(dir.path(), "a"), data(dir.path(), "b"));
    let mut first = start(&a);
    let mut second = start(&b);
    run(&a, &["/exit"]);
    assert!(first.0.try_wait().unwrap().is_some(), "a quit");
    std::thread::sleep(Duration::from_secs(2));
    assert!(
        second.0.try_wait().unwrap().is_none(),
        "b runs on:\n{}",
        log(&b)
    );
    assert!(!log(&b).contains("exit asked"), "{}", log(&b));
    run(&b, &["/exit"]);
    assert!(second.0.try_wait().unwrap().is_some(), "b quit");
}

/// With nothing running, `/exit` starts nothing: no window, no channel, at once.
#[test]
fn exit_with_nothing_running_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let data = data(dir.path(), "none");
    let took = run(&data, &["/exit"]);
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(!data.join("ipc.json").exists(), "no channel opened");
    assert!(!log(&data).contains("starting"), "{}", log(&data));
}
