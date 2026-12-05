//! Options → Remote's switches doing what they say at once, in the real app with a data folder
//! of its own, off the screens (MDM_OFFSCREEN): the automation API's check box (the command
//! line's answers follow it, no restart) and Files and reach's relay server (reach from anywhere
//! asks the relay typed: a fake one of the test's own on 127.0.0.1, which notes what it is asked;
//! MDM_REACH=loopback keeps everything else on this computer).
//!
//! The windows are driven through their accessibility tree, as a screen reader drives them (UI
//! Automation over AccessKit), as in options_drive.rs: the real pointer never moves and no other
//! program's window is looked at. They need OpenGL or Direct3D, so they run on request:
//! `cargo test -p mdm-app --test options_remote -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager");

/// The app's process, ended with the test whatever happens.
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

/// Wait until `done`, failing if the app quits first or `wait` passes.
fn wait_until(app: &mut Child, data: &Path, what: &str, wait: Duration, done: impl Fn() -> bool) {
    let until = Instant::now() + wait;
    while !done() {
        let text = log(data);
        assert!(!text.contains("panicked"), "the app panicked:\n{text}");
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{text}");
        }
        assert!(Instant::now() < until, "no {what} after {wait:?}:\n{text}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The app's settings as last saved.
fn saved(data: &Path) -> serde_json::Value {
    std::fs::read_to_string(data.join("downloads.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(|v| v["settings"].clone())
        .unwrap_or_default()
}

/// A data folder whose settings are the test's usual ones (no update check, no first-start
/// questions, English) with `more` on top.
fn data_with(dir: &Path, more: serde_json::Value) -> PathBuf {
    let mut s = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false, "show_complete": false,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
    });
    if let (Some(s), Some(more)) = (s.as_object_mut(), more.as_object()) {
        s.extend(more.clone());
    }
    let data = dir.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let list = serde_json::json!({ "version": 2, "next_id": 1, "items": [], "settings": s });
    std::fs::write(data.join("downloads.json"), list.to_string()).unwrap();
    data
}

/// The app off the screens on `data`, with `env` too.
fn start(data: &Path, env: &[(&str, &str)]) -> Process {
    let mut cmd = Command::new(APP);
    cmd.env("MDM_DATA_DIR", data).env("MDM_OFFSCREEN", "1");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut app = Process(cmd.spawn().unwrap());
    wait_until(
        &mut app.0,
        data,
        "the first frame",
        Duration::from_secs(60),
        || log(data).contains("first frame drawn"),
    );
    app
}

/// The command line's `args` against the app running on `data`.
fn cli(data: &Path, args: &[&str]) -> Output {
    Command::new(APP)
        .arg(mdm_cli::FLAG)
        .args(args)
        .env("MDM_DATA_DIR", data)
        .output()
        .unwrap()
}

/// `/show <what>` to the app running on `data` (a second launch hands it over).
fn show(data: &Path, what: &str) {
    let _ = Command::new(APP)
        .args(["/show", what])
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status();
}

/// Ask the app running on `data` to quit, and wait for it.
fn quit(app: &mut Process, data: &Path) {
    let _ = Command::new(APP)
        .arg("/exit")
        .env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .status();
    let until = Instant::now() + Duration::from_secs(15);
    while app.0.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// A PowerShell script's output.
fn powershell(script: &str) -> String {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// UI Automation over process `pid`'s visible windows whose title holds `window`: `$found`, the
/// elements `condition` (PowerShell building an AutomationElement condition) matches, then
/// `then` runs on them.
fn automate(pid: u32, window: &str, condition: &str, then: &str) -> String {
    let script = r#"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class UC {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
}
'@
$wins = New-Object System.Collections.ArrayList
[UC]::EnumWindows({ param($h, $l)
  $p = 0; [UC]::GetWindowThreadProcessId($h, [ref]$p) | Out-Null
  $t = New-Object System.Text.StringBuilder 512; [UC]::GetWindowText($h, $t, 512) | Out-Null
  if ($p -eq PID -and [UC]::IsWindowVisible($h) -and $t.ToString().Contains('WINDOW')) { [void]$wins.Add($h) }
  $true }, [IntPtr]::Zero) | Out-Null
$cond = CONDITION
$found = New-Object System.Collections.ArrayList
foreach ($h in $wins) {
  try { $root = [System.Windows.Automation.AutomationElement]::FromHandle($h) } catch { continue }
  foreach ($e in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)) { [void]$found.Add($e) }
}
THEN
"#;
    powershell(
        &script
            .replace("PID", &pid.to_string())
            .replace("WINDOW", &window.replace('\'', "''"))
            .replace("CONDITION", condition)
            .replace("THEN", then),
    )
}

/// Click the control named `name` (Invoke or Toggle) in a window whose title holds `window`,
/// once it is there, failing after 20 s.
fn click(app: &mut Process, data: &Path, window: &str, name: &str) {
    let pid = app.0.id();
    let condition = format!(
        "New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '{}')",
        name.replace('\'', "''")
    );
    let then = r#"
if ($found.Count -gt 0) {
  $e = $found[0]; $pat = $null
  if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) { $pat.Invoke(); 'clicked' }
  elseif ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pat)) { $pat.Toggle(); 'clicked' }
}"#;
    wait_until(
        &mut app.0,
        data,
        &format!("a control named '{name}' in '{window}'"),
        Duration::from_secs(20),
        || automate(pid, window, &condition, then) == "clicked",
    );
    // The click is the window's next frame's.
    std::thread::sleep(Duration::from_millis(600));
}

/// Type `value` into the only text box of a window whose title holds `window` (UI Automation's
/// Value pattern, as a screen reader's typing), failing after 20 s.
fn type_into_the_box(app: &mut Process, data: &Path, window: &str, value: &str) {
    let pid = app.0.id();
    let condition = "New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)";
    let then = format!(
        r#"
if ($found.Count -gt 0) {{
  $pat = $null
  if ($found[0].TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pat)) {{ $pat.SetValue('{}'); 'typed' }}
}}"#,
        value.replace('\'', "''")
    );
    wait_until(
        &mut app.0,
        data,
        &format!("a text box in '{window}'"),
        Duration::from_secs(20),
        || automate(pid, window, condition, &then) == "typed",
    );
    std::thread::sleep(Duration::from_millis(600));
}

/// Whether the command line's `status` is answered (the automation API on), else refused as off.
fn answered(data: &Path) -> bool {
    let out = cli(data, &["--json", "status"]);
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return true;
    }
    assert!(said.contains("automation API is off"), "{said}");
    assert!(said.contains("Options → Remote"), "says where: {said}");
    false
}

/// Options → Remote → "Automation API: let programs on this computer control DDM": ticked and
/// OK, the command line's `status` is answered at once (no restart) and the setting is saved;
/// unticked and OK, it is refused again, saying where to turn it on.
#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn the_automation_api_follows_its_check_box_at_once() {
    const BOX: &str = "Automation API: let programs on this computer control DDM";
    let dir = tempfile::tempdir().unwrap();
    let data = data_with(dir.path(), serde_json::json!({ "automation_api": false }));
    let mut app = start(&data, &[("MDM_REMOTE", "off")]);
    assert!(!answered(&data), "off as saved");

    show(&data, "options:remote");
    click(&mut app, &data, "Options", BOX);
    click(&mut app, &data, "Options", "OK");
    wait_until(
        &mut app.0,
        &data,
        "status answered",
        Duration::from_secs(10),
        || answered(&data),
    );
    wait_until(
        &mut app.0,
        &data,
        "the setting saved",
        Duration::from_secs(10),
        || saved(&data)["automation_api"] == true,
    );

    show(&data, "options:remote");
    click(&mut app, &data, "Options", BOX);
    click(&mut app, &data, "Options", "OK");
    wait_until(
        &mut app.0,
        &data,
        "status refused",
        Duration::from_secs(10),
        || !answered(&data),
    );
    assert_eq!(saved(&data)["automation_api"], false);
    quit(&mut app, &data);
}

/// A relay of the test's own on 127.0.0.1: its address, and the first line of each request it
/// was sent (left unanswered: being asked is all the test looks at).
fn fake_relay() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let noted = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let noted = noted.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut line = String::new();
                let _ = std::io::BufReader::new(&stream).read_line(&mut line);
                noted.lock().unwrap().push(line.trim().to_owned());
            });
        }
    });
    (url, asked)
}

/// Options → Remote → Files and reach... → Relay server: an address typed there and OK, reach
/// from anywhere starts again through that relay (the log says which) and asks it: here a fake
/// relay on 127.0.0.1, which notes iroh's requests. The setting is saved.
#[test]
#[ignore = "opens the app's windows (off-screen): needs OpenGL or Direct3D; run with --ignored"]
fn the_relay_server_typed_is_asked() {
    let (relay, asked) = fake_relay();
    let dir = tempfile::tempdir().unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let data = data_with(
        dir.path(),
        serde_json::json!({
            "remote_on": true, "remote_listen": "127.0.0.1", "remote_port": port,
            "remote_anywhere": true,
        }),
    );
    let mut app = start(&data, &[("MDM_REACH", "loopback")]);
    wait_until(
        &mut app.0,
        &data,
        "reach on, without a relay",
        Duration::from_secs(30),
        || log(&data).contains("through no relay"),
    );
    assert!(asked.lock().unwrap().is_empty(), "nothing asked of it yet");

    show(&data, "options:phones");
    type_into_the_box(&mut app, &data, "Files and reach", &relay);
    click(&mut app, &data, "Files and reach", "Close");
    click(&mut app, &data, "Options", "OK");
    let said = format!(
        "through the relay at {}",
        url::Url::parse(&relay)
            .unwrap()
            .origin()
            .ascii_serialization()
    );
    wait_until(
        &mut app.0,
        &data,
        "reach on again, through the relay typed",
        Duration::from_secs(30),
        || log(&data).contains(&said),
    );
    wait_until(
        &mut app.0,
        &data,
        "iroh asking the relay",
        Duration::from_secs(30),
        || !asked.lock().unwrap().is_empty(),
    );
    let first = asked.lock().unwrap()[0].clone();
    assert!(first.contains(" HTTP/1.1"), "an HTTP request: {first:?}");
    println!("the relay was asked: {:?}", asked.lock().unwrap());
    assert_eq!(saved(&data)["remote_relay"], relay.as_str());
    quit(&mut app, &data);
}
