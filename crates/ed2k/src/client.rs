//! The eD2k client: one per program, shared by every eD2k download. It logs in to one server at a
//! time with DDM's user hash (servers know one client by it: two logins would put each other
//! out), offers the files being downloaded, asks for their sources and hands them to their
//! downloads; it listens for other clients when allowed (an uploader whose queue reached DDM, a
//! client after DDM's parts); and it holds the upload limit and slots for every file it shares.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::limiter::Limiter;
use mdm_engine::{DnsChoice, Route};
use tokio::sync::{Notify, mpsc, watch};
use tokio_util::sync::CancellationToken;

use crate::download::Dl;
use crate::link::ServerAddr;
use crate::view::ServerView;
use crate::{CLIENT_NAME, Md4Hash};

/// The client's settings.
#[derive(Clone, Debug)]
pub struct Config {
    /// DDM's identity on the network (kept in the settings: `new_user_hash` once).
    pub user_hash: Md4Hash,
    /// The name others see.
    pub name: String,
    /// The TCP port told to servers and clients, listened on when `listen`.
    pub port: u16,
    /// Take connections from other clients (else the servers give DDM a "low ID", and only
    /// clients that take connections can be downloaded from).
    pub listen: bool,
    /// The network adapter connections leave by and are taken on; kept for the client's life (a
    /// change makes a new client).
    pub route: Route,
    /// The DNS the servers' names are looked up with.
    pub dns: DnsChoice,
    /// Connections are taken on this address only (tests: this computer's own); None: every one
    /// the route has.
    pub listen_on: Option<IpAddr>,
    /// The servers, tried in order.
    pub servers: Vec<ServerAddr>,
    /// Bytes/s for every upload together; 0: nothing is shared (and no file is offered).
    pub upload_limit: u64,
    /// Clients asked at once for one download.
    pub max_peers: usize,
    pub timings: Timings,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            user_hash: [0; 16],
            name: CLIENT_NAME.into(),
            port: 4662,
            listen: false,
            route: Route::Any,
            dns: DnsChoice::default(),
            listen_on: None,
            servers: Vec::new(),
            upload_limit: 32 * 1024,
            max_peers: 8,
            timings: Timings::default(),
        }
    }
}

/// How long the client waits for things, and how often it asks again (tests shorten them).
#[derive(Clone, Debug)]
pub struct Timings {
    /// A TCP connection (a server's, a client's).
    pub connect: Duration,
    /// A server's answer to the login, a client's to a hello or a question.
    pub answer: Duration,
    /// A server asked again for a file's sources (servers refuse clients that ask too often).
    pub sources_again: Duration,
    /// A source DDM waits in the queue of asked again (clients drop those asking too often).
    pub reask: Duration,
    /// A source that couldn't be reached tried again.
    pub retry_source: Duration,
    /// Another round of the server list after none answered.
    pub server_retry: Duration,
    /// A transfer with nothing coming for this long is given up (the block asked of another).
    pub stalled: Duration,
}

impl Default for Timings {
    fn default() -> Timings {
        Timings {
            connect: Duration::from_secs(15),
            answer: Duration::from_secs(30),
            sources_again: Duration::from_secs(20 * 60),
            reask: Duration::from_secs(24 * 60),
            retry_source: Duration::from_secs(10 * 60),
            server_retry: Duration::from_secs(60),
            stalled: Duration::from_secs(90),
        }
    }
}

/// Asked of the server session.
#[derive(Debug)]
pub(crate) enum ToServer {
    /// Ask for this file's sources now (a download that just started).
    Sources(Md4Hash),
    /// Offer the files again (a download started or ended).
    Offer,
    /// Ask a low-ID client to connect to DDM.
    Callback(u32),
}

pub(crate) struct Inner {
    pub cfg: Mutex<Config>,
    pub rt: tokio::runtime::Handle,
    pub downloads: Mutex<HashMap<Md4Hash, Arc<Dl>>>,
    pub server: Mutex<Option<ServerView>>,
    /// The client ID the server gave (0: not logged in).
    pub id: AtomicU32,
    /// The server logged in to, for a hello's last fields (0 when none).
    pub server_ip: AtomicU32,
    pub server_port: AtomicU16,
    /// The port really listened on (the setting's, or the next free one).
    pub port: AtomicU16,
    /// The listener has its port (or found none): the login can tell servers the port.
    pub listened: watch::Sender<bool>,
    pub to_server: mpsc::UnboundedSender<ToServer>,
    pub from_app: Mutex<Option<mpsc::UnboundedReceiver<ToServer>>>,
    /// Wakes the server session: a download began, the servers changed.
    pub wake: Notify,
    pub upload: Arc<Limiter>,
    /// Upload slots taken.
    pub slots: AtomicUsize,
    /// Upload slots asked for and not given, for their queue rank.
    pub waiting: AtomicUsize,
    pub stop: CancellationToken,
    next: AtomicU64,
}

impl Inner {
    pub fn cfg(&self) -> Config {
        self.cfg.lock().unwrap().clone()
    }

    pub fn timings(&self) -> Timings {
        self.cfg.lock().unwrap().timings.clone()
    }

    pub fn next_id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn download(&self, hash: &Md4Hash) -> Option<Arc<Dl>> {
        self.downloads.lock().unwrap().get(hash).cloned()
    }

    pub fn all_downloads(&self) -> Vec<Arc<Dl>> {
        self.downloads.lock().unwrap().values().cloned().collect()
    }

    /// Whether DDM may upload at all (an upload limit set).
    pub fn sharing(&self) -> bool {
        self.cfg.lock().unwrap().upload_limit > 0
    }

    /// The most uploads at once: one per 10 KB/s of the limit, between 1 and 4.
    pub fn max_slots(&self) -> usize {
        let limit = self.cfg.lock().unwrap().upload_limit;
        ((limit / (10 * 1024)) as usize).clamp(1, 4)
    }

    /// Whether DDM is reachable (logged in with a high ID).
    pub fn high_id(&self) -> bool {
        self.id.load(Ordering::Relaxed) >= crate::opcodes::LOW_ID_LIMIT
    }

    /// Says `text` in every running download's log.
    pub fn tell_all(&self, text: &str) {
        for dl in self.all_downloads() {
            dl.event(text.to_owned());
        }
    }
}

/// The eD2k client.
#[derive(Clone)]
pub struct Client {
    pub(crate) inner: Arc<Inner>,
}

impl Client {
    /// A client on `rt`; nothing connects until a download starts, and it listens (when its
    /// settings say so) from then on.
    pub fn new(cfg: Config, rt: tokio::runtime::Handle) -> Client {
        let (tx, rx) = mpsc::unbounded_channel();
        let upload = Arc::new(Limiter::new(Some(cfg.upload_limit.max(1))));
        let port = cfg.port;
        let inner = Arc::new(Inner {
            cfg: Mutex::new(cfg),
            rt,
            downloads: Mutex::new(HashMap::new()),
            server: Mutex::new(None),
            id: AtomicU32::new(0),
            server_ip: AtomicU32::new(0),
            server_port: AtomicU16::new(0),
            port: AtomicU16::new(port),
            listened: watch::channel(false).0,
            to_server: tx,
            from_app: Mutex::new(Some(rx)),
            wake: Notify::new(),
            upload,
            slots: AtomicUsize::new(0),
            waiting: AtomicUsize::new(0),
            stop: CancellationToken::new(),
            next: AtomicU64::new(0),
        });
        Client { inner }
    }

    /// Starts the server session and the listener, once.
    pub(crate) fn ensure_running(&self) {
        let Some(rx) = self.inner.from_app.lock().unwrap().take() else {
            return;
        };
        let inner = self.inner.clone();
        self.inner.rt.spawn(crate::server::run(inner, rx));
        if self.inner.cfg.lock().unwrap().listen {
            let inner = self.inner.clone();
            self.inner.rt.spawn(crate::peer::listen(inner));
        }
    }

    /// New servers to try (the current one is kept while it is still among them).
    pub fn set_servers(&self, servers: Vec<ServerAddr>) {
        self.inner.cfg.lock().unwrap().servers = servers;
        self.inner.wake.notify_one();
    }

    /// The limit for every upload together, bytes/s (0: nothing shared).
    pub fn set_upload_limit(&self, bps: u64) {
        self.inner.cfg.lock().unwrap().upload_limit = bps;
        self.inner.upload.set(Some(bps.max(1)));
        let _ = self.inner.to_server.send(ToServer::Offer);
    }

    /// The server logged in to (or being tried).
    pub fn server(&self) -> Option<ServerView> {
        self.inner.server.lock().unwrap().clone()
    }

    /// The port DDM listens on (when it does).
    pub fn port(&self) -> u16 {
        self.inner.port.load(Ordering::Relaxed)
    }

    /// The network adapter this client was made for.
    pub fn route(&self) -> Route {
        self.inner.cfg.lock().unwrap().route.clone()
    }

    /// It was shut down: no connection of its is left.
    pub fn ended(&self) -> bool {
        self.inner.stop.is_cancelled()
    }

    /// How many eD2k downloads run.
    pub fn running(&self) -> usize {
        self.inner.downloads.lock().unwrap().len()
    }

    /// Ends every connection; downloads stop where they are (their state saved).
    pub fn shutdown(&self) {
        for dl in self.inner.all_downloads() {
            dl.stop();
        }
        self.inner.stop.cancel();
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}
