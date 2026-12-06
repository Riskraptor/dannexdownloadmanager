//! The native host on the extension's open port (`runtime.connectNative`), as the browser runs
//! it: the real program, many messages in flight on its standard streams, and a fake Dannex
//! Download Manager that keeps an open line (`mdm_ipc::session`) or, as an older app, takes one
//! connection per command. Nothing here ever lets the host start an app: every hand-off goes to
//! a fake app that is listening.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const HOST: &str = env!("CARGO_BIN_EXE_dannexdownloadmanager-nmhost");
const CALLER: &str = "chrome-extension://nphkobgebehllokfnmfdchmcbolllkif/";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/141.0.0.0 Safari/537.36";
const WAIT: Duration = Duration::from_secs(10);

/// A data folder of its own, with the app's Options as `settings` (downloads.json).
fn data_dir(name: &str, settings: Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mdm-nmhost-port-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    set_options(&dir, settings);
    dir
}

fn set_options(dir: &Path, settings: Value) {
    let list = json!({ "settings": settings });
    std::fs::write(dir.join("downloads.json"), list.to_string()).unwrap();
}

/// What the fake app heard: a command on its line or on a connection of its own, or the
/// browser's answer to its ask.
#[derive(Debug)]
enum Heard {
    Line(Value),
    Conn(Value),
    Answer(Value),
}

/// A fake app at the address `ipc.json` names. `lines`: it keeps open lines (else it is an app
/// from before them, answering a line's opening `ok`). A quality menu's question is answered
/// `pending` until [`FakeApp::ready`]; anything else `ok`.
struct FakeApp {
    heard: Receiver<Heard>,
    line: Arc<Mutex<Option<TcpStream>>>,
    ready: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl FakeApp {
    fn start(dir: &Path, lines: bool) -> FakeApp {
        Self::start_with(dir, lines, None)
    }

    /// [`FakeApp::start`], writing `on_open` on each line as it opens (the real app pushes the
    /// Options it last pushed to a line that opens).
    fn start_with(dir: &Path, lines: bool, on_open: Option<Value>) -> FakeApp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::fs::write(
            dir.join("ipc.json"),
            json!({ "port": port, "token": "t0k3n" }).to_string(),
        )
        .unwrap();
        let (tx, heard) = mpsc::channel();
        let line = Arc::new(Mutex::new(None::<TcpStream>));
        let ready = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (mine, is_ready, stopped) = (line.clone(), ready.clone(), stop.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let (tx, mine, is_ready) = (tx.clone(), mine.clone(), is_ready.clone());
                let on_open = on_open.clone();
                std::thread::spawn(move || serve(conn, lines, on_open, tx, mine, is_ready));
            }
        });
        FakeApp {
            heard,
            line,
            ready,
            stop,
        }
    }

    /// One line written to the open line, as the app pushes or asks.
    fn push(&self, v: Value) {
        let mut line = self.line.lock().unwrap();
        let s = line.as_mut().expect("no open line");
        s.write_all(format!("{v}\n").as_bytes()).unwrap();
    }

    fn has_line(&self) -> bool {
        self.line.lock().unwrap().is_some()
    }

    /// The app quits without a word (a crash): its line and listener go.
    fn crash(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(s) = self.line.lock().unwrap().take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }

    fn ready(&self) {
        self.ready.store(true, Ordering::SeqCst);
    }

    fn next(&self) -> Heard {
        self.heard
            .recv_timeout(WAIT)
            .expect("the app heard nothing")
    }
}

/// The app's answer to `cmd`.
fn app_answer(cmd: &Value, ready: &AtomicBool) -> String {
    match cmd["video_poll"].as_str() {
        Some(t) if ready.load(Ordering::SeqCst) => {
            json!({ "state": "ready", "token": t, "title": "Clip", "choices": [] }).to_string()
        }
        Some(t) => json!({ "state": "pending", "token": t }).to_string(),
        None => "ok".into(),
    }
}

fn serve(
    conn: TcpStream,
    lines: bool,
    on_open: Option<Value>,
    tx: mpsc::Sender<Heard>,
    line: Arc<Mutex<Option<TcpStream>>>,
    ready: Arc<AtomicBool>,
) {
    let mut reader = BufReader::new(conn.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let request: Value = serde_json::from_str(&first).unwrap_or_default();
    assert_eq!(request["token"], "t0k3n");
    if request.get("session").is_none_or(Value::is_null) {
        let answer = app_answer(&request, &ready);
        let _ = tx.send(Heard::Conn(request));
        let _ = (&conn).write_all(format!("{answer}\n").as_bytes());
        return;
    }
    assert_eq!(
        request["startup"], true,
        "an older app must take it for a startup"
    );
    if !lines {
        let _ = (&conn).write_all(b"ok\n");
        return;
    }
    let mut out = conn.try_clone().unwrap();
    out.write_all(b"{\"session\":1,\"version\":\"9.9.9\"}\n")
        .unwrap();
    if let Some(v) = &on_open {
        out.write_all(format!("{v}\n").as_bytes()).unwrap();
    }
    *line.lock().unwrap() = Some(conn.try_clone().unwrap());
    let mut text = String::new();
    while reader.read_line(&mut text).unwrap_or(0) > 0 {
        let v: Value = serde_json::from_str(&text).unwrap();
        text.clear();
        if v.get("re").is_some() {
            let _ = tx.send(Heard::Answer(v));
            continue;
        }
        let (id, cmd) = (v["id"].clone(), v["cmd"].clone());
        let answer = app_answer(&cmd, &ready);
        let _ = tx.send(Heard::Line(cmd));
        let reply = json!({ "id": id, "answer": answer });
        let mut held = line.lock().unwrap();
        if let Some(s) = held.as_mut() {
            let _ = s.write_all(format!("{reply}\n").as_bytes());
        }
    }
}

/// The host on an open port: what it writes comes to `out`, one message each.
struct Host {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<Value>,
}

impl Host {
    fn start(dir: &Path, envs: &[(&str, &str)]) -> Host {
        let mut child = Command::new(HOST)
            .arg(CALLER)
            .env("DDM_DATA_DIR", dir)
            .env("MDM_DATA_DIR", dir.join("not-this-one"))
            .envs(envs.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let (tx, out) = mpsc::channel();
        std::thread::spawn(move || {
            let mut len = [0u8; 4];
            while stdout.read_exact(&mut len).is_ok() {
                let mut body = vec![0u8; u32::from_le_bytes(len) as usize];
                if stdout.read_exact(&mut body).is_err() {
                    break;
                }
                let _ = tx.send(serde_json::from_slice(&body).unwrap());
            }
        });
        let stdin = child.stdin.take();
        Host { child, stdin, out }
    }

    fn send(&mut self, v: Value) {
        let body = v.to_string().into_bytes();
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(&(body.len() as u32).to_le_bytes()).unwrap();
        stdin.write_all(&body).unwrap();
        stdin.flush().unwrap();
    }

    /// The port opened as the extension opens it: its first message, answered with the port's
    /// version.
    fn open(dir: &Path, envs: &[(&str, &str)]) -> (Host, Value) {
        let mut host = Host::start(dir, envs);
        host.send(json!({ "id": 1, "port": 1, "rules": true, "userAgent": UA, "v": "9.9.9" }));
        let first = host.next();
        assert_eq!(
            (first["id"].as_u64(), first["port"].as_u64()),
            (Some(1), Some(1)),
            "{first}"
        );
        (host, first)
    }

    fn next(&self) -> Value {
        self.out.recv_timeout(WAIT).expect("the host said nothing")
    }

    /// Messages until one with `id`: the others (answers to other messages, pushes) kept.
    fn answer_to(&self, id: u64, others: &mut Vec<Value>) -> Value {
        loop {
            let v = self.next();
            if v["id"].as_u64() == Some(id) {
                return v;
            }
            others.push(v);
        }
    }

    fn close(&mut self) {
        self.stdin.take();
    }

    /// The host's exit, within `wait`.
    fn exits(&mut self, wait: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < wait {
            if let Ok(Some(status)) = self.child.try_wait() {
                return status.success();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the host is still running");
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// One host serves the whole session: questions and hand-offs in flight at once, each answer
/// carrying its message's id, a question held by the app holding up none of the others, and
/// every command on the one line (no connection of its own).
#[test]
fn many_messages_at_once_on_one_line() {
    let dir = data_dir("many", json!({ "auto_types": "ZIP" }));
    let app = FakeApp::start(&dir, true);
    let (mut host, first) = Host::open(&dir, &[]);
    assert_eq!(first["types"], "ZIP");
    until("the line opens", || app.has_line());
    // A question the app answers `pending`: held by the host (up to 1.5 s).
    host.send(json!({ "id": 2, "videoPoll": { "token": "tok" }, "userAgent": UA }));
    let mut sent = Vec::new();
    for i in 0..10u64 {
        host.send(json!({ "id": 10 + 2 * i, "panel": true, "url": format!("https://v{i}.test/watch"), "userAgent": UA }));
        host.send(json!({
            "id": 11 + 2 * i, "url": format!("https://x.test/f{i}.zip"),
            "filename": format!("C:/dl/f{i}.zip"), "userAgent": UA,
        }));
        sent.push(11 + 2 * i);
    }
    let mut answered = std::collections::BTreeMap::new();
    let mut order = Vec::new();
    while answered.len() < 21 {
        let v = host.next();
        let id = v["id"].as_u64().expect("an answer without its id");
        order.push(id);
        answered.insert(id, v);
    }
    // The held question came last: the others didn't wait for it.
    assert_eq!(order.last(), Some(&2), "{order:?}");
    for id in &sent {
        assert_eq!(answered[id]["ok"], true, "{}", answered[id]);
    }
    assert_eq!(answered[&2]["lookup"]["state"], "pending");
    let mut on_line = 0;
    while let Ok(h) = app.heard.recv_timeout(Duration::from_millis(300)) {
        match h {
            Heard::Line(cmd) => on_line += usize::from(cmd["url"].is_string()),
            Heard::Conn(cmd) => panic!("a connection of its own: {cmd}"),
            Heard::Answer(a) => panic!("an answer nobody asked for: {a}"),
        }
    }
    assert_eq!(on_line, 10);
    host.close();
    assert!(host.exits(WAIT));
}

/// The held question is answered as soon as the app says its look-up moved on, not at the
/// next of many askings.
#[test]
fn a_held_question_is_answered_when_the_app_says_so() {
    let dir = data_dir("held", json!({}));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    let asked = Instant::now();
    host.send(json!({ "id": 2, "videoPoll": { "token": "tok" }, "userAgent": UA }));
    assert!(matches!(app.next(), Heard::Line(c) if c["video_poll"] == "tok"));
    std::thread::sleep(Duration::from_millis(150));
    app.ready();
    app.push(json!({ "push": "lookup" }));
    let v = host.answer_to(2, &mut Vec::new());
    assert_eq!(v["lookup"]["state"], "ready", "{v}");
    assert!(
        asked.elapsed() < Duration::from_millis(1200),
        "{:?}",
        asked.elapsed()
    );
}

/// Options changed in the app reach the browser at once: the host tells it once (not again for
/// the same rules) and answers by them without reading the disk.
#[test]
fn options_pushed_by_the_app_reach_the_browser() {
    let dir = data_dir("rules", json!({ "auto_types": "ZIP" }));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    let rules =
        json!({ "push": "rules", "rules": { "auto_types": "ISO 7Z", "key_prevent": "shift" } });
    app.push(rules.clone());
    assert_eq!(host.next(), json!({ "push": "rules" }));
    app.push(rules);
    host.send(json!({ "id": 2, "rules": true, "userAgent": UA }));
    let mut others = Vec::new();
    let v = host.answer_to(2, &mut others);
    assert_eq!(v["types"], "ISO 7Z");
    assert_eq!(v["keys"]["prevent"], "shift");
    assert!(others.is_empty(), "told twice: {others:?}");
}

/// The app pushes its Options as the line opens: nothing comes to the browser before the port's
/// first answer (Host::open checks that its first message is that answer), and the browser is
/// told of them only if that answer didn't have them already.
#[test]
fn nothing_comes_before_the_ports_first_answer() {
    for round in 0..5 {
        let dir = data_dir(&format!("first{round}"), json!({ "auto_types": "ZIP" }));
        let on_open = json!({ "push": "rules", "rules": { "auto_types": "ISO" } });
        let app = FakeApp::start_with(&dir, true, Some(on_open));
        let (mut host, first) = Host::open(&dir, &[]);
        until("the line opens", || app.has_line());
        host.send(json!({ "id": 2, "rules": true, "userAgent": UA }));
        let mut others = Vec::new();
        let second = host.answer_to(2, &mut others)["types"].clone();
        // The push and the second answer may cross.
        while let Ok(v) = host.out.recv_timeout(Duration::from_millis(300)) {
            others.push(v);
        }
        let told = usize::from(first["types"] == "ZIP");
        assert_eq!(others, vec![json!({ "push": "rules" }); told], "{first}");
        // The second question may also come before the app's push is read (a slow machine):
        // answered from the list file then, the browser is told of the push after it, and its
        // next question gets the app's rules.
        if second != "ISO" {
            assert_eq!((&second, told), (&json!("ZIP"), 1), "{first}");
            host.send(json!({ "id": 3, "rules": true, "userAgent": UA }));
            assert_eq!(host.answer_to(3, &mut Vec::new())["types"], "ISO");
        }
    }
}

/// The app asks the browser for an address's cookies: the extension hears the ask, and its
/// answer goes back to the app.
#[test]
fn the_apps_ask_for_cookies_goes_to_the_browser_and_back() {
    let dir = data_dir("ask", json!({}));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    app.push(json!({ "ask": 7, "cookies": { "url": "https://x.test/a.zip", "private": false } }));
    let ask = host.next();
    assert_eq!(ask["push"], "ask");
    assert_eq!(ask["cookies"]["url"], "https://x.test/a.zip");
    host.send(json!({
        "re": ask["ask"], "cookies": "sid=2",
        "cookieJar": [{ "name": "sid", "value": "2", "domain": "x.test", "path": "/", "hostOnly": true }],
    }));
    let Heard::Answer(a) = app.next() else {
        panic!("no answer")
    };
    assert_eq!(a["re"], 7);
    assert_eq!(a["cookies"], "sid=2");
    assert_eq!(a["cookie_jar"][0]["host_only"], true);
    // A browser that may not read the site says so.
    app.push(json!({ "ask": 8, "cookies": { "url": "https://y.test/", "private": true } }));
    let ask = host.next();
    assert_eq!(ask["cookies"]["private"], true);
    host.send(json!({ "re": ask["ask"], "error": "site-access" }));
    let Heard::Answer(a) = app.next() else {
        panic!("no answer")
    };
    assert_eq!(
        (a["re"].as_u64(), a["error"].as_str()),
        (Some(8), Some("site-access"))
    );
}

/// The app quits: the browser hears `bye` (`app-exit`) and the host ends, leaving its program
/// free for the setup to replace.
#[test]
fn the_apps_bye_ends_the_host() {
    let dir = data_dir("bye", json!({}));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    app.push(json!({ "push": "bye" }));
    assert_eq!(host.next(), json!({ "push": "bye", "why": "app-exit" }));
    assert!(host.exits(WAIT));
}

/// The app quits just as a port opens (it says `bye` as the host's line opens, heard here while
/// the host pauses before it answers): the port's first message is still answered, before
/// `bye`, and the host ends then. Unanswered, the extension would take the port that closed for
/// a host that failed.
#[test]
fn a_bye_as_the_port_opens_comes_after_its_first_answer() {
    let dir = data_dir("byefirst", json!({}));
    let _app = FakeApp::start_with(&dir, true, Some(json!({ "push": "bye" })));
    let (mut host, _) = Host::open(&dir, &[("MDM_TEST_HOST_OPEN_PAUSE_MS", "300")]);
    assert_eq!(host.next(), json!({ "push": "bye", "why": "app-exit" }));
    assert!(host.exits(WAIT));
}

/// The app gone without a word (a crash), then another started: questions are still answered
/// meanwhile, and the host's next hand-off is on the new app's line.
#[test]
fn the_app_gone_and_back() {
    let dir = data_dir("back", json!({}));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    app.crash();
    // No app: a question that never starts one.
    host.send(json!({ "id": 2, "panel": true, "url": "https://v.test/watch", "userAgent": UA }));
    assert_eq!(host.answer_to(2, &mut Vec::new())["ok"], true);
    let again = FakeApp::start(&dir, true);
    until("the new line opens", || again.has_line());
    host.send(json!({ "id": 3, "url": "https://x.test/b.zip", "filename": "C:/dl/b.zip", "userAgent": UA }));
    assert_eq!(host.answer_to(3, &mut Vec::new())["ok"], true);
    assert!(matches!(again.next(), Heard::Line(c) if c["url"] == "https://x.test/b.zip"));
}

/// An app from before open lines: one connection per command, as ever; Options changed on the
/// disk reach the browser all the same (the host looks at the list file).
#[test]
fn an_older_app_gets_a_connection_per_command() {
    let dir = data_dir("older", json!({ "auto_types": "ZIP" }));
    let app = FakeApp::start(&dir, false);
    let (mut host, _) = Host::open(&dir, &[]);
    host.send(json!({ "id": 2, "url": "https://x.test/c.zip", "filename": "C:/dl/c.zip", "userAgent": UA }));
    assert_eq!(host.answer_to(2, &mut Vec::new())["ok"], true);
    assert!(matches!(app.next(), Heard::Conn(c) if c["url"] == "https://x.test/c.zip"));
    assert!(!app.has_line());
    set_options(&dir, json!({ "auto_types": "ISO" }));
    assert_eq!(host.next(), json!({ "push": "rules" }));
    host.send(json!({ "id": 3, "rules": true, "userAgent": UA }));
    assert_eq!(host.answer_to(3, &mut Vec::new())["types"], "ISO");
}

/// The port closed while a question is held: its answer is still written before the host ends.
#[test]
fn the_port_closed_waits_for_answers_in_flight() {
    let dir = data_dir("eof", json!({}));
    let app = FakeApp::start(&dir, true);
    let (mut host, _) = Host::open(&dir, &[]);
    until("the line opens", || app.has_line());
    host.send(json!({ "id": 2, "videoPoll": { "token": "tok" }, "userAgent": UA }));
    host.close();
    let v = host.answer_to(2, &mut Vec::new());
    assert_eq!(v["lookup"]["state"], "pending");
    assert!(host.exits(WAIT));
}

/// No app running and nothing asked: the host ends by itself (`bye`, `idle`).
#[test]
fn an_idle_host_without_an_app_ends() {
    let dir = data_dir("idle", json!({}));
    let (mut host, _) = Host::open(&dir, &[("MDM_TEST_HOST_IDLE_MS", "300")]);
    assert_eq!(host.next(), json!({ "push": "bye", "why": "idle" }));
    assert!(host.exits(WAIT));
}

/// A message without an id on an open port (and before one) is answered as a host of its own
/// answers it: the extension of before ports is served as ever.
#[test]
fn a_message_without_an_id_is_answered_as_before() {
    let dir = data_dir("no-id", json!({ "auto_types": "PDF" }));
    let mut host = Host::start(&dir, &[]);
    host.send(json!({ "rules": true, "userAgent": UA }));
    let v = host.next();
    assert_eq!((v["types"].as_str(), v.get("id")), (Some("PDF"), None));
    host.close();
    assert!(host.exits(WAIT));
}
