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
    /// Options' "No proxy/socks" while `proxy` is None: HTTP trackers and web seeds are asked
    /// directly, around the system's and the environment's proxy too.
    pub direct: bool,
    /// Protocol encryption (MSE/PE) of the connections to peers, both ways
    /// ([`Torrents::set_encryption`] changes it while the session runs).
    pub encryption: Encryption,
    /// A blocklist DDM converted (`blocklist::convert`, P2P lines): peers in it are refused.
    pub blocklist: Option<PathBuf>,
    /// Tests: no trackers, local peers only, everything on loopback; no DHT unless
    /// `dht_bootstrap` names its nodes.
    pub offline: bool,
    /// The DHT's first nodes (`host:port`); None: librqbit's own (public routers). Tests and test
    /// tools name nodes on loopback.
    pub dht_bootstrap: Option<Vec<String>>,
    /// Tests: UDP trackers on this computer are asked too, while everything else goes as in the
    /// app's own session. Always false in DDM, which asks only those on the internet.
    pub local_udp_trackers: bool,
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
    /// IP_BOUND_IF), that device's index, and whether it has IPv4 only.
    Device {
        name: String,
        index: u32,
        v4_only: bool,
    },
    /// Windows: its address (librqbit's `bind_ip`). Windows sends a packet only through the
    /// adapter that has its source address (strong host model), so a socket bound to it can't
    /// leave another way; when the address is gone, nothing is sent. One family: IPv4 when the
    /// adapter has it (IPv6 peers are then skipped), else IPv6.
    Address(std::net::IpAddr),
}

impl Bind {
    /// How a session is held to `route`'s adapter (#35, #143): None without one chosen; an error
    /// while it isn't connected, or has no address.
    pub fn through(route: &mdm_engine::Route) -> Result<Option<Bind>, mdm_engine::NetError> {
        use mdm_engine::Route;
        match route {
            Route::Any => Ok(None),
            Route::Down { label } => Err(mdm_engine::NetError::Down {
                label: label.clone(),
            }),
            // Windows: its address (strong host model, see mdm_engine::net); IPv4 when it has one.
            #[cfg(windows)]
            Route::Bound(b) => {
                let ip = b.v4.map(std::net::IpAddr::V4);
                ip.or(b.v6.map(std::net::IpAddr::V6))
                    .map(|ip| Some(Bind::Address(ip)))
                    .ok_or_else(|| mdm_engine::NetError::Down {
                        label: b.label.clone(),
                    })
            }
            // Linux and macOS: its device.
            #[cfg(not(windows))]
            Route::Bound(b) => Ok(Some(Bind::Device {
                name: b.name.clone(),
                index: b.index,
                v4_only: b.v6.is_none(),
            })),
        }
    }

    pub(crate) fn v4_only(&self) -> bool {
        match self {
            Bind::Device { v4_only, .. } => *v4_only,
            Bind::Address(ip) => ip.is_ipv4(),
        }
    }

    /// The same hold as the engine's sockets take it, for those DDM opens itself beside the
    /// session (a UDP tracker's scrape).
    pub(crate) fn route(&self) -> mdm_engine::Route {
        use std::net::IpAddr;
        let mut b = mdm_engine::net::Binding::default();
        match self {
            // The device is what holds there: an address only says which families it has.
            Bind::Device {
                name,
                index,
                v4_only,
            } => {
                b.label = name.clone();
                b.name = name.clone();
                b.index = *index;
                b.v4 = Some(Ipv4Addr::UNSPECIFIED);
                b.v6 = (!v4_only).then_some(std::net::Ipv6Addr::UNSPECIFIED);
            }
            Bind::Address(ip) => {
                b.label = ip.to_string();
                match ip {
                    IpAddr::V4(ip) => b.v4 = Some(*ip),
                    IpAddr::V6(ip) => b.v6 = Some(*ip),
                }
            }
        }
        mdm_engine::Route::Bound(Arc::new(b))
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
            direct: false,
            encryption: Encryption::Prefer,
            blocklist: None,
            offline: false,
            dht_bootstrap: None,
            local_udp_trackers: false,
            bind: None,
            archive: None,
            caches: None,
        }
    }
}
