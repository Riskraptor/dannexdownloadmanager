//! Reach from anywhere: once paired, a phone (or another DDM) reaches this DDM on any network
//! (mobile data, another Wi-Fi, behind a carrier's NAT) with nothing to set up, over iroh: QUIC
//! between the two, through a hole punched in each side's NAT when it can, through a relay when it
//! can't. The relays forward encrypted packets only; they can't read them.
//!
//! * This DDM's node: a key made once and kept in the data folder ([`load_key`]); its public half
//!   (the NodeId) is what a paired device dials, given in the pairing QR code, DDM's mDNS records
//!   and the pairing's answer.
//! * The protocol ([`ALPN`] `ddm/remote/1`): each bi-directional stream is one connection to the
//!   remote control's HTTPS (its routes, tokens and certificate authority, TLS inside end to end,
//!   so the pinned authority still holds); the remote control serves it ([`Serve`]).
//! * Paired devices only: a connection from a NodeId no paired device has, or with another
//!   protocol, is closed right after the QUIC handshake, before any stream ([`Allowed`]).
//! * Each connection's path is logged as it changes: direct or relayed, and its round trip.

use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{AfterHandshakeOutcome, Connection, EndpointHooks};
use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey};

pub use iroh;

/// The protocol a paired device speaks to this DDM.
pub const ALPN: &[u8] = b"ddm/remote/1";

/// The QUIC close code for a refused device (HTTP's 403), and its reason.
pub const REFUSED: u32 = 403;
pub const REFUSED_REASON: &[u8] = b"not-paired";

/// Where it relays when no direct path works.
#[derive(Clone, Debug)]
pub enum Relays {
    /// iroh's public relays (number 0's).
    Public,
    /// One relay of the user's (self-hosted), by its URL.
    Own(url::Url),
    /// These (tests: one on 127.0.0.1).
    Map(iroh::RelayMap),
    /// None: direct paths only.
    Off,
}

/// How the node runs.
#[derive(Clone, Debug)]
pub struct Config {
    pub relays: Relays,
    /// Direct paths (UDP sockets): off leaves the relays only (tests).
    pub direct: bool,
    /// Tests: sockets on 127.0.0.1 only (nothing on the network, no firewall question).
    pub loopback: bool,
    /// Its addresses published, and others' looked up, by NodeId alone (number 0's DNS); off in
    /// tests, where each side is given the other's address.
    pub lookup: bool,
    /// How the relays' own certificates are checked (tests: a relay on 127.0.0.1 with one of
    /// its own); None: the usual roots.
    pub relay_tls: Option<iroh::tls::CaTlsConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            relays: Relays::Public,
            direct: true,
            loopback: false,
            lookup: true,
            relay_tls: None,
        }
    }
}

/// Whether the device with this NodeId (lowercase hex, as [`node_id`] writes it) may connect.
pub type Allowed = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// One bi-directional stream of a paired device's connection: what the remote control's HTTPS is
/// served over.
pub type Stream = tokio::io::Join<iroh::endpoint::RecvStream, iroh::endpoint::SendStream>;

/// Serves one stream from the device with this NodeId (the remote control's TLS and HTTP).
pub type Serve =
    Arc<dyn Fn(Stream, String) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// A NodeId as written: lowercase hex of the public key.
pub fn node_id(id: &iroh::EndpointId) -> String {
    id.to_string().to_ascii_lowercase()
}

/// The key kept at `path`, or a new one kept there (readable by the user only). A file that isn't
/// one is replaced (the NodeId changes: devices pair again).
pub fn load_key(path: &Path) -> SecretKey {
    if let Ok(b) = std::fs::read(path)
        && let Ok(bytes) = <[u8; 32]>::try_from(b.as_slice())
    {
        return SecretKey::from_bytes(&bytes);
    }
    let key = SecretKey::generate();
    if let Some(dir) = path.parent() {
        let _ = mdm_ipc::private_dir(dir);
    }
    if let Err(e) = mdm_ipc::private_write(path, &key.to_bytes()) {
        tracing::warn!("reach: its key can't be kept ({e}); a new one at the next start");
    }
    key
}

/// Closes, right after the handshake, a connection that isn't a paired device speaking
/// [`ALPN`] (before any stream, so nothing of the HTTP behind it is reached).
struct Gate(Allowed);

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Gate")
    }
}

impl EndpointHooks for Gate {
    async fn after_handshake<'a>(&'a self, conn: &'a Connection) -> AfterHandshakeOutcome {
        if conn.side().is_client() {
            return AfterHandshakeOutcome::Accept;
        }
        let who = node_id(&conn.remote_id());
        if conn.alpn() == ALPN && (self.0)(&who) {
            return AfterHandshakeOutcome::Accept;
        }
        tracing::info!("reach: a device that isn't paired was refused");
        AfterHandshakeOutcome::Reject {
            error_code: REFUSED.into(),
            reason: REFUSED_REASON.to_vec(),
        }
    }
}

/// The endpoint's builder as `config` says.
fn builder(config: &Config, key: SecretKey) -> Result<iroh::endpoint::Builder, String> {
    use iroh::endpoint::presets;
    let mut b = if config.lookup {
        Endpoint::builder(presets::N0)
    } else {
        Endpoint::builder(presets::Minimal)
    };
    b = b.secret_key(key);
    if let Some(tls) = &config.relay_tls {
        b = b.ca_tls_config(tls.clone());
    }
    b = match &config.relays {
        Relays::Public => b.relay_mode(RelayMode::Default),
        Relays::Own(url) => {
            let url: iroh::RelayUrl = url.clone().into();
            b.relay_mode(RelayMode::Custom(iroh::RelayMap::from(url)))
        }
        Relays::Map(map) => b.relay_mode(RelayMode::Custom(map.clone())),
        Relays::Off => b.relay_mode(RelayMode::Disabled),
    };
    if !config.direct {
        b = b.clear_ip_transports();
    } else if config.loopback {
        b = b
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .map_err(|e| e.to_string())?;
    }
    // Tests: no asking the router for a port either.
    if config.loopback {
        b = b.portmapper_config(iroh::endpoint::PortmapperConfig::Disabled);
    }
    Ok(b)
}

/// This DDM's node, while the remote control listens with reach on.
pub struct Reach {
    endpoint: Endpoint,
    task: tokio::task::JoinHandle<()>,
    /// Each connected device's path now (its NodeId → relayed or not): the remote control
    /// says how a file comes ("directly", "through a relay").
    paths: Paths,
}

/// Each connected device's path now: its NodeId → relayed (true) or direct (false).
type Paths = Arc<std::sync::Mutex<std::collections::HashMap<String, bool>>>;

impl Reach {
    /// Starts the node with `key`, taking the paired devices (`allowed`) and serving their
    /// streams (`serve`).
    pub async fn start(
        key: SecretKey,
        config: Config,
        allowed: Allowed,
        serve: Serve,
    ) -> Result<Reach, String> {
        let endpoint = builder(&config, key)?
            .alpns(vec![ALPN.to_vec()])
            .hooks(Gate(allowed))
            .bind()
            .await
            .map_err(|e| e.to_string())?;
        let ep = endpoint.clone();
        let paths = Paths::default();
        let all = paths.clone();
        let task = tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                let serve = serve.clone();
                let paths = all.clone();
                tokio::spawn(async move {
                    let Ok(accepting) = incoming.accept() else {
                        return;
                    };
                    let Ok(conn) = accepting.await else {
                        return;
                    };
                    connection(conn, serve, paths).await;
                });
            }
        });
        Ok(Reach {
            endpoint,
            task,
            paths,
        })
    }

    /// Whether device `node` (its NodeId) comes through a relay now (false: directly); None
    /// while it isn't connected, or has no path yet.
    pub fn relayed(&self, node: &str) -> Option<bool> {
        self.paths
            .lock()
            .unwrap()
            .get(&node.to_ascii_lowercase())
            .copied()
    }

    /// Its NodeId (lowercase hex).
    pub fn node_id(&self) -> String {
        node_id(&self.endpoint.id())
    }

    /// Where it can be dialled now: its NodeId with its relay and direct addresses (tests give
    /// it to the other side; on the network, the NodeId alone is looked up).
    pub fn addr(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    /// Waits until it has a relay (or direct addresses), `wait` at most: dialable from elsewhere.
    pub async fn online(&self, wait: Duration) -> bool {
        tokio::time::timeout(wait, self.endpoint.online())
            .await
            .is_ok()
    }

    /// Closes the node: every connection ends.
    pub async fn close(self) {
        self.task.abort();
        self.endpoint.close().await;
    }
}

/// A paired device's connection: each bi-directional stream served, its path logged as it
/// changes.
async fn connection(conn: Connection, serve: Serve, paths: Paths) {
    let who = node_id(&conn.remote_id());
    let short: String = who.chars().take(8).collect();
    tracing::info!("reach: device {short}… connected ({})", path_of(&conn));
    let note = {
        let paths = paths.clone();
        let who = who.clone();
        move |conn: &Connection| {
            if let Some(relayed) = relayed_now(conn) {
                paths.lock().unwrap().insert(who.clone(), relayed);
            }
        }
    };
    note(&conn);
    let watch = {
        let conn = conn.clone();
        let short = short.clone();
        tokio::spawn(async move {
            let mut last = String::new();
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if conn.close_reason().is_some() {
                    return;
                }
                note(&conn);
                let now = path_of(&conn);
                let kind = now.split(',').next().unwrap_or_default().to_owned();
                if kind != last {
                    tracing::info!("reach: device {short}… now {now}");
                    last = kind;
                }
            }
        })
    };
    while let Ok((send, recv)) = conn.accept_bi().await {
        let serve = serve.clone();
        let who = who.clone();
        tokio::spawn(async move { serve(tokio::io::join(recv, send), who).await });
    }
    watch.abort();
    paths.lock().unwrap().remove(&who);
    tracing::info!("reach: device {short}… disconnected");
}

/// Whether a connection's path now goes through a relay; None before it has one.
pub fn relayed_now(conn: &Connection) -> Option<bool> {
    conn.paths()
        .iter()
        .find(|p| p.is_selected())
        .map(|p| p.is_relay())
}

/// The path a connection uses now: direct or relayed, and its round trip.
pub fn path_of(conn: &Connection) -> String {
    let paths = conn.paths();
    let Some(p) = paths.iter().find(|p| p.is_selected()) else {
        return "no path yet".into();
    };
    let kind = if p.is_relay() { "relayed" } else { "direct" };
    format!("{kind}, {} ms", p.rtt().as_millis())
}

/// A client's node (a device's; tests and tools): dials paired DDMs by their address.
pub async fn client(key: SecretKey, config: &Config) -> Result<Endpoint, String> {
    builder(config, key)?
        .bind()
        .await
        .map_err(|e| e.to_string())
}

/// Opens a stream to the remote control of the DDM at `addr`, over `client`.
pub async fn open(client: &Endpoint, addr: EndpointAddr) -> Result<(Connection, Stream), String> {
    let conn = client
        .connect(addr, ALPN)
        .await
        .map_err(|e| e.to_string())?;
    let (send, recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
    Ok((conn, tokio::io::join(recv, send)))
}

/// A peer address no network has (RFC 6666's discard prefix), standing for a device reached
/// over iroh where the remote control wants one: never local, never a LAN Boost peer's.
pub fn stand_in_addr() -> SocketAddr {
    SocketAddr::from((std::net::Ipv6Addr::new(0x100, 0, 0, 0, 0, 0, 0, 1), 0))
}
