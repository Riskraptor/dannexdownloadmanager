//! The extension's open port (`runtime.connectNative`): one host for the browser's session
//! instead of one started for each message. Every message on it has an `id`, answered with the
//! same `id` as soon as it is ready (a slow one, a download waiting for the app's start, holds
//! up none of the others); the host pushes `{push: …}` by itself: `rules` (Options changed:
//! the extension asks for them again), `ask` (the app asks the browser for an address's
//! cookies, answered `{re, cookies, cookieJar}` or `{re, error}`), `tabs` (the app has the
//! extension read or close the open tabs: `mdm_ipc::session::Tabs`) and `bye` (the host ends:
//! `app-exit`, `idle`). The first message says `port` ([`PORT_VERSION`]) and is answered with
//! it: an older host answers without an `id`, and the extension sends one message per host to
//! it, as before. A message without an `id` is still answered as one.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::link::Link;
use super::*;

/// The version of the port's messages this host speaks (the extension's `PORT_VERSION`).
pub(super) const PORT_VERSION: u32 = 1;

/// How long the host, its port closed, waits for what it is still answering (a download waiting
/// for the app's start, at most `START_WAIT`).
const CLOSING_WAIT: Duration = Duration::from_secs(25);

/// Where answers and pushes go: the browser reads them in turn, each written whole.
pub(super) type Out = Arc<Mutex<io::Stdout>>;

/// The pushes held until the port's first answer is written: the extension takes the port as
/// open only from that answer, and a message before it without an `id` would look like an older
/// host's answer (the app pushes Options as soon as the line opens).
type Held = Arc<Mutex<Option<Vec<serde_json::Value>>>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `v` written to the extension as one message.
pub(super) fn write(out: &Out, v: &impl Serialize) -> io::Result<()> {
    let json = serde_json::to_vec(v).map_err(io::Error::other)?;
    write_message(&mut *lock(out), &json)
}

/// The open port: its link to the app and the messages being answered.
pub(super) struct Port {
    out: Out,
    held: Held,
    copy: String,
    link: Arc<Link>,
    working: Arc<AtomicUsize>,
}

/// The browser, the extension's version and its copy DDM last heard of from this host's port
/// (`Port::mark_seen`).
static SEEN: Mutex<Option<(String, String, String)>> = Mutex::new(None);

/// The browser was connected until now (its port closes, or the host ends): noted, so that the
/// app can say when it last was.
pub(super) fn seen_until_now() {
    if let Some((browser, version, copy)) = lock(&SEEN).as_ref() {
        mdm_ipc::extension::mark_seen(browser, version, copy, caller_program());
    }
}

impl Port {
    /// The port opened by its first message `m` (for the extension copy `copy`).
    pub(super) fn open(m: &Message, copy: &str, out: Out) -> Arc<Port> {
        // The first message counts as being answered from now until its answer is written
        // (`answer`): a host told `bye` as its line opens (an app quitting just then) answers it
        // before it ends, and the extension never takes a port that closed unanswered for a host
        // that failed.
        let working = Arc::new(AtomicUsize::new(1));
        let rules = mdm_ipc::capture::CaptureRules::load();
        let named = Message {
            named: custom_browser(&rules),
            user_agent: m.user_agent.clone(),
            brands: m.brands.clone(),
            ..Default::default()
        };
        let open = mdm_ipc::session::Open {
            v: mdm_ipc::session::VERSION,
            browser: browser(&named).to_owned(),
            copy: copy.to_owned(),
            version: mdm_ipc::extension::clean_version(m.v.as_deref().unwrap_or_default())
                .to_owned(),
            program: caller_program()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let held: Held = Arc::new(Mutex::new(Some(Vec::new())));
        let (pushes, holding) = (out.clone(), held.clone());
        let link = Link::start(
            open,
            move |v| {
                let mut held = lock(&holding);
                match held.as_mut() {
                    Some(queue) => queue.push(v),
                    None => {
                        let _ = write(&pushes, &v);
                    }
                }
            },
            working.clone(),
        );
        // A test's pause between the line opening and the first message being answered
        // (`MDM_TEST_HOST_OPEN_PAUSE_MS`), where an app quitting just then says `bye`.
        if let Some(ms) = std::env::var("MDM_TEST_HOST_OPEN_PAUSE_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
        {
            std::thread::sleep(Duration::from_millis(ms));
        }
        Arc::new(Port {
            out,
            held,
            copy: copy.to_owned(),
            link,
            working,
        })
    }

    /// Message `m` (read at `read`) answered on a thread of its own, its answer carrying its
    /// `id` (and the port's version, to its first).
    pub(super) fn request(self: &Arc<Self>, id: u64, m: Message, read: std::time::Instant) {
        self.working.fetch_add(1, Ordering::SeqCst);
        let port = self.clone();
        let opening = m.port.is_some();
        let work = move || {
            let reply = port.respond(m, read);
            let mut v = serde_json::to_value(&reply).unwrap_or_else(|_| serde_json::json!({}));
            v["id"] = id.into();
            if opening {
                v["port"] = PORT_VERSION.into();
            }
            port.answer(&v);
            port.working.fetch_sub(1, Ordering::SeqCst);
        };
        if let Err(e) = std::thread::Builder::new()
            .name("ddm-host-msg".into())
            .spawn(work)
        {
            self.working.fetch_sub(1, Ordering::SeqCst);
            let mut v =
                serde_json::to_value(Reply::failed("refused", e.to_string())).unwrap_or_default();
            v["id"] = id.into();
            self.answer(&v);
        }
    }

    /// An answer written, then what was held for the first one (in order, before anything
    /// pushed after).
    fn answer(&self, v: &serde_json::Value) {
        let mut held = lock(&self.held);
        let _ = write(&self.out, v);
        if let Some(pushes) = held.take() {
            for push in pushes {
                let _ = write(&self.out, &push);
            }
            // The first answer is out (`open`).
            self.working.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// The answer to `m`: as a host of its own would give it, under Options as the app last
    /// pushed them.
    fn respond(&self, mut m: Message, read: std::time::Instant) -> Reply {
        let rules = if m.rules {
            self.link.rules_told()
        } else {
            self.link.rules()
        };
        let rules_ms = read.elapsed().as_millis();
        m.named = custom_browser(&rules);
        self.mark_seen(browser(&m), m.v.as_deref().unwrap_or_default());
        let hands = hands_over(&m);
        let reply = answer(m, &rules);
        if hands && reply.ok {
            log_line(&handed_line_open(rules_ms, read.elapsed().as_millis()));
        }
        reply
    }

    /// The app learns this browser has the extension (extension.rs): once for the port, and again
    /// when what it would write changes.
    fn mark_seen(&self, browser: &str, version: &str) {
        let now = (browser.to_owned(), version.to_owned(), self.copy.clone());
        let mut seen = lock(&SEEN);
        if seen.as_ref() != Some(&now) {
            mdm_ipc::extension::mark_seen(browser, version, &self.copy, caller_program());
            *seen = Some(now);
        }
    }

    /// The extension's answer to the app's ask (`m.re`).
    pub(super) fn answered(&self, m: &Message) {
        self.link.answered(m);
    }

    /// The port closed: what is still being answered is given its time.
    pub(super) fn close(&self) {
        // First: the browser ends the host soon after.
        seen_until_now();
        let start = std::time::Instant::now();
        while self.working.load(Ordering::SeqCst) > 0 && start.elapsed() < CLOSING_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The log line for a hand-over on the open port: the time reading Options and the time to the
/// app's answer, in milliseconds.
pub(super) fn handed_line_open(rules_ms: u128, total_ms: u128) -> String {
    format!(
        "start time: browser integration: handed to DDM in {total_ms} ms ({rules_ms} ms reading Options; on the open line)"
    )
}
