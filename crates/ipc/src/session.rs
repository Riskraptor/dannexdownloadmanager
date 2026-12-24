//! The browser's open line: one connection from the native host to the running app that stays
//! open for as long as the browser's extension keeps its port to the host, with many requests
//! on it at once, both ways. A host started for each message (and a connection for each command)
//! was the browser integration's largest cost: every check of the video button and every
//! hand-off paid a process's start.
//!
//! Opening: the host's first line is a request line ([`Command::session`], its token, and
//! `startup`). An app that has open lines answers `{"session": 1, "version": …}` and keeps the
//! connection; an older one takes it for its startup entry's command (nothing changes in a running
//! app), answers `ok` and closes it: the host then asks one connection per command, as before.
//!
//! Then one JSON object per line, each way:
//! - host → app: `{"id": n, "cmd": {…}}` (a [`Command`]), answered `{"id": n, "answer": "…"}`
//!   with the line a connection of its own would have been answered (`ok`, `timeout`, a JSON
//!   answer…); `{"re": n, …}` answers the app's ask `n`.
//! - app → host, unasked: `{"push": "rules", "rules": {…}}` (Options' rules for the browser
//!   changed: [`push_rules`], and once as the line opens), `{"push": "lookup"}` (a quality menu's
//!   look-up moved on: [`push_lookup`]), `{"push": "tabs", "tabs": {…}}` (the browsers' open
//!   tabs read for their links, or closed: [`push_tabs`]), `{"push": "bye"}` (the app quits:
//!   [`push_bye`]); and
//!   `{"ask": n, "cookies": {"url", "private"}}`, the browser's cookies for an address now
//!   ([`browser_cookies`]).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{BrowserCookie, Command, Gate, Incoming, SendError};

/// The open line's version, said both ways as it opens.
pub const VERSION: u32 = 1;

/// Open lines an app keeps at once (one per browser with the extension, a few more while a
/// browser's host restarts); another is answered `busy`, and that host asks one connection per
/// command instead.
const MAX_LINES: usize = 32;

/// A line's requests the app works on at once; another is answered `busy` at once.
const MAX_REQUESTS: usize = 16;

/// How long a line's write may wait for the other end to read: a host that stopped reading is
/// let go, never the app's thread held.
const WRITE_WAIT: Duration = Duration::from_secs(2);

/// What the host says opening a line ([`Command::session`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    /// The line's version the host speaks ([`VERSION`]).
    pub v: u32,
    /// Its browser, by the names Options lists (`capture::browser_named`): the app asks that
    /// browser first for a download's cookies.
    pub browser: String,
    /// Which copy of the extension (`extension::copy_of`).
    pub copy: String,
    /// The extension's version (`extension::clean_version`), and the browser's program, when the
    /// host knows them (hosts since 2.5).
    pub version: String,
    pub program: String,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One JSON object as a line, written whole.
fn write_line(out: &Mutex<TcpStream>, v: &Value) -> bool {
    let mut line = v.to_string();
    line.push('\n');
    lock(out).write_all(line.as_bytes()).is_ok()
}

/// One line read, at most `max` bytes (a longer one ends the line). None: closed, broken or
/// too long.
fn read_line(r: &mut impl BufRead, max: usize) -> Option<String> {
    let mut buf = Vec::new();
    r.take(max as u64 + 1).read_until(b'\n', &mut buf).ok()?;
    if buf.last() != Some(&b'\n') {
        return None;
    }
    buf.pop();
    String::from_utf8(buf).ok()
}

// ---- the app's side --------------------------------------------------------------------------

/// One open line, as the app holds it.
struct Line {
    open: Open,
    out: Mutex<TcpStream>,
    /// The app's asks waiting for the browser's answer.
    asks: Mutex<HashMap<u64, SyncSender<Map<String, Value>>>>,
}

/// The app's open lines: where its pushes go, and whom it asks.
#[derive(Default)]
pub struct Hub {
    lines: Mutex<Vec<Arc<Line>>>,
    /// The rules last pushed: a line that opens later gets them first.
    rules: Mutex<Option<Value>>,
    asks: AtomicU64,
    /// Lines open now, counted apart (asked on every frame of the window).
    count: AtomicUsize,
    /// The commands taken lately, whichever way they came: one whose answer a line lost comes
    /// again by a connection of its own.
    pub(crate) given: crate::client::Given,
}

impl Hub {
    /// The app's own (its channel's, [`crate::serve`]).
    pub fn global() -> Arc<Hub> {
        static HUB: OnceLock<Arc<Hub>> = OnceLock::new();
        HUB.get_or_init(Default::default).clone()
    }

    /// How many lines are open.
    pub fn lines(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }

    /// How many open lines have an extension that reads the open tabs when asked ([`reads_tabs`]):
    /// an older one takes no notice of the push `tabs`, and a window waiting for it would wait
    /// for nothing.
    pub fn tab_readers(&self) -> usize {
        (lock(&self.lines).iter())
            .filter(|l| reads_tabs(&l.open.version))
            .count()
    }

    /// The browsers on a line now, as each opened it: those connected at this moment (Test browser
    /// integration).
    pub fn browsers(&self) -> Vec<Open> {
        lock(&self.lines).iter().map(|l| l.open.clone()).collect()
    }

    fn add(&self, line: Arc<Line>) {
        if let Some(rules) = lock(&self.rules).clone() {
            write_line(&line.out, &json!({ "push": "rules", "rules": rules }));
        }
        let mut lines = lock(&self.lines);
        lines.push(line);
        self.count.store(lines.len(), Ordering::Relaxed);
    }

    fn remove(&self, line: &Arc<Line>) {
        let mut lines = lock(&self.lines);
        lines.retain(|l| !Arc::ptr_eq(l, line));
        self.count.store(lines.len(), Ordering::Relaxed);
    }

    /// `v` written to every line; a line that can't take it is closed.
    fn push(&self, v: &Value) {
        let lines = lock(&self.lines).clone();
        for line in lines {
            if !write_line(&line.out, v) {
                let _ = lock(&line.out).shutdown(std::net::Shutdown::Both);
                self.remove(&line);
            }
        }
    }

    /// Options' rules for the browser changed (`rules`: a [`crate::capture::CaptureRules`]):
    /// the hosts answer by them at once, and tell their browsers.
    pub fn push_rules(&self, rules: Value) {
        *lock(&self.rules) = Some(rules.clone());
        self.push(&json!({ "push": "rules", "rules": rules }));
    }

    /// A quality menu's look-up moved on: a host holding a question about one asks again now.
    pub fn push_lookup(&self) {
        if self.lines() > 0 {
            self.push(&json!({ "push": "lookup" }));
        }
    }

    /// What the browsers' extensions are to do with the open tabs now ([`Tabs`]); how many
    /// browsers were told.
    pub fn push_tabs(&self, tabs: &Tabs) -> usize {
        self.push(&json!({ "push": "tabs", "tabs": tabs }));
        self.lines()
    }

    /// The app quits: every line is told and closed (its hosts end, and leave their program
    /// free for the setup to replace).
    pub fn push_bye(&self) {
        self.push(&json!({ "push": "bye" }));
        for line in std::mem::take(&mut *lock(&self.lines)) {
            let _ = lock(&line.out).shutdown(std::net::Shutdown::Both);
        }
        self.count.store(0, Ordering::Relaxed);
    }

    /// The browser's cookies for `url` now, asked of the browser the download came from first
    /// (`browser`, as Options names it), then of the others, within `wait` in all. None: no
    /// browser is on a line, or none answered (or may read that site).
    pub fn browser_cookies(
        &self,
        url: &str,
        private: bool,
        browser: Option<&str>,
        wait: Duration,
    ) -> Option<BrowserCookies> {
        let mut lines = lock(&self.lines).clone();
        lines.sort_by_key(|l| browser.is_none_or(|b| l.open.browser != b));
        let deadline = Instant::now() + wait;
        for line in lines {
            let id = self.asks.fetch_add(1, Ordering::Relaxed) + 1;
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            lock(&line.asks).insert(id, tx);
            let ask = json!({ "ask": id, "cookies": { "url": url, "private": private } });
            let got = if write_line(&line.out, &ask) {
                rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .ok()
            } else {
                None
            };
            lock(&line.asks).remove(&id);
            if let Some(found) = got.and_then(BrowserCookies::of) {
                return Some(found);
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        None
    }
}

/// What the app has the extensions do with the browsers' open tabs. `batch` is one gathering of
/// them, named by the extension that made it (`TabLinks::batch`): only that one closes or stops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Tabs {
    /// Their links read and sent, as Download links from all open tabs does.
    Gather,
    /// These closed: their links were taken.
    Close { batch: String, tabs: Vec<i64> },
    /// No more of them read: the list they went to is closed.
    Stop { batch: String },
}

/// The browser's cookies for an address, as its extension answered ([`Hub::browser_cookies`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrowserCookies {
    /// As a request's Cookie header ("" when it has none for that address).
    pub header: String,
    /// Each with its domain, path and flags.
    pub jar: Vec<BrowserCookie>,
}

impl BrowserCookies {
    /// The browser's answer `{"cookies": header, "cookie_jar": […]}`; None when it says why it
    /// has none to give (`error`).
    fn of(answer: Map<String, Value>) -> Option<BrowserCookies> {
        if answer.get("error").is_some_and(|e| !e.is_null()) {
            return None;
        }
        Some(BrowserCookies {
            header: answer
                .get("cookies")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            jar: answer
                .get("cookie_jar")
                .cloned()
                .and_then(|j| serde_json::from_value(j).ok())
                .unwrap_or_default(),
        })
    }
}

/// [`Hub::push_rules`] on the app's channel.
pub fn push_rules(rules: Value) {
    Hub::global().push_rules(rules);
}

/// [`Hub::push_lookup`] on the app's channel.
pub fn push_lookup() {
    Hub::global().push_lookup();
}

/// The first version of the extension that reads the browser's open tabs for their links (the
/// push `tabs`, `Tabs`).
const TABS_FROM: &str = "2.5.0";

/// Whether the extension of version `version` (as its line opened, `Open::version`) reads the open
/// tabs when asked: from [`TABS_FROM`] on, or from this app's own version when that is older (a
/// build made before its version number is set, whose own extension says that number too).
pub fn reads_tabs(version: &str) -> bool {
    let own = env!("CARGO_PKG_VERSION");
    let from = if crate::extension::newer(TABS_FROM, own) {
        own
    } else {
        TABS_FROM
    };
    !version.trim().is_empty() && !crate::extension::newer(from, version)
}

/// [`Hub::tab_readers`] on the app's channel.
pub fn tab_readers() -> usize {
    Hub::global().tab_readers()
}

/// [`Hub::push_tabs`] on the app's channel (it writes to each browser's line: beside the window).
pub fn push_tabs(tabs: &Tabs) -> usize {
    Hub::global().push_tabs(tabs)
}

/// [`Hub::push_bye`] on the app's channel.
pub fn push_bye() {
    Hub::global().push_bye();
}

/// [`Hub::browser_cookies`] on the app's channel (blocking: never on the window's thread).
pub fn browser_cookies(
    url: &str,
    private: bool,
    browser: Option<&str>,
    wait: Duration,
) -> Option<BrowserCookies> {
    Hub::global().browser_cookies(url, private, browser, wait)
}

/// What a line's requests are handed to: the app's channel as the listener has it.
pub(crate) struct Served {
    pub(crate) tx: Sender<Incoming>,
    pub(crate) wake: Arc<dyn Fn() + Send + Sync>,
    pub(crate) gate: Option<Gate>,
    pub(crate) hub: Arc<Hub>,
}

/// A line from the host: a request, or its answer to an ask.
#[derive(Deserialize)]
struct FromHost {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    cmd: Option<Command>,
    #[serde(default)]
    re: Option<u64>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// Lines open on this computer's app now (all its hubs: one, but for tests).
static OPEN_LINES: AtomicUsize = AtomicUsize::new(0);

/// Serve the line `open` opened on `conn` (its token checked): answered at once, then each of
/// its requests on a thread of its own, until it closes.
pub(crate) fn serve(conn: TcpStream, open: Open, served: Served) {
    if OPEN_LINES.fetch_add(1, Ordering::SeqCst) >= MAX_LINES {
        OPEN_LINES.fetch_sub(1, Ordering::SeqCst);
        let _ = (&conn).write_all(b"busy\n");
        return;
    }
    serve_line(conn, open, &served);
    OPEN_LINES.fetch_sub(1, Ordering::SeqCst);
}

fn serve_line(conn: TcpStream, open: Open, served: &Served) {
    let Ok(out) = conn.try_clone() else { return };
    let _ = out.set_write_timeout(Some(WRITE_WAIT));
    let _ = conn.set_read_timeout(None);
    let line = Arc::new(Line {
        open,
        out: Mutex::new(out),
        asks: Mutex::default(),
    });
    let hello = json!({ "session": VERSION, "version": env!("CARGO_PKG_VERSION") });
    if !write_line(&line.out, &hello) {
        return;
    }
    served.hub.add(line.clone());
    let working = Arc::new(AtomicUsize::new(0));
    let mut reader = BufReader::new(conn);
    while let Some(text) = read_line(&mut reader, crate::MAX_REQUEST) {
        let Ok(from) = serde_json::from_str::<FromHost>(&text) else {
            continue;
        };
        if let Some(re) = from.re {
            if let Some(tx) = lock(&line.asks).remove(&re) {
                let _ = tx.try_send(from.rest);
            }
            continue;
        }
        let Some(id) = from.id else { continue };
        let cmd = from.cmd.unwrap_or_default();
        // A line opens once; requests on it are answered, never more lines.
        if cmd.session.is_some() || working.fetch_add(1, Ordering::SeqCst) >= MAX_REQUESTS {
            if cmd.session.is_none() {
                working.fetch_sub(1, Ordering::SeqCst);
            }
            let said = if cmd.session.is_some() {
                "denied"
            } else {
                "busy"
            };
            write_line(&line.out, &json!({ "id": id, "answer": said }));
            continue;
        }
        let (mine, count) = (line.clone(), working.clone());
        let (tx, wake, gate) = (served.tx.clone(), served.wake.clone(), served.gate.clone());
        let hub = served.hub.clone();
        let answer = move || {
            let answer = crate::process(cmd, &tx, &*wake, gate.as_ref(), &hub.given);
            write_line(&mine.out, &json!({ "id": id, "answer": answer }));
            count.fetch_sub(1, Ordering::SeqCst);
        };
        let spawned = std::thread::Builder::new()
            .name("ddm-ipc-line".into())
            .spawn(answer);
        if spawned.is_err() {
            working.fetch_sub(1, Ordering::SeqCst);
            write_line(&line.out, &json!({ "id": id, "answer": "busy" }));
        }
    }
    served.hub.remove(&line);
    lock(&line.asks).clear();
}

// ---- the host's side -------------------------------------------------------------------------

/// What the app sends on a line by itself.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// `{"push": …}` as the app sent it.
    Push(Value),
    /// The app asks the browser something (`{"ask": n, …}`): answered by [`Client::answer`].
    Ask(u64, Value),
    /// The line closed: the app quit or the line broke (after a `bye` push, or without).
    Closed,
}

/// What came of opening a line.
pub enum Opened {
    /// The app keeps it open.
    Line(Arc<Client>),
    /// An app from before open lines answered `ok`: one connection per command, as ever. With
    /// the channel file it was read from (a new one means another app).
    OneShot(Vec<u8>),
}

/// The host's end of an open line to the running app.
pub struct Client {
    out: Mutex<TcpStream>,
    waiting: Mutex<HashMap<u64, SyncSender<String>>>,
    next: AtomicU64,
    alive: AtomicBool,
    /// The app's version, as it said opening the line.
    pub version: String,
}

/// Open a line to the running app for `open`'s browser; `events` hears what the app sends by
/// itself, on the line's own thread, ending with [`Event::Closed`]. Never starts an app.
pub fn open(open: &Open, events: impl Fn(Event) + Send + 'static) -> Result<Opened, SendError> {
    let cmd = Command {
        startup: true,
        session: Some(open.clone()),
        ..Default::default()
    };
    let (conn, file) =
        crate::client::request_line(&cmd, crate::REPLY_WAIT + Duration::from_secs(1))?;
    opened(conn, file, events)
}

/// The app's answer to a line's opening request, sent on `conn`: the line, or an older app's
/// `ok` (`file`: the channel file the request was sent by).
fn opened(
    conn: TcpStream,
    file: Vec<u8>,
    events: impl Fn(Event) + Send + 'static,
) -> Result<Opened, SendError> {
    let mut reader = BufReader::new(
        conn.try_clone()
            .map_err(|e| SendError::Refused(e.to_string()))?,
    );
    let first = read_line(&mut reader, crate::MAX_REQUEST)
        .ok_or_else(|| SendError::Refused("no answer".into()))?;
    if first.trim() == "ok" {
        return Ok(Opened::OneShot(file));
    }
    let hello: Value =
        serde_json::from_str(&first).map_err(|_| SendError::Refused(first.clone()))?;
    if hello.get("session").and_then(Value::as_u64).is_none() {
        return Err(SendError::Refused(first));
    }
    let _ = conn.set_read_timeout(None);
    let _ = conn.set_write_timeout(Some(WRITE_WAIT));
    let client = Arc::new(Client {
        out: Mutex::new(conn),
        waiting: Mutex::default(),
        next: AtomicU64::new(1),
        alive: AtomicBool::new(true),
        version: hello
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    });
    let mine = client.clone();
    let reading = move || {
        while let Some(text) = read_line(&mut reader, crate::MAX_REQUEST) {
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let (Some(id), Some(answer)) = (
                v.get("id").and_then(Value::as_u64),
                v.get("answer").and_then(Value::as_str),
            ) {
                if let Some(tx) = lock(&mine.waiting).remove(&id) {
                    let _ = tx.try_send(answer.to_owned());
                }
            } else if v.get("push").is_some() {
                events(Event::Push(v));
            } else if let Some(n) = v.get("ask").and_then(Value::as_u64) {
                events(Event::Ask(n, v));
            }
        }
        mine.alive.store(false, Ordering::SeqCst);
        lock(&mine.waiting).clear();
        events(Event::Closed);
    };
    std::thread::Builder::new()
        .name("ddm-ipc-line".into())
        .spawn(reading)
        .map_err(|e| SendError::Refused(e.to_string()))?;
    Ok(Opened::Line(client))
}

impl Client {
    /// Whether the line is still open.
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// `cmd` asked over the line, its answer line within `wait`. `NotRunning`: the line is
    /// closed and the app never had it (asking again by a connection of its own may reach an
    /// app); `NoAnswer`: it may have had it, and the answer didn't come.
    pub fn request(&self, cmd: &Command, wait: Duration) -> Result<String, SendError> {
        if !self.alive() {
            return Err(SendError::NotRunning("the line is closed".into()));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        lock(&self.waiting).insert(id, tx);
        let line = json!({ "id": id, "cmd": cmd });
        if !write_line(&self.out, &line) {
            lock(&self.waiting).remove(&id);
            self.close();
            return Err(SendError::NotRunning("the line broke".into()));
        }
        match rx.recv_timeout(wait) {
            Ok(answer) => Ok(answer),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.waiting).remove(&id);
                Err(SendError::NoAnswer("not in time".into()))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Err(SendError::NoAnswer("the line closed".into()))
            }
        }
    }

    /// [`crate::send`] over the line.
    pub fn send(&self, cmd: &Command) -> Result<(), SendError> {
        crate::client::acked(self.request(cmd, crate::client::ANSWER_WAIT)?)
    }

    /// [`crate::request_checked`] over the line.
    pub fn request_checked(&self, cmd: &Command) -> Result<String, SendError> {
        self.request(cmd, crate::REPLY_WAIT + Duration::from_secs(1))
    }

    /// The browser's answer to the app's ask `ask` (its fields: `cookies`, `cookie_jar`, or
    /// `error`).
    pub fn answer(&self, ask: u64, mut fields: Map<String, Value>) -> bool {
        fields.insert("re".into(), ask.into());
        write_line(&self.out, &Value::Object(fields))
    }

    /// Close the line (the app sees it end).
    pub fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = lock(&self.out).shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(test)]
mod tests;
