//! #202: a freeze while DDM handles a command must still be reported. Since #176 the incoming
//! commands and the clock run in the app's `logic`, which egui calls every frame (and alone while
//! the main window is minimized); the freeze watchdog timed only `ui`, so a command that hung
//! never opened the crash report window nor wrote a freeze report. The real app, off the screens
//! (MDM_OFFSCREEN), with a data folder of its own: MDM_CRASH_TEST=1, then `/show crash-test:…`
//! (a deadlock, or 12 s of a busy window thread) with the main window visible or minimized. The
//! crash monitor must open its window and write the freeze report, which names the kind of freeze.
//!
//! An abort (`crash-test:abort`, as a request for memory that fails ends a program) is no crash a
//! handler sees: the monitor must open its window for it too, with the exit code and the system's
//! memory in its report.
//!
//! It opens windows, which needs OpenGL or Direct3D, so it runs on request:
//! `cargo test -p mdm-app --test freeze_report -- --ignored`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

/// The app's and its monitor's logs so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

/// The freeze report's text (`crashes/<when>-freeze.txt`), once written.
fn freeze_report(data: &Path) -> Option<String> {
    report(data, "freeze")
}

/// A report's text (`crashes/<when>-<kind>.txt`), once written.
fn report(data: &Path, kind: &str) -> Option<String> {
    let dir = std::fs::read_dir(data.join("crashes")).ok()?;
    let path: PathBuf = dir
        .flatten()
        .map(|f| f.path())
        .find(|p| p.to_string_lossy().ends_with(&format!("-{kind}.txt")))?;
    std::fs::read_to_string(path).ok()
}

/// Wait until `done` holds, failing if `wait` passes. The app may be frozen meanwhile: only a
/// panic or its end before `done` fails sooner.
fn wait_until(app: &mut Child, data: &Path, what: &str, wait: Duration, done: impl Fn() -> bool) {
    let until = Instant::now() + wait;
    loop {
        let text = log(data);
        assert!(!text.contains("panic"), "the app panicked:\n{text}");
        if done() {
            return;
        }
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{text}");
        }
        assert!(Instant::now() < until, "no {what} after {wait:?}:\n{text}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// A second launch with `args`: it hands them to the running app and quits.
fn second_launch(data: &Path, args: &[&str]) {
    let status = Command::new(APP)
        .args(args)
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_CRASH_TEST", "1")
        .status()
        .unwrap();
    assert!(status.success(), "second launch {args:?}: {status}");
}

/// The crash monitor's process id, from its log ("crash monitor (process N) for …").
fn monitor_pid(data: &Path) -> Option<u32> {
    let text = log(data);
    let at = text.find("crash monitor (process ")? + "crash monitor (process ".len();
    text[at..].split(')').next()?.parse().ok()
}

/// End a process this test started indirectly (the monitor, the app's child).
fn end(pid: u32) {
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output();
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
}

/// The app, off the screens, with a data folder of its own (`data`) and the crash tests on, its
/// main window open and its crash reports on.
fn start(data: &Path) -> Child {
    start_with(data, &[])
}

/// [`start`] with variables of its own (its crash monitor gets them too).
fn start_with(data: &Path, vars: &[(&str, &str)]) -> Child {
    // No update check, no first-start questions; the torrent engine stays on this computer.
    // Minimize stays a minimize (not the notification area), for `/show minimized`.
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "minimize_to_tray": false, "clipboard_autostart": false,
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
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_CRASH_TEST", "1")
        .envs(vars.iter().copied())
        .spawn()
        .unwrap();
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_until(
            &mut app,
            data,
            "main window",
            Duration::from_secs(60),
            || {
                let l = log(data);
                l.contains("window opened: main") && l.contains("crash reports on")
            },
        );
    }));
    if let Err(e) = started {
        if let Some(pid) = monitor_pid(data) {
            end(pid);
        }
        let _ = app.kill();
        let _ = app.wait();
        std::panic::resume_unwind(e);
    }
    app
}

/// The app with the main window `state` ("visible", or "minimized" with `/show minimized`), then
/// `/show crash-test:<what>`: the report window must open and the report name the freeze's kind
/// (`kind`, the report's own words) and the system's memory then. With `recovers`, the window
/// must answer again afterwards.
fn freeze_while(state: &str, what: &str, kind: &str, recovers: bool) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let mut app = start(data);
    let wait = Duration::from_secs(60);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if state == "minimized" {
            second_launch(data, &["/show", "minimized"]);
            // Its frames are logic-only from now on (eframe's update_logic_only).
            std::thread::sleep(Duration::from_secs(2));
        }
        let asked = Instant::now();
        second_launch(data, &["/show", &format!("crash-test:{what}")]);
        // The command reached the app (crash.rs logs the test as it begins).
        wait_until(&mut app, data, "the crash test", wait, || {
            log(data).contains(&format!("crash test: {what}"))
        });
        wait_until(
            &mut app,
            data,
            "freeze report from the watchdog",
            wait,
            || log(data).contains("the window stopped responding"),
        );
        let seen = asked.elapsed();
        // Not before the 8 s a freeze takes (no false alarm), and not much after.
        assert!(
            seen >= Duration::from_secs(7) && seen < Duration::from_secs(20),
            "the freeze was reported {seen:?} after it began"
        );
        wait_until(&mut app, data, "crash report window", wait, || {
            log(data).contains("window opened: crash-report")
        });
        wait_until(&mut app, data, "freeze report", wait, || {
            freeze_report(data).is_some()
        });
        let report = freeze_report(data).unwrap();
        // Shown with --nocapture: the watchdog's line and the report's head.
        for line in log(data)
            .lines()
            .filter(|l| l.contains("stopped responding") || l.contains("memory at the freeze"))
        {
            println!("{line}");
        }
        for line in report.lines().take(12) {
            println!("  | {line}");
        }
        assert!(
            report.contains("The window did not answer for") && report.contains(kind),
            "the freeze report doesn't say \"{kind}\":\n{report}"
        );
        assert!(
            report.contains("\nMemory: ") && report.contains("% in use"),
            "the freeze report has no memory line:\n{report}"
        );
        if recovers {
            wait_until(&mut app, data, "the window answering again", wait, || {
                log(data).contains("the window answers again")
            });
        }
    }));
    // Frozen: it can't be asked to quit. Its monitor goes too (its report window stays open).
    if let Some(pid) = monitor_pid(data) {
        end(pid);
    }
    let _ = app.kill();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// `/show crash-test:abort`: DDM stopped at once, as when a request for memory fails, with no
/// crash a handler sees. On Windows the monitor reads its exit code (0xc0000409), opens its window
/// and writes the report with the code and the system's memory; elsewhere only the report is kept.
#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn an_abort_is_reported_with_its_exit_code_and_the_memory() {
    abort_with(false);
}

/// The same with the system out of memory (MDM_TEST_LOW_MEMORY): the report says so first, and
/// files it under "exit while out of memory".
#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn an_abort_while_out_of_memory_says_so_first() {
    abort_with(true);
}

fn abort_with(low_memory: bool) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let vars: &[(&str, &str)] = if low_memory {
        &[("MDM_TEST_LOW_MEMORY", "1")]
    } else {
        &[]
    };
    let mut app = start_with(data, vars);
    let wait = Duration::from_secs(60);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        second_launch(data, &["/show", "crash-test:abort"]);
        let until = Instant::now() + wait;
        let status = loop {
            if let Some(status) = app.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < until,
                "the app didn't stop:\n{}",
                log(data)
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        println!("the app ended: {status}");
        let until = Instant::now() + wait;
        while report(data, "exit").is_none() {
            assert!(Instant::now() < until, "no exit report:\n{}", log(data));
            std::thread::sleep(Duration::from_millis(250));
        }
        let report = report(data, "exit").unwrap();
        for line in report.lines().take(14) {
            println!("  | {line}");
        }
        assert!(report.contains("\nMemory: "), "no memory line:\n{report}");
        if cfg!(windows) {
            assert!(
                report.contains("Exit code: 0xc0000409"),
                "no exit code:\n{report}"
            );
            assert_eq!(
                report.contains("Windows was out of memory: programs had asked for"),
                low_memory,
                "{report}"
            );
            assert_eq!(
                report.contains("exit while out of memory"),
                low_memory,
                "{report}"
            );
            let until = Instant::now() + wait;
            while !log(data).contains("window opened: crash-report") {
                assert!(Instant::now() < until, "no report window:\n{}", log(data));
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }));
    if let Some(pid) = monitor_pid(data) {
        end(pid);
    }
    let _ = app.kill();
    let _ = app.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// A computer that has just started takes seconds to bring up the crash monitor: DDM's window is
/// there before it. The window waited up to 5 s for it, and then went without reports.
#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn the_window_does_not_wait_for_the_crash_monitor() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let mut app = start_with(data, &[("MDM_TEST_MONITOR_WAITS", "7000")]);
    let text = log(data);
    if let Some(pid) = monitor_pid(data) {
        end(pid);
    }
    let _ = app.kill();
    let _ = app.wait();
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("no {what}:\n{text}"))
    };
    assert!(
        at("window opened: main") < at("crash reports on"),
        "the window waited for the monitor:\n{text}"
    );
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_command_that_deadlocks_is_reported() {
    freeze_while("visible", "freeze", "Its thread was waiting", false);
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_command_that_deadlocks_is_reported_while_minimized() {
    freeze_while("minimized", "freeze", "Its thread was waiting", false);
}

#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn a_busy_command_is_reported_while_minimized_and_answers_again() {
    freeze_while("minimized", "spin", "Its thread ran all along", true);
}
