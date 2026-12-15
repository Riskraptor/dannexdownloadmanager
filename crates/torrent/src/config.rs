//! How the session runs: Torrent settings' network choices, and the adapter it is held to.

use crate::*;

/// How the session runs (#40: each of these is the person's to choose, Torrent settings).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Where librqbit keeps its resume data and DHT nodes (in our data folder, portable-aware).
    pub state_dir: PathBuf,
    /// Accept connections from peers (better speed; Windows may ask about the firewall once).
    pub listen: bool,
    /// Ask the router (UPnP) to forward the listening port.
    pub upnp: bool,
    /// The port to listen on; None: one picked at each start.
    pub port: Option<u16>,
    /// uTP (BEP 29) besides TCP: peers reached and accepted over UDP on the same port, as most
    /// of the swarm's clients prefer (it yields to the rest of the network's traffic). It needs
    /// the session listening: librqbit's uTP connections go out from the listener's socket.
    pub utp: bool,
    /// Connect to peers over TCP. Tests turn it off to prove a transfer over uTP alone; people
    /// have no switch for it.
    pub tcp: bool,
    /// The address to listen on; None: every address of the computer (IPv4 and IPv6), as
    /// BitTorrent clients do. Tests and test tools set 127.0.0.1: a listener on every address
    /// makes Windows Firewall ask about each new program (each new test build is one).
    pub listen_ip: Option<std::net::IpAddr>,
    /// The DHT: finding peers without trackers.
    pub dht: bool,
    /// Local peer discovery (LSD): it tells the local network which torrents this computer has.
    pub lsd: bool,
    /// A `socks5://` (or `socks5h://`) proxy for peers and HTTP trackers. librqbit sends DHT,
    /// LSD, UDP trackers, UPnP and incoming connections around it, so with a proxy those are off
    /// and UDP trackers dropped (`trackers`).
    pub proxy: Option<String>,
    /// A blocklist DDM converted (`blocklist::convert`, P2P lines): peers in it are refused.
    pub blocklist: Option<PathBuf>,
    /// Tests: no trackers, local peers only, everything on loopback; no DHT unless
    /// `dht_bootstrap` names its nodes.
    pub offline: bool,
    /// The DHT's first nodes (`host:port`); None: librqbit's own (public routers). Tests and test
    /// tools name nodes on loopback.
    pub dht_bootstrap: Option<Vec<String>>,
    /// Options → Proxy / Socks → Network adapter (#35, #143): what holds every socket of the
    /// session to the adapter. UPnP and local peer discovery are off then: they speak to the
    /// local network, not through the adapter.
    pub bind: Option<Bind>,
    /// The Internet Archive's address (`archive`): its items get its web seed and trackers.
    /// None: archive.org; tests name a server on this computer.
    pub archive: Option<url::Url>,
    /// The torrent cache websites asked for a magnet's file list (`cache`), `{HASH}` where the
    /// info hash goes; None: DDM's ([`crate::cache::CACHES`]); tests name a server on this
    /// computer. Asked only while Torrent settings say so (`Torrents::set_cache`, off at start).
    pub caches: Option<Vec<String>>,
}

/// How a session is held to the chosen network adapter (`Config::bind`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bind {
    /// Linux and macOS: its device (librqbit's `bind_device_name`: SO_BINDTODEVICE,
    /// IP_BOUND_IF), and whether it has IPv4 only.
    Device { name: String, v4_only: bool },
    /// Windows: its address (librqbit's `bind_ip`). Windows sends a packet only through the
    /// adapter that has its source address (strong host model), so a socket bound to it can't
    /// leave another way; when the address is gone, nothing is sent. One family: IPv4 when the
    /// adapter has it (IPv6 peers are then skipped), else IPv6.
    Address(std::net::IpAddr),
}

impl Bind {
    pub(crate) fn v4_only(&self) -> bool {
        match self {
            Bind::Device { v4_only, .. } => *v4_only,
            Bind::Address(ip) => ip.is_ipv4(),
        }
    }
}

impl Config {
    /// Everything on, as BitTorrent clients usually are; no proxy, no blocklist.
    pub fn new(state_dir: PathBuf) -> Config {
        Config {
            state_dir,
            listen: true,
            upnp: true,
            port: None,
            utp: true,
            tcp: true,
            listen_ip: None,
            dht: true,
            lsd: true,
            proxy: None,
            blocklist: None,
            offline: false,
            dht_bootstrap: None,
            bind: None,
            archive: None,
            caches: None,
        }
    }
}
