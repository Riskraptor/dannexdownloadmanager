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
//!   read; over a cable straight between two computers too, which is used first while it
//!   answers (`Inner::announced`); by their name (mDNS) on every adapter and IPv6, directly at
//!   their last address when the router drops the rest, and again at once after sleep
//!   (`discovery::nearby`). Each one's state says how it is reached, or why not ([`PeerView`]).
//! * Paired from one computer: the other DDM asks its person by a prompt with the code
//!   ([`Lan::request`]), approved there too.
//! * Torrents: a DDM starting one asks its paired DDMs whether they share it now
//!   ([`Lan::torrent_peers`]), and takes those that do as its first peers, directly (a router
//!   that drops the local network's own announcements doesn't stand between them).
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

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub use catalog::Entry;
pub use pair::limit::{AFTER_BAD, DECLINED_FOR, HELLO_EVERY};
pub use pair::{Found, Request as PairRequest, View as PairView};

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
    /// Where it is reached now (while online), or was last.
    pub addr: Option<SocketAddr>,
    /// How it is reached now: None while it isn't.
    pub link: Option<Link>,
    /// Why it isn't reached: None while it is.
    pub problem: Option<Problem>,
}

/// How a paired DDM is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Over a cable straight between the two computers (169.254/16).
    Cable,
    /// Over a network: the adapter `PeerView::addr` is on says which (Wi-Fi, Ethernet, a VPN).
    Network,
}

/// Why a paired DDM isn't reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Not heard on any network this computer is on (off, asleep, away).
    NotFound,
    /// Heard at this address (its name, its announcement), but its connection is refused or
    /// never answered: its firewall keeps DDM out, or the router keeps the two apart.
    NoAnswer(SocketAddr),
    /// It answered, but no longer knows this DDM: it removed the pairing.
    Unpaired,
    /// Its key can't be read now (the system's keychain is locked).
    NoKey,
}

/// What the Pair window says besides the computers it lists: why another one isn't there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairHints {
    /// DDMs heard by their name with LAN Boost off.
    pub lan_off: Vec<String>,
    /// DDM can't look by name on this network (another program holds port 5353).
    pub no_names: bool,
}

/// How a check of where a paired DDM is ended (`Inner::check`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Answered,
    NoAnswer(SocketAddr),
    Unpaired,
}

/// How long a DDM heard from counts as there.
const ONLINE_FOR: Duration = Duration::from_secs(600);

/// Whether `addr` is on a cable straight between two computers: IPv4's link-local 169.254/16,
/// which each takes when no router hands out addresses, and which no router passes. The
/// fastest way to a paired DDM, often beside the home network's.
pub(crate) fn on_cable(addr: SocketAddr) -> bool {
    matches!(addr.ip(), IpAddr::V4(v) if v.is_link_local())
}

/// Where a paired DDM last heard from at `now` (`since` that long ago) is asked when it announces
/// itself at `addr`, in turn: over the cable first while it was reached there lately and the
/// announcement came over another network (the DDM is on both), then `addr`.
fn ask_order(now: Option<(SocketAddr, Duration)>, addr: SocketAddr) -> Vec<SocketAddr> {
    let cable = now
        .filter(|(a, since)| on_cable(*a) && !on_cable(addr) && *since < ONLINE_FOR)
        .map(|(a, _)| a);
    cable.into_iter().chain([addr]).collect()
}

/// Whether an authenticated request from `from` says where a paired DDM is, heard from at `now`
/// (`since` that long ago): yes, unless `from` is a cable it isn't reached over yet (its own
/// firewall may keep the cable out even though its requests come in over it: left to its
/// announcements, which are checked), or it is reached over a cable lately (a request over the
/// home network doesn't say the cable is gone).
fn request_says(now: Option<(SocketAddr, Duration)>, from: SocketAddr) -> bool {
    match now {
        Some((a, _)) if a == from => true,
        _ if on_cable(from) => false,
        Some((a, since)) => !(on_cable(a) && since < ONLINE_FOR),
        None => true,
    }
}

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
    /// The torrents this DDM shares now (info hashes, lowercase) and the port its torrent
    /// session listens on: what a paired DDM starting one of them is told (`serve::torrent`).
    pub(crate) torrents: RwLock<(Option<u16>, HashSet<String>)>,
    pub(crate) pairing: Mutex<pair::State>,
    /// Never held while the listener starts (the window reads it): [`Lan::apply`]'s changes go
    /// one after the other by `applying` instead.
    run: Mutex<Run>,
    applying: Mutex<()>,
    /// Where each paired DDM was heard from last, and when (this run).
    online: Mutex<HashMap<String, (SocketAddr, Instant)>>,
    /// A client for each paired DDM, trusting its authority only.
    clients: Mutex<HashMap<String, reqwest::Client>>,
    /// A paired DDM asked for a file this one is downloading: its downloads look for the
    /// paired DDMs again at once (`Finder::later`).
    pub(crate) asked: tokio::sync::Notify,
    /// How often each network may start a pairing here.
    pub(crate) hellos: Mutex<pair::limit::Limit>,
    /// The paired DDMs being asked whether they are where something said, and the addresses
    /// heard meanwhile, asked next.
    checking: Mutex<HashMap<String, Vec<(SocketAddr, bool)>>>,
    /// Each paired DDM's clock, as its last answer said.
    clocks: Mutex<HashMap<String, Clock>>,
    /// Seconds added to this computer's clock (tests: a computer whose clock is off).
    clock_shift: AtomicI64,
    /// How the last check of where each paired DDM is ended, when, and whether it had been heard
    /// there (an announcement, its name) or was only asked at its last address.
    reach: Mutex<HashMap<String, (Reach, Instant, bool)>>,
    /// The DDMs heard by their name with LAN Boost off (the Pair window says so).
    pub(crate) lan_off: Mutex<Vec<String>>,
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
        // The network knows this DDM by LAN Boost's id (mDNS), as its paired DDMs do.
        remote.set_identity(&me.id, "");
        Lan {
            inner: Arc::new(Inner {
                rt,
                remote,
                me,
                peers: Mutex::new(peers),
                catalog: RwLock::default(),
                torrents: RwLock::default(),
                pairing: Mutex::default(),
                run: Mutex::default(),
                applying: Mutex::default(),
                online: Mutex::default(),
                clients: Mutex::default(),
                asked: tokio::sync::Notify::new(),
                hellos: Mutex::default(),
                checking: Mutex::default(),
                clocks: Mutex::default(),
                clock_shift: AtomicI64::new(0),
                reach: Mutex::default(),
                lan_off: Mutex::default(),
            }),
        }
    }

    /// On or off as `config` says (nothing on the network before it is on). The listener starts
    /// or stops with it ([`mdm_remote::Remote::set_guest`]), which can take seconds: for a thread
    /// other than a window's.
    pub fn apply(&self, config: Config) {
        let config = Config {
            name: match mdm_remote::devices::clean_name(&config.name) {
                n if n.is_empty() => "DDM".to_owned(),
                n => n,
            },
            ..config
        };
        let _one = self.inner.applying.lock().unwrap();
        let stopped = {
            let mut run = self.inner.run.lock().unwrap();
            if run.config.as_ref() == Some(&config) {
                return;
            }
            run.config = Some(config.clone());
            run.discovery.take()
        };
        if let Some(d) = stopped {
            d.stop();
        }
        self.inner
            .remote
            .set_identity(&self.inner.me.id, &config.name);
        if config.on {
            self.inner
                .remote
                .set_guest(Some(serve::router(self.inner.clone())));
            self.inner
                .remote
                .set_looking(config.discovery != Discovery::Off);
            let discovery = discovery::start(&self.inner, &config.discovery);
            self.inner.run.lock().unwrap().discovery = discovery;
            // A Pair window opened meanwhile shows this DDM to the others now.
            if self.inner.pairing.lock().unwrap().is_open() {
                self.inner.say(discovery::Say::Pair);
            }
        } else {
            self.inner.remote.set_guest(None);
            self.inner.remote.set_looking(false);
            self.inner.pairing.lock().unwrap().close();
        }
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

    /// The torrents shared now (`hashes`, their info hashes) and the port the torrent session
    /// listens on (None: it doesn't): a paired DDM starting one of them connects to this one at
    /// once ([`Lan::torrent_peers`]).
    pub fn set_torrents(&self, port: Option<u16>, hashes: impl IntoIterator<Item = String>) {
        let hashes = hashes.into_iter().map(|h| h.to_ascii_lowercase()).collect();
        *self.inner.torrents.write().unwrap() = (port, hashes);
    }

    /// The paired DDMs that share torrent `hash` now, at their torrent ports: asked over LAN
    /// Boost (its HTTPS, the pair's token), all at once, each for 2 s at most. Empty while LAN
    /// Boost is off or none is there.
    pub async fn torrent_peers(&self, hash: &str) -> Vec<SocketAddr> {
        if !self.is_on() {
            return Vec::new();
        }
        let hash = hash.trim().to_ascii_lowercase();
        let peers = self.inner.peers.lock().unwrap().list();
        let mut asking = tokio::task::JoinSet::new();
        for p in peers.into_iter().filter(|p| self.inner.is_online(&p.id)) {
            let (Some(addr), Some(client)) = (self.inner.addr_of(&p.id), self.inner.client(&p))
            else {
                continue;
            };
            let headers = finder::headers(&self.inner, &p);
            let hash = hash.clone();
            asking.spawn(async move {
                let r = client
                    .post(format!("https://{addr}/lan/torrent"))
                    .headers(headers)
                    .json(&serve::TorrentAsk { hash })
                    .timeout(Duration::from_secs(2))
                    .send()
                    .await
                    .ok()
                    .filter(|r| r.status().is_success())?;
                let here: serve::TorrentHere = r.json().await.ok()?;
                (here.port != 0).then(|| SocketAddr::new(addr.ip(), here.port))
            });
        }
        let mut out = Vec::new();
        while let Some(r) = asking.join_next().await {
            if let Ok(Some(a)) = r {
                out.push(a);
            }
        }
        out
    }

    /// The paired DDMs, each with how it is reached now or why not.
    pub fn peers(&self) -> Vec<PeerView> {
        let all = self.inner.peers.lock().unwrap().all();
        let online = self.inner.online.lock().unwrap();
        let clocks = self.inner.clocks.lock().unwrap();
        let reach = self.inner.reach.lock().unwrap();
        all.into_iter()
            .map(|p| {
                let now = online
                    .get(&p.id)
                    .filter(|(_, t)| t.elapsed() < ONLINE_FOR)
                    .map(|(a, _)| *a);
                let link = now.map(|a| {
                    if on_cable(a) {
                        Link::Cable
                    } else {
                        Link::Network
                    }
                });
                // Why not: its key, then the last check's answer (a refusal only where it was
                // heard: a computer that is off doesn't answer at its last address either).
                let problem = match (now, p.keyed(), reach.get(&p.id)) {
                    (Some(_), _, _) => None,
                    (None, false, _) => Some(Problem::NoKey),
                    (None, true, Some((r, at, sighted))) if at.elapsed() < ONLINE_FOR => match r {
                        Reach::Unpaired => Some(Problem::Unpaired),
                        Reach::NoAnswer(a) if *sighted => Some(Problem::NoAnswer(*a)),
                        _ => Some(Problem::NotFound),
                    },
                    _ => Some(Problem::NotFound),
                };
                PeerView {
                    online: now.is_some(),
                    clock_off: clocks
                        .get(&p.id)
                        .filter(|c| c.far)
                        .map(|c| (c.off.unsigned_abs() + 30) / 60),
                    addr: now.or(p.addr),
                    link,
                    problem,
                    id: p.id,
                    name: p.name,
                    added: p.added,
                    seen: p.seen,
                }
            })
            .collect()
    }

    /// A pairing another DDM asked for while the Pair window is closed: what its prompt shows
    /// (the app shows it at once: the app is woken).
    pub fn request(&self) -> Option<PairRequest> {
        self.inner.pairing.lock().unwrap().request()
    }

    /// Not now, on the prompt: the request ends without counting, the other DDM is told, and
    /// its network asks no more for [`DECLINED_FOR`].
    pub fn decline(&self) {
        let told = self.inner.pairing.lock().unwrap().decline();
        if let Some((addr, key)) = told {
            self.inner
                .hellos
                .lock()
                .unwrap()
                .decline(addr.ip(), Instant::now());
            pair::start::cancel(&self.inner, addr, key);
        }
    }

    /// Why a DDM may be missing from the Pair window's list.
    pub fn pair_hints(&self) -> PairHints {
        PairHints {
            lan_off: self.inner.lan_off.lock().unwrap().clone(),
            no_names: self.inner.remote.mdns_status() == Some(mdm_mdns::Status::PortTaken),
        }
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

    /// Look for the paired DDMs again now, every way (a network changed, a cable was plugged
    /// in): announced, asked by name, and each asked directly where it was reached.
    pub fn look_now(&self) {
        if !self.is_on() {
            return;
        }
        self.inner.say(discovery::Say::Hello);
        self.inner.remote.look_now();
        self.inner.ask_directly();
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
    /// authenticated request to it was answered (`check`). A DDM reached over a cable lately
    /// that announces itself on the home network too (it is on both) is asked over the cable
    /// first, and stays there while it answers; the home network once it doesn't (unplugged).
    pub(crate) fn announced(self: &Arc<Self>, id: &str, addr: SocketAddr) {
        if self.addr_of(id) == Some(addr) {
            self.heard(id, addr);
            return;
        }
        let now = self.online_since(id);
        self.check(id, ask_order(now, addr), true);
    }

    /// Every paired DDM asked directly where it is reached now, or was last (a router that drops
    /// broadcasts and multicast still passes this): one that went away is no longer taken as
    /// there, one that came back is; a computer that isn't there doesn't count as refusing.
    pub(crate) fn ask_directly(self: &Arc<Self>) {
        let list = self.peers.lock().unwrap().list();
        for p in list {
            if let Some(a) = self.addr_of(&p.id) {
                self.check(&p.id, vec![a], false);
            }
        }
    }

    /// Where paired DDM `id` was heard from in this run, and how long ago.
    fn online_since(&self, id: &str) -> Option<(SocketAddr, Duration)> {
        self.online
            .lock()
            .unwrap()
            .get(id)
            .map(|(a, t)| (*a, t.elapsed()))
    }

    /// An authenticated request from paired DDM `id` came from `addr` (its listener's port):
    /// it is there, as [`request_says`] decides (Windows counts a cable without a router as a
    /// public network, which its firewall may keep closed).
    pub(crate) fn requested(&self, id: &str, addr: SocketAddr) {
        if request_says(self.online_since(id), addr) {
            self.heard(id, addr);
        }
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
        self.check(id, vec![addr], true);
    }

    /// A fresh announcement of paired DDM `id` was taken: its clock is near enough.
    pub(crate) fn on_time(&self, id: &str) {
        if let Some(c) = self.clocks.lock().unwrap().get_mut(id) {
            c.far = false;
        }
    }

    /// Asks paired DDM `id` whether it is at each of `addrs` in turn (`/lan/ping`, with the
    /// pair's token, through a connection that trusts its authority alone): there at the first
    /// one it answers at, its clock noted. How it ended is kept for its state (`sighted`: it was
    /// heard at the first address, so a refusal there is its firewall's, not its absence).
    pub(crate) fn check(self: &Arc<Self>, id: &str, addrs: Vec<SocketAddr>, sighted: bool) {
        let Some(peer) = self.peers.lock().unwrap().get(id).cloned() else {
            return;
        };
        if addrs.is_empty() {
            return;
        }
        // One check at a time for each: what comes meanwhile (a new address heard) is asked
        // after the addresses under way, not dropped.
        {
            let mut checking = self.checking.lock().unwrap();
            if let Some(queued) = checking.get_mut(&peer.id) {
                for a in addrs {
                    if !queued.iter().any(|(q, _)| *q == a) {
                        queued.push((a, sighted));
                    }
                }
                return;
            }
            checking.insert(peer.id.clone(), Vec::new());
        }
        let inner = self.clone();
        self.rt.spawn(async move {
            let mut found = None;
            // The answer kept for its state: a refusal where it was heard goes first.
            let mut outcome: Option<(Reach, bool)> = None;
            let mut asking: Vec<(SocketAddr, bool)> =
                addrs.into_iter().map(|a| (a, sighted)).collect();
            'asking: loop {
                for (addr, seen_there) in asking.drain(..) {
                    let answer = match inner.client(&peer) {
                        Some(c) => c
                            .get(format!("https://{addr}/lan/ping"))
                            .headers(finder::headers(&inner, &peer))
                            .send()
                            .await
                            .ok(),
                        None => None,
                    };
                    let failed = match answer {
                        Some(r) if r.status().is_success() => {
                            let time = r.json::<serve::Pong>().await.map(|p| p.time).ok();
                            found = Some((addr, time));
                            break 'asking;
                        }
                        // It answered, and doesn't know this DDM's token any more.
                        Some(r) if r.status() == reqwest::StatusCode::UNAUTHORIZED => {
                            Reach::Unpaired
                        }
                        _ => Reach::NoAnswer(addr),
                    };
                    if outcome.is_none_or(|(_, s)| !s && seen_there) {
                        outcome = Some((failed, seen_there));
                    }
                }
                let mut checking = inner.checking.lock().unwrap();
                match checking.get_mut(&peer.id) {
                    Some(q) if !q.is_empty() => asking = std::mem::take(q),
                    _ => break,
                }
            }
            inner.checking.lock().unwrap().remove(&peer.id);
            let (outcome, sighted) = match (&found, outcome) {
                (Some(_), _) | (None, None) => (Reach::Answered, sighted),
                (None, Some(o)) => o,
            };
            // Not at the address it was reached at: no longer taken as there (it went away, or
            // its address changed: its name or its announcement finds it again).
            if found.is_none() {
                let mut online = inner.online.lock().unwrap();
                if online
                    .get(&peer.id)
                    .is_some_and(|(a, _)| matches!(outcome, Reach::NoAnswer(x) if x == *a))
                {
                    online.remove(&peer.id);
                }
            }
            inner
                .reach
                .lock()
                .unwrap()
                .insert(peer.id.clone(), (outcome, Instant::now(), sighted));
            if let Some((addr, time)) = found {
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

#[cfg(test)]
mod cable_tests {
    use super::*;

    fn at(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    const CABLE: &str = "169.254.88.16:8463";
    const WIFI: &str = "192.168.88.16:8463";

    /// A DDM on both a cable and the home network is asked over the cable first while it was
    /// reached there lately; the home network alone once the cable is old news, or when it is
    /// the cable that announced.
    #[test]
    fn the_cable_is_asked_first_while_it_answers() {
        let lately = Some((at(CABLE), Duration::from_secs(30)));
        assert_eq!(ask_order(lately, at(WIFI)), vec![at(CABLE), at(WIFI)]);
        let long_ago = Some((at(CABLE), ONLINE_FOR + Duration::from_secs(1)));
        assert_eq!(ask_order(long_ago, at(WIFI)), vec![at(WIFI)]);
        let on_wifi = Some((at(WIFI), Duration::from_secs(30)));
        assert_eq!(ask_order(on_wifi, at(CABLE)), vec![at(CABLE)]);
        assert_eq!(ask_order(None, at(WIFI)), vec![at(WIFI)]);
        assert!(on_cable(at(CABLE)) && !on_cable(at(WIFI)));
        assert!(
            !on_cable(at("[fe80::1]:8463")),
            "IPv6's link-local has no zone in a URL"
        );
    }

    /// A request's address is believed as before on the home network; a cable's only once
    /// checked (announcements), and a cable in use isn't left for a request over Wi-Fi.
    #[test]
    fn a_request_over_a_cable_is_not_believed_unchecked() {
        let lately = Duration::from_secs(30);
        assert!(request_says(None, at(WIFI)));
        assert!(request_says(
            Some((at(WIFI), lately)),
            at("192.168.88.17:8463")
        ));
        assert!(
            !request_says(None, at(CABLE)),
            "its firewall may keep the cable out"
        );
        assert!(!request_says(Some((at(WIFI), lately)), at(CABLE)));
        assert!(request_says(Some((at(CABLE), lately)), at(CABLE)));
        assert!(!request_says(Some((at(CABLE), lately)), at(WIFI)));
        let long_ago = ONLINE_FOR + Duration::from_secs(1);
        assert!(request_says(Some((at(CABLE), long_ago)), at(WIFI)));
    }
}
