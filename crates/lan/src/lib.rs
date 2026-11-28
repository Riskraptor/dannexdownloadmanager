//! LAN Boost: a DDM that has a file, or is downloading it, gives it to the other DDMs on the home
//! network it is paired with, at the local network's speed and checked piece by piece; two DDMs
//! downloading the same file share the work. Off until the user turns it on.
//!
//! * Paired DDMs only ([`pair`]): a code shown on both computers, paired on both. An unpaired
//!   device gets nothing, not even the list of files; a paired one only the files in this DDM's
//!   own download list ([`catalog`]), never a path.
//! * On the remote control's listener ([`mdm_remote::Remote::set_guest`]): its HTTPS, its port
//!   and its certificate authority, which each paired DDM keeps as the only one it trusts for
//!   this one; one listener, so one firewall question.
//! * Every request carries a token of its pair's ([`keys`]); none is in an address or a log.
//! * Found by quiet announcements on the local network ([`discovery`]) that only paired DDMs can
//!   read.
//! * Used through the engine's multi-source downloads ([`finder`]): another DDM is one more
//!   server, proven the same file, its bytes checked as every other server's, and dropped when
//!   it lies; one still downloading says which parts it holds ([`ranges`]), and new ones as
//!   they come.

pub mod catalog;
pub mod discovery;
mod finder;
pub mod keys;
pub mod pair;
pub mod peers;
pub mod ranges;
mod serve;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub use catalog::Entry;
pub use pair::limit::{AFTER_BAD, HELLO_EVERY};
pub use pair::{Found, View as PairView};

/// How DDMs find each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Discovery {
    /// Announcements broadcast on the local network (UDP [`discovery::packet::PORT`]).
    Broadcast,
    /// Sent to these addresses only, from `bind` (tests: 127.0.0.1).
    Fixed {
        bind: SocketAddr,
        to: Vec<SocketAddr>,
    },
    /// None: paired DDMs at the addresses they were last reached at.
    Off,
}

/// Whether LAN Boost is on, and how this DDM calls itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub on: bool,
    /// The computer's name, as the other DDMs show it.
    pub name: String,
    pub discovery: Discovery,
}

/// A paired DDM, as Options lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerView {
    pub id: String,
    pub name: String,
    /// When it paired and was last heard from, Unix seconds.
    pub added: i64,
    pub seen: i64,
    /// Heard from in the last few minutes.
    pub online: bool,
    /// Its clock is this many minutes off this one's, too far for its announcements to be
    /// taken (`discovery::packet::FRESH`), as its own answer said.
    pub clock_off: Option<u64>,
}

/// How long a DDM heard from counts as there.
const ONLINE_FOR: Duration = Duration::from_secs(600);

/// A paired DDM whose announcement came at a time too far from this clock's is asked its time
/// at most this often.
const CLOCK_ASK_EVERY: Duration = Duration::from_secs(60);

/// LAN Boost: one per app, cheap to clone.
#[derive(Clone)]
pub struct Lan {
    inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) rt: tokio::runtime::Handle,
    pub(crate) remote: mdm_remote::Remote,
    pub(crate) me: peers::Me,
    pub(crate) peers: Mutex<peers::Peers>,
    pub(crate) catalog: RwLock<Vec<Entry>>,
    pub(crate) pairing: Mutex<pair::State>,
    run: Mutex<Run>,
    /// Where each paired DDM was heard from last, and when (this run).
    online: Mutex<HashMap<String, (SocketAddr, Instant)>>,
    /// A client for each paired DDM, trusting its authority only.
    clients: Mutex<HashMap<String, reqwest::Client>>,
    /// A paired DDM asked for a file this one is downloading: its downloads look for the
    /// paired DDMs again at once (`Finder::later`).
    pub(crate) asked: tokio::sync::Notify,
    /// How often each network may start a pairing here.
    pub(crate) hellos: Mutex<pair::limit::Limit>,
    /// The paired DDMs being asked whether they are where an announcement says.
    checking: Mutex<std::collections::HashSet<String>>,
    /// Each paired DDM's clock, as its last answer said.
    clocks: Mutex<HashMap<String, Clock>>,
    /// Seconds added to this computer's clock (tests: a computer whose clock is off).
    clock_shift: AtomicI64,
}

/// A paired DDM's clock.
#[derive(Default)]
struct Clock {
    /// Seconds ahead of this one's (behind: negative), and whether that's too far.
    off: i64,
    far: bool,
    /// When it was last asked, its announcement too far off.
    asked: Option<Instant>,
}

#[derive(Default)]
struct Run {
    config: Option<Config>,
    discovery: Option<discovery::Running>,
}

impl Lan {
    /// LAN Boost keeping its files in `dir` (`lan/` in the data folder), serving on `remote`'s
    /// listener, the pairs' keys in `keys` (the system's keychain; None: in `peers.json`, as
    /// where there is none); off until [`Lan::apply`] turns it on.
    pub fn new(
        rt: tokio::runtime::Handle,
        dir: PathBuf,
        remote: mdm_remote::Remote,
        keys: Option<Arc<dyn peers::KeyStore>>,
    ) -> Lan {
        // Readable by the user only.
        if let Err(e) = mdm_ipc::private_dir(&dir) {
            tracing::warn!("LAN Boost: its folder can't be made ({e}); pairings won't be kept");
        }
        let me = peers::Me::load(Some(dir.join("me.json")));
        let peers = peers::Peers::load(Some(dir.join("peers.json")), keys);
        Lan {
            inner: Arc::new(Inner {
                rt,
                remote,
                me,
                peers: Mutex::new(peers),
                catalog: RwLock::default(),
                pairing: Mutex::default(),
                run: Mutex::default(),
                online: Mutex::default(),
                clients: Mutex::default(),
                asked: tokio::sync::Notify::new(),
                hellos: Mutex::default(),
                checking: Mutex::default(),
                clocks: Mutex::default(),
                clock_shift: AtomicI64::new(0),
            }),
        }
    }

    /// On or off as `config` says (nothing on the network before it is on).
    pub fn apply(&self, config: Config) {
        let config = Config {
            name: match mdm_remote::devices::clean_name(&config.name) {
                n if n.is_empty() => "DDM".to_owned(),
                n => n,
            },
            ..config
        };
        let mut run = self.inner.run.lock().unwrap();
        if run.config.as_ref() == Some(&config) {
            return;
        }
        if let Some(d) = run.discovery.take() {
            d.stop();
        }
        if config.on {
            self.inner
                .remote
                .set_guest(Some(serve::router(self.inner.clone())));
            run.discovery = discovery::start(&self.inner, &config.discovery);
        } else {
            self.inner.remote.set_guest(None);
            self.inner.pairing.lock().unwrap().close();
        }
        run.config = Some(config);
    }

    pub fn is_on(&self) -> bool {
        self.inner.on()
    }

    /// The files in the download list, as they are now.
    pub fn set_catalog(&self, entries: Vec<Entry>) {
        *self.inner.catalog.write().unwrap() = entries;
    }

    /// What a download's search asks for files from paired DDMs (`Options::finders`): None
    /// while LAN Boost is off or nothing is paired.
    pub fn finder(&self) -> Option<Arc<dyn mdm_engine::sources::Finder>> {
        (self.is_on() && !self.inner.peers.lock().unwrap().list().is_empty())
            .then(|| Arc::new(finder::LanFinder::new(&self.inner)) as _)
    }

    /// The paired DDMs.
    pub fn peers(&self) -> Vec<PeerView> {
        let online = self.inner.online.lock().unwrap();
        let clocks = self.inner.clocks.lock().unwrap();
        self.inner
            .peers
            .lock()
            .unwrap()
            .all()
            .into_iter()
            .map(|p| PeerView {
                online: online
                    .get(&p.id)
                    .is_some_and(|(_, t)| t.elapsed() < ONLINE_FOR),
                clock_off: clocks
                    .get(&p.id)
                    .filter(|c| c.far)
                    .map(|c| (c.off.unsigned_abs() + 30) / 60),
                id: p.id,
                name: p.name,
                added: p.added,
                seen: p.seen,
            })
            .collect()
    }

    /// Unpair DDM `id`: refused from its next request on.
    pub fn remove(&self, id: &str) {
        self.inner.peers.lock().unwrap().remove(id);
        self.inner.online.lock().unwrap().remove(id);
        self.inner.clients.lock().unwrap().remove(id);
    }

    /// Pair…: this DDM shows itself to the others whose Pair window is open, and lists them.
    pub fn open_pairing(&self) {
        self.inner.pairing.lock().unwrap().open();
        self.inner.say(discovery::Say::Pair);
    }

    /// The Pair window closed (a pairing under way is cancelled; one whose code was shown counts
    /// as a failed try).
    pub fn close_pairing(&self) {
        let cancel = self.inner.pairing.lock().unwrap().close();
        if let Some((addr, key)) = cancel {
            pair::start::cancel(&self.inner, addr, key);
        }
    }

    /// Codes differ: the person saw another code on the other computer. The try fails and
    /// counts, and the other side is told.
    pub fn reject(&self) {
        let told = self.inner.pairing.lock().unwrap().reject();
        if let Some((addr, key)) = told {
            pair::start::cancel(&self.inner, addr, key);
        }
    }

    /// Pair with `found`, one of those the Pair window lists.
    pub fn pair_with(&self, found: &Found) {
        let found = self
            .inner
            .pairing
            .lock()
            .unwrap()
            .begin(&found.id, Some(found.addr));
        if let Some(found) = found {
            let inner = self.inner.clone();
            self.inner.rt.spawn(pair::start::run(inner, found));
        }
    }

    /// The person saw the same code on both computers and pairs.
    pub fn approve(&self) {
        let done = self.inner.pairing.lock().unwrap().approve_here();
        if let Some(peer) = done {
            self.inner.paired(peer);
        }
    }

    /// What the Pair window shows.
    pub fn pairing(&self) -> PairView {
        self.inner.pairing.lock().unwrap().view()
    }

    /// Paired DDM `id` is at `addr` (as discovery would say: checked before it is believed).
    pub fn hint(&self, id: &str, addr: SocketAddr) {
        self.inner.announced(id, addr);
    }

    /// Where paired DDM `id` is believed to be now (tests).
    pub fn address_of(&self, id: &str) -> Option<SocketAddr> {
        self.inner.addr_of(id)
    }

    /// Announce this DDM to its paired DDMs now.
    pub fn announce(&self) {
        self.inner.say(discovery::Say::Hello);
    }

    /// Where discovery listens, while it does (tests).
    pub fn discovery_addr(&self) -> Option<SocketAddr> {
        self.inner
            .run
            .lock()
            .unwrap()
            .discovery
            .as_ref()
            .and_then(|d| d.local)
    }

    /// This DDM's id among DDMs.
    pub fn id(&self) -> String {
        self.inner.me.id.clone()
    }

    /// Tests: this computer's clock taken as `secs` seconds off.
    #[doc(hidden)]
    pub fn shift_clock(&self, secs: i64) {
        self.inner.clock_shift.store(secs, Ordering::Relaxed);
    }
}

impl Inner {
    pub(crate) fn on(&self) -> bool {
        self.run
            .lock()
            .unwrap()
            .config
            .as_ref()
            .is_some_and(|c| c.on)
    }

    /// The computer's name as this DDM gives it.
    pub(crate) fn name(&self) -> String {
        self.run
            .lock()
            .unwrap()
            .config
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }

    /// The HTTPS port the remote control's listener has, while it listens.
    pub(crate) fn port(&self) -> Option<u16> {
        match self.remote.status() {
            mdm_remote::Status::Listening(a) => a.first().map(|a| a.port()),
            _ => None,
        }
    }

    pub(crate) fn say(&self, what: discovery::Say) {
        if let Some(d) = &self.run.lock().unwrap().discovery {
            d.say(what);
        }
    }

    /// Now, in seconds since 1970 (`clock_shift` added).
    pub(crate) fn now_secs(&self) -> i64 {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        secs + self.clock_shift.load(Ordering::Relaxed)
    }

    /// Now, in minutes since 1970, as announcements say it.
    pub(crate) fn minute_now(&self) -> u64 {
        (self.now_secs().max(0) / 60) as u64
    }

    /// An announcement says paired DDM `id` is at `addr` (anyone on the network could have
    /// played it back). Its usual address: it is there. Another one: believed only once an
    /// authenticated request to it was answered (`check`).
    pub(crate) fn announced(self: &Arc<Self>, id: &str, addr: SocketAddr) {
        if self.addr_of(id) == Some(addr) {
            self.heard(id, addr);
            return;
        }
        self.check(id, addr);
    }

    /// An announcement tagged by paired DDM `id` came at a time too far from this clock's: its
    /// clock is off, or it was played back. Asked (`check`, at most once a minute): its answer
    /// says its time, and only that shows as its clock being off.
    pub(crate) fn off_time(self: &Arc<Self>, id: &str, addr: SocketAddr) {
        {
            let mut clocks = self.clocks.lock().unwrap();
            let c = clocks.entry(id.to_owned()).or_default();
            if c.asked.is_some_and(|t| t.elapsed() < CLOCK_ASK_EVERY) {
                return;
            }
            c.asked = Some(Instant::now());
        }
        self.check(id, addr);
    }

    /// A fresh announcement of paired DDM `id` was taken: its clock is near enough.
    pub(crate) fn on_time(&self, id: &str) {
        if let Some(c) = self.clocks.lock().unwrap().get_mut(id) {
            c.far = false;
        }
    }

    /// Asks paired DDM `id` whether it is at `addr` (`/lan/ping`, with the pair's token, through
    /// a connection that trusts its authority alone): there if it answers, its clock noted.
    fn check(self: &Arc<Self>, id: &str, addr: SocketAddr) {
        let Some(peer) = self.peers.lock().unwrap().get(id).cloned() else {
            return;
        };
        if !self.checking.lock().unwrap().insert(peer.id.clone()) {
            return;
        }
        let inner = self.clone();
        self.rt.spawn(async move {
            let answer = match inner.client(&peer) {
                Some(c) => c
                    .get(format!("https://{addr}/lan/ping"))
                    .headers(finder::headers(&inner, &peer))
                    .send()
                    .await
                    .ok()
                    .filter(|r| r.status().is_success()),
                None => None,
            };
            let time = match answer {
                Some(r) => Some(r.json::<serve::Pong>().await.map(|p| p.time).ok()),
                None => None,
            };
            inner.checking.lock().unwrap().remove(&peer.id);
            if let Some(time) = time {
                inner.heard(&peer.id, addr);
                if let Some(t) = time {
                    inner.clock_is(&peer.id, t - inner.now_secs());
                }
            }
        });
    }

    /// Paired DDM `id`'s clock is `off` seconds ahead of this one's (as it answered); said in
    /// the log once when it becomes too far for its announcements to be taken.
    fn clock_is(&self, id: &str, off: i64) {
        let far = off.unsigned_abs() > discovery::packet::FRESH * 60;
        let mut clocks = self.clocks.lock().unwrap();
        let c = clocks.entry(id.to_owned()).or_default();
        if far && !c.far {
            tracing::warn!(
                "LAN Boost: a paired DDM's clock is {} min off this one's; its announcements \
                 aren't taken until one is set right",
                (off.unsigned_abs() + 30) / 60
            );
        }
        c.off = off;
        c.far = far;
    }

    /// Paired DDM `id` was heard from at `addr`, authenticated (its token on a request, or an
    /// answer through a connection that trusts its authority alone).
    pub(crate) fn heard(&self, id: &str, addr: SocketAddr) {
        if self.peers.lock().unwrap().get(id).is_none() {
            return;
        }
        self.online
            .lock()
            .unwrap()
            .insert(id.to_owned(), (addr, Instant::now()));
        self.peers.lock().unwrap().heard(id, Some(addr));
    }

    /// Whether paired DDM `id` was heard from lately (an announcement, a request).
    pub(crate) fn is_online(&self, id: &str) -> bool {
        self.online
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|(_, t)| t.elapsed() < ONLINE_FOR)
    }

    /// Where paired DDM `id` is: where it was heard from in this run, else last reached.
    pub(crate) fn addr_of(&self, id: &str) -> Option<SocketAddr> {
        if let Some((a, _)) = self.online.lock().unwrap().get(id) {
            return Some(*a);
        }
        self.peers.lock().unwrap().get(id).and_then(|p| p.addr)
    }

    /// A pairing ended: the DDM is kept.
    pub(crate) fn paired(&self, peer: peers::Peer) {
        let (id, addr) = (peer.id.clone(), peer.addr);
        self.peers.lock().unwrap().add(peer);
        self.clients.lock().unwrap().remove(&id);
        if let Some(a) = addr {
            self.heard(&id, a);
        }
        tracing::info!("LAN Boost: paired with another DDM");
    }

    /// The client for paired DDM `peer`: its certificate authority the only one trusted, no
    /// proxy (one can't reach the local network), short timeouts.
    pub(crate) fn client(&self, peer: &peers::Peer) -> Option<reqwest::Client> {
        let mut clients = self.clients.lock().unwrap();
        if let Some(c) = clients.get(&peer.id) {
            return Some(c.clone());
        }
        let ca = reqwest::Certificate::from_der(&peer.ca()).ok()?;
        let c = reqwest::Client::builder()
            .tls_certs_only([ca])
            .no_proxy()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .build()
            .ok()?;
        clients.insert(peer.id.clone(), c.clone());
        Some(c)
    }
}
