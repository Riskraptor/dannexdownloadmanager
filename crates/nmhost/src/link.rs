//! The host's line to the app while the extension keeps its port open (port.rs): one line
//! (`mdm_ipc::session`) instead of a connection for each command, Options' rules as the app
//! pushes them (or as the list file has them, read again only when it changes), the quality
//! menu's look-ups heard as they move on, and the app's asks passed to the browser. Without a
//! port (an older extension, Safari) none of this exists: every command takes a connection of its
//! own, and every message reads Options from the disk, as before.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use mdm_ipc::api::{VideoLookupAnswer, lookup};
use mdm_ipc::capture::CaptureRules;
use mdm_ipc::session::{self, Client, Event, Opened};
use serde_json::{Value, json};

use super::*;

/// How often the line is tried again while there is none (an app starting, or quitting and
/// coming back).
const LINK_EVERY: Duration = Duration::from_secs(1);

/// The list file is looked at for a change in Options this often while no app pushes them.
const WATCH_EVERY: Duration = Duration::from_secs(2);

/// With no app running and nothing being answered, the host ends after this long (saying `bye`,
/// `idle`): the extension opens its port again when it next asks something. Short, as a host
/// started for each message lived: DDM's setup replaces this program after DDM quit, and a host
/// still running then would hold it.
const IDLE_EXIT: Duration = Duration::from_secs(5);

/// How long a question about a look-up waits for the app's word between two askings, at most
/// (the word comes as the look-up moves on; this is in case it went missing).
const LOOKUP_RECHECK: Duration = Duration::from_millis(500);

/// How long the host, leaving, gives what it is still answering.
const LEAVE_WAIT: Duration = Duration::from_secs(2);

/// The host's link, set once its port opens.
static LINK: OnceLock<Arc<Link>> = OnceLock::new();

pub(super) struct Link {
    open: session::Open,
    state: Mutex<State>,
    /// Woken when the app says a look-up moved on, says `bye`, or the line comes or goes.
    moved: Condvar,
    /// A push to the extension (`{push: …}`).
    tell: Box<dyn Fn(Value) + Send + Sync>,
    /// The app's asks passed to the browser: the extension's number → the line and the app's.
    asks: Mutex<HashMap<u64, (Arc<Client>, u64)>>,
    next_ask: AtomicU64,
    /// The extension's messages being answered now (port.rs): the host never ends under them.
    working: Arc<AtomicUsize>,
}

#[derive(Default)]
struct State {
    line: Option<Arc<Client>>,
    /// The channel file of an app that answered without a line (an older app): it isn't asked
    /// for one again until the file changes (another app).
    one_shot: Option<Vec<u8>>,
    /// Options' rules as the app last pushed them over the line.
    pushed: Option<CaptureRules>,
    /// As last read from the list file, with the file's stamp.
    read: Option<(Stamp, CaptureRules)>,
    /// As the extension last heard of them: told again on a change only.
    told: Option<CaptureRules>,
    /// Counts the app's words about look-ups (and the line's comings and goings).
    lookups: u64,
    /// The app said `bye`.
    bye: bool,
}

/// The list file's size and time, when it has them.
type Stamp = Option<(u64, std::time::SystemTime)>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The list file's stamp now.
fn list_stamp() -> Stamp {
    let meta = std::fs::metadata(mdm_ipc::data_dir()?.join("downloads.json")).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// Options' rules as the list file has them, read again only when its stamp changed.
fn disk_rules(read: &mut Option<(Stamp, CaptureRules)>) -> CaptureRules {
    let stamp = list_stamp();
    match read {
        Some((at, rules)) if *at == stamp => rules.clone(),
        _ => {
            let rules = CaptureRules::load();
            *read = Some((stamp, rules.clone()));
            rules
        }
    }
}

/// Options' rules in `st`: as the app pushed them over a line still open, else as the list file
/// has them.
fn rules_now(st: &mut State) -> CaptureRules {
    if let Some(rules) = &st.pushed
        && st.line.as_ref().is_some_and(|l| l.alive())
    {
        return rules.clone();
    }
    disk_rules(&mut st.read)
}

/// `now` kept as what the extension heard: whether that is news to it (never before it heard of
/// any: it asks for them as its port opens).
fn news(told: &mut Option<CaptureRules>, now: CaptureRules) -> bool {
    let differs = told.as_ref().is_some_and(|told| *told != now);
    *told = Some(now);
    differs
}

/// The time after which a host with no app and nothing to answer ends (a test's own, shorter:
/// `MDM_TEST_HOST_IDLE_MS`).
fn idle_exit() -> Duration {
    std::env::var("MDM_TEST_HOST_IDLE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(IDLE_EXIT, Duration::from_millis)
}

impl Link {
    /// The link for `open`'s browser, set for the host's life: the line tried at once, then
    /// kept (and Options watched) by a thread of its own. `tell` pushes to the extension;
    /// `working` counts the messages being answered.
    pub(super) fn start(
        open: session::Open,
        tell: impl Fn(Value) + Send + Sync + 'static,
        working: Arc<AtomicUsize>,
    ) -> Arc<Link> {
        let link = Arc::new(Link {
            open,
            state: Mutex::default(),
            moved: Condvar::new(),
            tell: Box::new(tell),
            asks: Mutex::default(),
            next_ask: AtomicU64::new(0),
            working,
        });
        let _ = LINK.set(link.clone());
        link.connect();
        let mine = link.clone();
        let _ = std::thread::Builder::new()
            .name("ddm-host-link".into())
            .spawn(move || mine.run());
        link
    }

    /// The line to the app, while it is open.
    fn line(&self) -> Option<Arc<Client>> {
        lock(&self.state).line.clone().filter(|l| l.alive())
    }

    /// The line opened if it isn't: false when no app runs, or an older one (asked again only
    /// once its channel file changed).
    fn connect(self: &Arc<Self>) -> bool {
        {
            let st = lock(&self.state);
            if st.line.as_ref().is_some_and(|l| l.alive()) {
                return true;
            }
            if let Some(file) = &st.one_shot
                && channel_file().as_ref() == Some(file)
            {
                return false;
            }
        }
        let me = Arc::downgrade(self);
        let events = move |e: Event| {
            if let Some(link) = me.upgrade() {
                link.heard(e);
            }
        };
        match session::open(&self.open, events) {
            Ok(Opened::Line(line)) => {
                let mut st = lock(&self.state);
                st.line = Some(line);
                st.one_shot = None;
                st.lookups += 1;
                drop(st);
                self.moved.notify_all();
                true
            }
            Ok(Opened::OneShot(file)) => {
                lock(&self.state).one_shot = Some(file);
                false
            }
            Err(_) => false,
        }
    }

    /// What the app sent by itself.
    fn heard(&self, e: Event) {
        match e {
            Event::Push(v) => match v.get("push").and_then(Value::as_str) {
                Some("rules") => {
                    let Some(rules) = v
                        .get("rules")
                        .cloned()
                        .and_then(|r| serde_json::from_value::<CaptureRules>(r).ok())
                    else {
                        return;
                    };
                    let rules = rules.upgraded();
                    let tell = {
                        let mut st = lock(&self.state);
                        st.pushed = Some(rules.clone());
                        news(&mut st.told, rules)
                    };
                    if tell {
                        (self.tell)(json!({ "push": "rules" }));
                    }
                }
                // The browser's open tabs: the extension's to read or close (open-tabs.js).
                Some("tabs") => (self.tell)(v),
                Some("lookup") => {
                    lock(&self.state).lookups += 1;
                    self.moved.notify_all();
                }
                Some("bye") => {
                    lock(&self.state).bye = true;
                    self.moved.notify_all();
                }
                _ => {}
            },
            Event::Ask(n, v) => {
                let Some(line) = self.line() else { return };
                let id = self.next_ask.fetch_add(1, Ordering::Relaxed) + 1;
                lock(&self.asks).insert(id, (line, n));
                let mut push = json!({ "push": "ask", "ask": id });
                if let Some(cookies) = v.get("cookies") {
                    push["cookies"] = cookies.clone();
                }
                (self.tell)(push);
            }
            Event::Closed => {
                let mut st = lock(&self.state);
                st.lookups += 1;
                st.pushed = None;
                drop(st);
                self.moved.notify_all();
            }
        }
    }

    /// The extension's answer `m` to the app's ask it knows as `m.re` (port.rs), passed on.
    pub(super) fn answered(&self, m: &Message) {
        let Some((line, n)) = m.re.and_then(|id| lock(&self.asks).remove(&id)) else {
            return;
        };
        let mut fields = serde_json::Map::new();
        match &m.error {
            Some(e) => {
                fields.insert("error".into(), json!(e));
            }
            None => {
                fields.insert(
                    "cookies".into(),
                    json!(m.cookies.clone().unwrap_or_default()),
                );
                fields.insert("cookie_jar".into(), json!(m.cookie_jar));
            }
        }
        line.answer(n, fields);
    }

    /// Options' rules to answer by now: as the app pushed them over the line, else as the list
    /// file has them.
    pub(super) fn rules(&self) -> CaptureRules {
        rules_now(&mut lock(&self.state))
    }

    /// [`Link::rules`] for the extension's question about them: what it is answered is what it
    /// knows from now on, so a change from them is news to it (taken together with a push of
    /// the app's, which is then either in them or told after).
    pub(super) fn rules_told(&self) -> CaptureRules {
        let mut st = lock(&self.state);
        let rules = rules_now(&mut st);
        st.told = Some(rules.clone());
        rules
    }

    /// The line kept, Options watched while no app pushes them, and the host ended when the app
    /// says `bye` or none has been there for a while with nothing to answer.
    fn run(self: Arc<Self>) {
        let mut watched = Instant::now();
        let mut away: Option<Instant> = None;
        loop {
            {
                let st = lock(&self.state);
                let (st, _) = self
                    .moved
                    .wait_timeout_while(st, LINK_EVERY, |s| !s.bye)
                    .unwrap_or_else(PoisonError::into_inner);
                if st.bye {
                    drop(st);
                    self.leave("app-exit");
                }
            }
            let up = self.connect();
            if !up && watched.elapsed() >= WATCH_EVERY {
                watched = Instant::now();
                let tell = {
                    let mut st = lock(&self.state);
                    let rules = disk_rules(&mut st.read);
                    news(&mut st.told, rules)
                };
                if tell {
                    (self.tell)(json!({ "push": "rules" }));
                }
            }
            let older_app = lock(&self.state).one_shot.is_some() && mdm_ipc::instance_running();
            if up || older_app || self.working.load(Ordering::SeqCst) > 0 {
                away = None;
            } else if away.get_or_insert_with(Instant::now).elapsed() >= idle_exit() {
                self.leave("idle");
            }
        }
    }

    /// The host ends, the extension told why (`app-exit`: the app quit; `idle`: no app and
    /// nothing asked), after what it is answering now (a moment at most).
    fn leave(&self, why: &str) -> ! {
        port::seen_until_now();
        let start = Instant::now();
        while self.working.load(Ordering::SeqCst) > 0 && start.elapsed() < LEAVE_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }
        (self.tell)(json!({ "push": "bye", "why": why }));
        std::process::exit(0)
    }

    /// A question about a look-up (`ask`) answered once it is no longer `pending`, asked again
    /// each time the app says a look-up moved on, for `wait` at most.
    pub(super) fn until_settled(
        &self,
        mut ask: impl FnMut() -> VideoLookupAnswer,
        wait: Duration,
    ) -> VideoLookupAnswer {
        let start = Instant::now();
        loop {
            let seen = lock(&self.state).lookups;
            let answer = ask();
            let elapsed = start.elapsed();
            if answer.state != lookup::PENDING || elapsed >= wait {
                return answer;
            }
            let st = lock(&self.state);
            let _ = self
                .moved
                .wait_timeout_while(st, (wait - elapsed).min(LOOKUP_RECHECK), |s| {
                    s.lookups == seen && !s.bye
                });
        }
    }
}

/// The app's channel file as it is now.
fn channel_file() -> Option<Vec<u8>> {
    std::fs::read(mdm_ipc::endpoint_path()?).ok()
}

/// The link while a line to the app is open: it says when a look-up moves on.
pub(super) fn lookups() -> Option<Arc<Link>> {
    LINK.get().filter(|l| l.line().is_some()).cloned()
}

/// [`mdm_ipc::Handover::send`], over the line when there is one.
pub(super) fn send(handed: &mdm_ipc::Handover) -> Result<(), mdm_ipc::SendError> {
    if let Some(line) = LINK.get().and_then(|l| l.line()) {
        match line.send(handed.cmd()) {
            // The line went before the app had it, or before it said so: a connection of its
            // own, as ever (the app takes it once).
            Err(mdm_ipc::SendError::NotRunning(_) | mdm_ipc::SendError::NoAnswer(_)) => {}
            got => return got,
        }
    }
    handed.send()
}

/// [`mdm_ipc::request_checked`], over the line when there is one.
pub(super) fn request_checked(cmd: &mdm_ipc::Command) -> Result<String, mdm_ipc::SendError> {
    if let Some(line) = LINK.get().and_then(|l| l.line()) {
        match line.request_checked(cmd) {
            Err(mdm_ipc::SendError::NotRunning(_)) => {}
            got => return got,
        }
    }
    mdm_ipc::request_checked(cmd)
}
