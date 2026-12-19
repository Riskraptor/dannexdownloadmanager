//! Dannex Download Manager's remote control (#141): a phone or another computer on the local
//! network adds downloads and torrents, sees the list and controls it, from a small web page
//! DDM serves over HTTPS. Off by default (Options → Remote).
//!
//! * One command path: every request becomes an [`mdm_ipc::Command`] marked `remote`, handed to
//!   the app through its command channel ([`mdm_ipc::Sink`]) and answered by the app as the
//!   automation API is: downloads added this way get the categories, queues, limits, adapter
//!   and kill switch of any other.
//! * Paired devices only: a code shown in DDM pairs a device ([`pairing`]), which gets a token of
//!   its own ([`devices`]), removable in Options.
//! * Local network only: one listener per local network address ([`addrs`]), never all at once.
//! * HTTPS with certificates from DDM's own authority, made once and held to local names
//!   ([`certs`]), which a phone may install to trust the page and install it as an app that its
//!   share sheet sends links to ([`share`]); plain `http://` is redirected ([`tls`]).
//! * Files sent to the paired devices (Send to phone) are offered on their page, saved from an
//!   address only they are given, in parts a phone resumes ([`sent`]); files they send come in
//!   resumable pieces ([`uploads`]), followed moment by moment ([`receiving`]), asked about first
//!   when very large ([`asks`]), remembered once saved ([`history`]); the app's side of both is
//!   [`transfers`]'s.
//! * Found by its name: while it listens on the local network it says so as a `_ddm._tcp`
//!   service (mDNS), which DDM's phone app and the other DDMs find it by ([`advert`]).
//! * A social site's post shared from a phone is looked up by the app with no window: the phone
//!   follows what it found, or why nothing ([`looks`]).
//!
//! The threats and how each is handled: docs/remote-control.md#security.

pub mod addrs;
pub mod advert;
pub mod aria2;
pub mod asks;

/// The SHA-256 of an authority's DER, lowercase hex: what the pairing QR code pins
/// (`Remote::pairing_link`).
pub fn authority_pin(der: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(der))
}
pub mod certs;
pub mod devices;
pub mod events;
pub mod history;
mod http;
pub mod looks;
pub mod pairing;
pub mod reach;
pub mod receiving;
mod searches;
pub mod sent;
pub mod share;
pub mod tls;
pub mod transfers;
pub mod uploads;

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub use devices::Device;
pub use http::Peer;

/// Where and whether to listen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub on: bool,
    /// 0: any free port (tests).
    pub port: u16,
    /// "" every local network address; an address; an adapter's name ([`addrs::chosen`]).
    pub listen: String,
    /// Names besides the addresses a request may be sent to (`Host`): a server's name in DNS,
    /// a reverse proxy's.
    pub hosts: Vec<String>,
}

/// The default port.
pub const PORT: u16 = 8463;

impl Default for Config {
    fn default() -> Self {
        Config {
            on: false,
            port: PORT,
            listen: String::new(),
            hosts: Vec::new(),
        }
    }
}

/// What the remote control is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not started yet ([`Remote::apply`] is still to run, or at it for the first time).
    Starting,
    Off,
    /// Listening at these addresses.
    Listening(Vec<SocketAddr>),
    /// On, but no address to listen on (no local network now, or the address chosen is gone);
    /// it starts when one comes.
    NoAddress,
    /// The port is taken by another program.
    PortInUse(u16),
    /// Anything else (the certificate could not be made…).
    Failed(String),
}

/// The page's texts in one language: `texts` maps each English text to its translation.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct PageTexts {
    pub lang: String,
    pub rtl: bool,
    pub texts: std::collections::BTreeMap<String, String>,
}

/// The app's translations for the page: given the browser's languages (`de-DE,de,en`), the
/// texts in the best one DDM has.
pub type Texts = Arc<dyn Fn(&str) -> PageTexts + Send + Sync>;

/// The remote control: one per app, cheap to clone.
#[derive(Clone)]
pub struct Remote {
    inner: Arc<Inner>,
}

struct Inner {
    rt: tokio::runtime::Handle,
    /// `remote/` in the data folder: certificate, paired devices.
    dir: PathBuf,
    sink: mdm_ipc::Sink,
    texts: Texts,
    /// Never held while the system is asked something (the window reads it): what listens is
    /// started again by one thread at a time, which holds `restarts` instead.
    state: Mutex<State>,
    restarts: Mutex<()>,
    devices: Mutex<devices::Devices>,
    pairing: Mutex<pairing::Pairing>,
    /// Files offered to the paired devices (Send to phone).
    sent: Mutex<sent::Sent>,
    /// When their files were last looked at, and the sends the window read last
    /// ([`Remote::sends`]).
    sent_looked: Mutex<Option<std::time::Instant>>,
    sent_shown: Mutex<Vec<sent::SendView>>,
    /// Files the paired devices send this computer, how each is going this run, the ones the
    /// person is asked about, and those saved.
    uploads: Mutex<uploads::Uploads>,
    tracker: Mutex<receiving::Tracker>,
    asks: Mutex<asks::Asks>,
    history: Mutex<history::History>,
    /// The posts the paired devices shared, being looked up or found ([`looks`]).
    looks: Mutex<looks::Looks>,
    /// Each paired device's torrent searches, one at a time with the app, the newest first.
    searches: searches::Lanes,
    /// The devices listening to `/api/events` now (their app is open), and how many streams.
    listening: Mutex<std::collections::HashMap<String, usize>>,
    /// What the devices listening to `/api/events` hear, and whether the list is watched for
    /// them.
    events: tokio::sync::broadcast::Sender<events::Event>,
    list_watch: Mutex<bool>,
    /// Reach from anywhere (crate::reach).
    reach: Mutex<reach::State>,
    /// What this DDM is called on the network, and its mDNS ([`advert`]).
    identity: Mutex<advert::Identity>,
    mdns: Mutex<Mdns>,
}

/// The responder and browser, while the listener runs.
struct Mdns {
    transport: mdm_mdns::Transport,
    running: Option<mdm_mdns::Mdns>,
    /// The other DDMs are looked for (LAN Boost is on).
    looking: bool,
}

#[derive(Default)]
struct State {
    config: Config,
    status: Option<Status>,
    /// The addresses listened on, and their tasks.
    ips: Vec<IpAddr>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    fingerprint: Option<String>,
    /// The authority's certificate (DER), which a phone installs to trust the page.
    ca: Option<Arc<Vec<u8>>>,
    /// The address watch (every local network address: they come and go).
    watch: Option<tokio::task::JoinHandle<()>>,
    /// Counts the restarts: a connection still open from before one is refused.
    generation: u64,
    /// Another service's routes on the same listener (LAN Boost's `/lan/…`): it listens for
    /// them even while the remote control is off.
    guest: Option<axum::Router>,
    /// The listener's TLS, which a stream from anywhere is served with too.
    tls: Option<Arc<rustls::ServerConfig>>,
}

impl Remote {
    /// The remote control of the app whose commands go to `sink`, keeping its files in `dir`;
    /// off until [`Remote::apply`] turns it on.
    pub fn new(
        rt: tokio::runtime::Handle,
        dir: PathBuf,
        sink: mdm_ipc::Sink,
        texts: Texts,
    ) -> Remote {
        let devices = devices::Devices::load(Some(dir.join("devices.json")));
        let sent = sent::Sent::load(Some(dir.join("sent.json")));
        let uploads = uploads::Uploads::load(Some(dir.join("uploads.json")));
        let history = history::History::load(Some(dir.join("received.json")));
        Remote {
            inner: Arc::new(Inner {
                rt,
                dir,
                sink,
                texts,
                state: Mutex::default(),
                restarts: Mutex::default(),
                devices: Mutex::new(devices),
                pairing: Mutex::default(),
                sent: Mutex::new(sent),
                sent_looked: Mutex::default(),
                sent_shown: Mutex::default(),
                uploads: Mutex::new(uploads),
                tracker: Mutex::default(),
                asks: Mutex::default(),
                history: Mutex::new(history),
                looks: Mutex::default(),
                searches: searches::Lanes::default(),
                listening: Mutex::default(),
                events: events::channel(),
                list_watch: Mutex::new(false),
                reach: Mutex::default(),
                identity: Mutex::default(),
                mdns: Mutex::new(Mdns {
                    transport: mdm_mdns::Transport::Multicast,
                    running: None,
                    looking: false,
                }),
            }),
        }
    }

    /// This DDM's id and the computer's name as it says them on the network (LAN Boost's; an
    /// empty name: the system's).
    pub fn set_identity(&self, id: &str, name: &str) {
        let new = advert::Identity {
            id: Some(id.to_owned()).filter(|i| !i.is_empty()),
            name: Some(devices::clean_name(name)).filter(|n| !n.is_empty()),
        };
        {
            let mut i = self.inner.identity.lock().unwrap();
            if *i == new {
                return;
            }
            *i = new;
        }
        Inner::advertise(&self.inner);
    }

    /// Wake the app (it shows what changed now: a pairing's prompt, LAN Boost's).
    pub fn wake(&self) {
        self.inner.sink.wake();
    }

    /// This DDM's id as the network and a pairing's answer give it (`computer`).
    pub fn id(&self) -> Option<String> {
        let st = self.inner.state.lock().unwrap();
        self.inner.own_id(&st)
    }

    /// How mDNS is spoken (tests: on 127.0.0.1 only, to the copies given); the responder starts
    /// again that way.
    pub fn set_mdns(&self, transport: mdm_mdns::Transport) {
        {
            let mut m = self.inner.mdns.lock().unwrap();
            if m.transport == transport {
                return;
            }
            m.transport = transport;
            if let Some(r) = m.running.take() {
                r.stop();
            }
        }
        Inner::advertise(&self.inner);
    }

    /// Look for the other DDMs on the local network (while the listener runs), or stop.
    pub fn set_looking(&self, on: bool) {
        let mut m = self.inner.mdns.lock().unwrap();
        m.looking = on;
        if on && let Some(r) = &m.running {
            r.browse(advert::SERVICE);
        }
    }

    /// Ask the network again now who is there (woken from sleep, a network change).
    pub fn look_now(&self) {
        if let Some(r) = &self.inner.mdns.lock().unwrap().running {
            r.query_now();
        }
    }

    /// The other DDMs heard on the local network (while looking).
    pub fn nearby(&self) -> Vec<advert::Nearby> {
        let own = {
            let st = self.inner.state.lock().unwrap();
            self.inner.own_id(&st).unwrap_or_default()
        };
        let m = self.inner.mdns.lock().unwrap();
        match &m.running {
            Some(r) if m.looking => advert::nearby(r.found(advert::SERVICE), &own),
            _ => Vec::new(),
        }
    }

    /// Where a unicast mDNS listens (tests).
    #[doc(hidden)]
    pub fn mdns_addr(&self) -> Option<SocketAddr> {
        self.inner
            .mdns
            .lock()
            .unwrap()
            .running
            .as_ref()
            .and_then(|r| r.local_addr())
    }

    /// Whether DDM can be found by its name now: None while nothing is said (off, or this
    /// computer only).
    pub fn mdns_status(&self) -> Option<mdm_mdns::Status> {
        self.inner
            .mdns
            .lock()
            .unwrap()
            .running
            .as_ref()
            .map(|r| r.status())
    }

    /// Listen as `config` says (started, stopped or moved when it changed). The system is asked
    /// for its network adapters, the certificate read and the port taken, which can take seconds:
    /// for a thread other than a window's. [`Remote::status`] says how it was until it is done.
    pub fn apply(&self, config: Config) {
        {
            let mut st = self.inner.state.lock().unwrap();
            if st.config == config && st.status.is_some() {
                return;
            }
            st.config = config;
        }
        Inner::restart(&self.inner);
    }

    pub fn status(&self) -> Status {
        self.inner
            .state
            .lock()
            .unwrap()
            .status
            .clone()
            .unwrap_or(Status::Starting)
    }

    /// The page's addresses (`https://192.168.1.20:8463/`) while it listens, the one a phone
    /// most likely reaches first ([`addrs::rank`]).
    pub fn urls(&self) -> Vec<String> {
        match self.status() {
            Status::Listening(mut addrs) => {
                addrs.sort_by_key(|a| addrs::rank(a.ip()));
                addrs.iter().map(|a| addrs::url(a.ip(), a.port())).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The certificate's SHA-256 fingerprint, once it is made.
    pub fn fingerprint(&self) -> Option<String> {
        self.inner.state.lock().unwrap().fingerprint.clone()
    }

    /// DDM's own certificate authority (DER), once it is made: what a paired DDM trusts this
    /// one's certificate by.
    pub fn authority(&self) -> Option<Arc<Vec<u8>>> {
        self.inner.state.lock().unwrap().ca.clone()
    }

    /// The pairing QR code's address for the page at `url` with pairing code `code`:
    /// `…/#pair=CODE&ca=SHA256&node=NODEID`, the authority's SHA-256 (lowercase hex of its DER, as
    /// `/ca.crt` gives it) beside the code, so DDM's phone app trusts this DDM's certificates by it
    /// alone (no warning, nothing installed), and this DDM's iroh NodeId while reach is on, which
    /// the app dials from any network; the page takes the code and leaves the rest.
    pub fn pairing_link(&self, url: &str, code: &str) -> String {
        let mut link = format!("{url}#pair={code}");
        if let Some(ca) = self.authority() {
            link.push_str(&format!("&ca={}", authority_pin(&ca)));
        }
        if let Some(node) = self.node_id() {
            link.push_str(&format!("&node={node}"));
        }
        link
    }

    /// This DDM's iroh NodeId while reach from anywhere runs.
    pub fn node_id(&self) -> Option<String> {
        self.inner
            .reach
            .lock()
            .unwrap()
            .running
            .as_ref()
            .map(|r| r.node_id())
    }

    /// Reach from anywhere: on or off, and how (applied at once while the remote control runs).
    pub fn set_reach(&self, settings: reach::Settings) {
        let on = {
            let st = self.inner.state.lock().unwrap();
            matches!(st.status, Some(Status::Listening(_))) && st.config.on
        };
        {
            let mut r = self.inner.reach.lock().unwrap();
            let same = r.settings.on == settings.on
                && format!("{:?}", r.settings.config) == format!("{:?}", settings.config);
            if same {
                return;
            }
            r.settings = settings;
        }
        // Off, then on as now said.
        reach::apply(&self.inner, false);
        reach::apply(&self.inner, on);
        Inner::advertise(&self.inner);
    }

    /// Where this DDM's node can be dialled now (tests give it to the other side).
    #[doc(hidden)]
    pub fn reach_addr(&self) -> Option<mdm_reach::iroh::EndpointAddr> {
        self.inner
            .reach
            .lock()
            .unwrap()
            .running
            .as_ref()
            .map(|r| r.addr())
    }

    /// Waits (`wait` at most) until reach runs and can be dialled from elsewhere (tests).
    #[doc(hidden)]
    pub async fn reach_online(&self, wait: std::time::Duration) -> bool {
        let end = std::time::Instant::now() + wait;
        loop {
            let node = self.inner.reach.lock().unwrap().running.clone();
            if let Some(n) = node {
                return n
                    .online(end.saturating_duration_since(std::time::Instant::now()))
                    .await;
            }
            if std::time::Instant::now() > end {
                return false;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// Serve `router`'s routes (another service's, under a path of its own: LAN Boost's
    /// `/lan/`) on this listener, checked as the page's requests are (the listener's generation,
    /// the `Host` asked for); None takes them away. The listener runs while the remote control
    /// is on or a guest is there; with the remote control off, only the guest's routes answer.
    /// It takes its time as [`Remote::apply`] does.
    pub fn set_guest(&self, router: Option<axum::Router>) {
        {
            let mut st = self.inner.state.lock().unwrap();
            if st.guest.is_none() && router.is_none() {
                return;
            }
            st.guest = router;
        }
        Inner::restart(&self.inner);
    }

    /// Whether phones and computers' browsers may use the page (the remote control itself is
    /// on, not only a guest's routes).
    pub fn serving_page(&self) -> bool {
        self.inner.state.lock().unwrap().config.on
    }

    pub fn devices(&self) -> Vec<Device> {
        self.inner.devices.lock().unwrap().list()
    }

    /// Unpair device `id`: refused from its next request on.
    pub fn remove(&self, id: &str) {
        self.inner.devices.lock().unwrap().remove(id);
        self.inner.asks.lock().unwrap().drop_device(id);
    }

    /// Show a new pairing code (Pair a device).
    pub fn start_pairing(&self) -> String {
        self.inner.pairing.lock().unwrap().start()
    }

    /// The pairing window closed.
    pub fn stop_pairing(&self) {
        self.inner.pairing.lock().unwrap().stop();
    }

    /// The code shown and its time left; the device it paired, once it has.
    pub fn pairing(&self) -> (Option<(String, Duration)>, Option<String>) {
        let p = self.inner.pairing.lock().unwrap();
        (p.shown(), p.paired())
    }

    /// Offer the file at `path` to the paired devices (Send to phone): it shows on their page,
    /// which saves it, for a day. Refused while no device is paired.
    pub fn offer(&self, path: &std::path::Path) -> Result<String, String> {
        if self.devices().is_empty() {
            return Err("no paired device".into());
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = sent::Looked::at(path, &name, None).map_err(|e| e.to_string())?;
        let id = self.inner.sent.lock().unwrap().add(file, None);
        // The pages see it at their next look at the list.
        self.inner.sink.wake();
        Ok(id)
    }

    /// The files offered now.
    pub fn offers(&self) -> Vec<sent::Offer> {
        self.inner.sent.lock().unwrap().all()
    }

    /// Send the file at `path` to paired device `device` alone (Send to → its name): in its
    /// outbox until it says it has it; it hears at once when it listens (`/api/events`).
    pub fn offer_to(&self, path: &std::path::Path, device: &str) -> Result<String, String> {
        if !self.devices().iter().any(|d| d.id == device) {
            return Err("no such device".into());
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = sent::Looked::at(path, &name, None).map_err(|e| e.to_string())?;
        let id = self.inner.sent.lock().unwrap().add(file, Some(device));
        http::tell_outbox(&self.inner, Some(device));
        self.inner.sink.wake();
        Ok(id)
    }

    /// Send link `url` to paired device `device` (None: every one), for it to download itself.
    pub fn offer_link(&self, url: &str, device: Option<&str>) -> Result<String, String> {
        if self.devices().is_empty() {
            return Err("no paired device".into());
        }
        let name = url
            .split(['?', '#'])
            .next()
            .and_then(|u| u.trim_end_matches('/').rsplit('/').next())
            .filter(|n| !n.is_empty())
            .unwrap_or(url)
            .to_owned();
        let id = self.inner.sent.lock().unwrap().add_link(url, &name, device);
        http::tell_outbox(&self.inner, device);
        Ok(id)
    }

    /// What the app found in a post a paired device shared, or what came of a torrent it sent
    /// (`Command::post_look`, the id in `look.look`): kept for `GET /api/share/{look}`, and told to that device at once
    /// (`event: post`). Nothing when the look-up is unknown (or already said).
    pub fn post_looked(&self, look: mdm_ipc::phone::PostLook) {
        let data = serde_json::to_string(&look).unwrap_or_default();
        let device = self.inner.looks.lock().unwrap().end(look);
        if let Some(d) = device {
            events::send(&self.inner, Some(&d), "post", data);
        }
    }

    /// Each send to each paired device it is for, newest first, and how it is going. The window
    /// asks at every frame, so it never waits for the disk: the files are looked at beside it,
    /// and while the offers are being written down it gets the last answer (it is woken for what
    /// changes).
    pub fn sends(&self) -> Vec<sent::SendView> {
        if self.inner.offers_due() {
            let inner = self.inner.clone();
            self.inner.rt.spawn_blocking(move || {
                if inner.look_at_offers() {
                    inner.sink.wake();
                }
            });
        }
        let ids: Vec<String> = self.devices().into_iter().map(|d| d.id).collect();
        let now = match self.inner.sent.try_lock() {
            Ok(mut s) => Some(s.sends(&ids)),
            Err(_) => None,
        };
        let mut shown = self.inner.sent_shown.lock().unwrap();
        if let Some(now) = now {
            *shown = now;
        }
        shown.clone()
    }

    /// Send `id` again (it failed on the phone, or ran out).
    pub fn send_again(&self, id: &str) {
        self.inner.sent.lock().unwrap().again(id);
        http::tell_outbox(&self.inner, None);
    }

    /// Stop sending `id`.
    pub fn send_remove(&self, id: &str) {
        self.inner.sent.lock().unwrap().remove(id);
        http::tell_outbox(&self.inner, None);
    }

    /// Stop listening (the app quits).
    pub fn stop(&self) {
        {
            let mut st = self.inner.state.lock().unwrap();
            st.config.on = false;
            st.guest = None;
        }
        Inner::restart(&self.inner);
    }
}

impl Inner {
    /// Whether the files offered are due a look ([`Inner::look_at_offers`]): then it is the
    /// caller's to make. Every few seconds is enough: one gone meanwhile is answered "not there"
    /// when it is asked for.
    fn offers_due(&self) -> bool {
        const EVERY: Duration = Duration::from_secs(10);
        let mut at = self.sent_looked.lock().unwrap();
        let due = at.is_none_or(|t| t.elapsed() >= EVERY);
        if due {
            *at = Some(std::time::Instant::now());
        }
        due
    }

    /// Look at the files offered, the offers unlocked meanwhile (a drive can take seconds):
    /// those gone are no longer offered. Whether any was gone.
    fn look_at_offers(&self) -> bool {
        let files = self.sent.lock().unwrap().files();
        let gone: std::collections::HashSet<PathBuf> =
            files.into_iter().filter(|f| !f.is_file()).collect();
        !gone.is_empty() && self.sent.lock().unwrap().gone(&gone)
    }

    /// Stop what listens, then listen again as the config says, and say so on the network. One
    /// at a time: the last one sees the last config.
    fn restart(this: &Arc<Inner>) {
        let _one = this.restarts.lock().unwrap();
        Inner::listen(this);
        let on = {
            let st = this.state.lock().unwrap();
            matches!(st.status, Some(Status::Listening(_))) && st.config.on
        };
        reach::apply(this, on);
        Inner::advertise(this);
    }

    /// How a request reached this computer: over the local network, or from anywhere (`over`:
    /// the NodeId it came over) directly or through a relay.
    fn via(&self, over: Option<&reach::ReachNode>) -> receiving::Via {
        let Some(node) = over else {
            return receiving::Via::Local;
        };
        let relayed = self
            .reach
            .lock()
            .unwrap()
            .running
            .as_ref()
            .and_then(|r| r.relayed(&node.0));
        match relayed {
            Some(false) => receiving::Via::Direct,
            _ => receiving::Via::Relay,
        }
    }

    /// This DDM's id: LAN Boost's once given, else the first half of its authority's pin.
    fn own_id(&self, st: &State) -> Option<String> {
        self.identity
            .lock()
            .unwrap()
            .id
            .clone()
            .or_else(|| st.ca.as_ref().map(|ca| authority_pin(ca)[..32].to_owned()))
    }

    /// Say where the listener is (mDNS), on its local network addresses; stop saying it (a
    /// goodbye) when it stopped or listens on this computer only.
    fn advertise(this: &Arc<Inner>) {
        let identity = this.identity.lock().unwrap().clone();
        let mut m = this.mdns.lock().unwrap();
        let unicast = !matches!(m.transport, mdm_mdns::Transport::Multicast);
        // As it is once the responder is this thread's: the last to say it says the latest.
        let (listening, ca, on, guest) = {
            let st = this.state.lock().unwrap();
            let listening = match &st.status {
                Some(Status::Listening(a)) => a.clone(),
                _ => Vec::new(),
            };
            (listening, st.ca.clone(), st.config.on, st.guest.is_some())
        };
        // Tests speak mDNS on 127.0.0.1; on the network, an address only this computer
        // reaches is never said.
        let addrs: Vec<IpAddr> = listening
            .iter()
            .map(SocketAddr::ip)
            .filter(|ip| unicast || !ip.is_loopback())
            .collect();
        let (Some(port), Some(ca)) = (listening.first().map(SocketAddr::port), ca.as_ref()) else {
            if let Some(r) = m.running.take() {
                r.stop();
            }
            return;
        };
        if addrs.is_empty() {
            if let Some(r) = m.running.take() {
                r.stop();
            }
            return;
        }
        if m.running.is_none() {
            match mdm_mdns::Mdns::start(&this.rt, m.transport.clone()) {
                Ok(r) => {
                    if m.looking {
                        r.browse(advert::SERVICE);
                    }
                    m.running = Some(r);
                }
                Err(e) => {
                    tracing::warn!("remote control: not said on the network (mDNS: {e})");
                    return;
                }
            }
        }
        let pin = authority_pin(ca);
        let id = identity.id.unwrap_or_else(|| pin[..32].to_owned());
        let name = identity.name.unwrap_or_else(advert::system_name);
        if let Some(r) = &m.running {
            r.set_addresses(addrs);
            r.advertise(Some(advert::service(
                &id,
                &name,
                &pin,
                port,
                on,
                guest,
                this.reach
                    .lock()
                    .unwrap()
                    .running
                    .as_ref()
                    .map(|r| r.node_id())
                    .as_deref(),
            )));
        }
    }

    /// Stop what listens, then listen again as the config says ([`Inner::restart`] only).
    fn listen(this: &Arc<Inner>) {
        let config = {
            let mut st = this.state.lock().unwrap();
            for t in st.tasks.drain(..) {
                t.abort();
            }
            if let Some(w) = st.watch.take() {
                w.abort();
            }
            st.ips.clear();
            st.generation += 1;
            if !st.config.on && st.guest.is_none() {
                st.status = Some(Status::Off);
                return;
            }
            st.config.clone()
        };
        let adapters = mdm_engine::net::adapters();
        let ips = addrs::chosen(&config.listen, &adapters);
        // Every local network address: watched, as they come and go (Wi-Fi joined, DHCP).
        if config.listen.trim().is_empty() {
            let weak = Arc::downgrade(this);
            this.state.lock().unwrap().watch = Some(this.rt.spawn(watch(weak)));
        }
        if ips.is_empty() {
            this.state.lock().unwrap().status = Some(Status::NoAddress);
            return;
        }
        // The certificate names the computer, `localhost` and the addresses found the first time.
        let mut names = vec!["localhost".to_owned()];
        names.extend(addrs::host_name());
        names.extend(ips.iter().map(IpAddr::to_string));
        let identity = match certs::identity(&this.dir, &names) {
            Ok(i) => i,
            Err(e) => {
                tracing::warn!("remote control: no certificate: {e}");
                this.state.lock().unwrap().status = Some(Status::Failed(e));
                return;
            }
        };
        let mut bound = Vec::new();
        let mut failure = None;
        for ip in &ips {
            match bind((*ip, config.port).into()) {
                Ok(l) => bound.push(l),
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    failure = Some(Status::PortInUse(config.port));
                }
                Err(e) => {
                    failure.get_or_insert(Status::Failed(e.to_string()));
                }
            }
        }
        let mut st = this.state.lock().unwrap();
        st.fingerprint = Some(identity.fingerprint.clone());
        st.tls = Some(identity.config.clone());
        st.ca = Some(Arc::new(identity.ca.clone()));
        let mut addrs = Vec::new();
        for l in bound {
            let Ok(addr) = l.local_addr() else { continue };
            if l.set_nonblocking(true).is_err() {
                continue;
            }
            let state = http::State::new(this.clone(), config.hosts.clone(), st.generation);
            let tls = identity.config.clone();
            let (page, guest) = (config.on, st.guest.clone());
            let task = this.rt.spawn(async move {
                let Ok(tcp) = tokio::net::TcpListener::from_std(l) else {
                    return;
                };
                let hosts = state.hosts.clone();
                let host_ok: Arc<dyn Fn(&str) -> bool + Send + Sync> =
                    Arc::new(move |h: &str| addrs::host_allowed(h, &hosts));
                let Ok(listener) = tls::Listener::new(tcp, tls, host_ok) else {
                    return;
                };
                let app = http::app(state, page, guest)
                    .into_make_service_with_connect_info::<http::Peer>();
                let _ = axum::serve(listener, app).await;
            });
            st.tasks.push(task);
            addrs.push(addr);
        }
        tracing::info!("remote control: listening on {addrs:?}");
        st.ips = ips;
        st.status = Some(match (addrs.is_empty(), failure) {
            (true, Some(f)) => f,
            (true, None) => Status::NoAddress,
            (false, _) => Status::Listening(addrs),
        });
    }
}

/// A listener at `at`. The one just stopped there (listening again on the same port) may hold
/// it a moment longer: its task ends at its next turn, so a port in use is tried again briefly.
fn bind(at: SocketAddr) -> std::io::Result<std::net::TcpListener> {
    let mut tries = 0;
    loop {
        match std::net::TcpListener::bind(at) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && at.port() != 0 && tries < 15 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

/// Every 10 s: listen again when the local network addresses changed.
async fn watch(weak: Weak<Inner>) {
    loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let Some(this) = weak.upgrade() else { return };
        let ips = tokio::task::spawn_blocking(|| addrs::chosen("", &mdm_engine::net::adapters()))
            .await
            .unwrap_or_default();
        let moved = {
            let mut st = this.state.lock().unwrap();
            let listening = st.config.on || st.guest.is_some();
            let moved = listening && st.config.listen.trim().is_empty() && ips != st.ips;
            if moved {
                // The watch is restarted with the rest: this task ends here.
                st.watch = None;
            }
            moved
        };
        if moved {
            let _ = tokio::task::spawn_blocking(move || Inner::restart(&this)).await;
            return;
        }
    }
}

#[cfg(test)]
mod lib_tests {
    use super::*;

    /// The listener starting (the system slow to say its adapters, the certificate being made)
    /// keeps no one who reads the remote control waiting: the window does, at every frame.
    #[test]
    fn its_state_is_read_while_it_starts() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let dir = tempfile::tempdir().unwrap();
        let remote = Remote::new(
            rt.handle().clone(),
            dir.path().to_owned(),
            mdm_ipc::Sink::new(tx, Arc::new(|| {})),
            Arc::new(|_: &str| PageTexts::default()),
        );
        assert_eq!(remote.status(), Status::Starting, "not started yet");
        // A start that takes its time, held here.
        let slow = remote.inner.restarts.lock().unwrap();
        let starting = std::thread::spawn({
            let remote = remote.clone();
            move || {
                remote.apply(Config {
                    on: true,
                    port: 0,
                    listen: "127.0.0.1".into(),
                    hosts: Vec::new(),
                })
            }
        });
        let (read, done) = std::sync::mpsc::channel();
        std::thread::spawn({
            let remote = remote.clone();
            move || {
                while !remote.serving_page() {
                    std::thread::yield_now();
                }
                let _ = read.send((remote.status(), remote.urls(), remote.id()));
            }
        });
        let seen = done.recv_timeout(Duration::from_secs(10));
        assert_eq!(seen, Ok((Status::Starting, Vec::new(), None)));
        drop(slow);
        starting.join().unwrap();
        assert!(matches!(remote.status(), Status::Listening(_)));
        assert_eq!(remote.urls().len(), 1);
        remote.stop();
        assert_eq!(remote.status(), Status::Off);
    }

    /// What the pairing QR code pins: the SHA-256 of the authority's DER, lowercase hex, as the
    /// phone app computes it from `/ca.crt`.
    #[test]
    fn the_authority_pin_is_its_sha256_in_hex() {
        assert_eq!(
            super::authority_pin(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
