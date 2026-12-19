//! The crawler's own DHT node (BEP 5): it asks nodes for samples of the torrents they track
//! (BEP 51) and for a torrent's peers; while the crawl runs it also answers other nodes as any
//! BitTorrent client's node does (`serve`), so the DHT's own traffic passes by it and the
//! torrents nodes ask for and announce are heard. A lookup alone (a magnet link typed) asks
//! read-only (BEP 43). librqbit's DHT (which DDM's torrents use) can't ask for samples, and a
//! crawler's thousands of short-lived nodes don't belong in a torrent session's routing table.
//!
//! * [`rpc`]: the socket, queries and their answers.
//! * [`table`]: the nodes known, which to sample next, the closest to a hash.
//! * [`walk`]: the walk that samples node after node.
//! * [`lookup`]: a torrent's peers and swarm size (BEP 33).
//! * [`serve`]: other nodes' queries answered, the torrents they name heard.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::net::{SocketAddr, SocketAddrV4};
use std::path::Path;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::{DnsChoice, Route};
use tokio::net::UdpSocket;
use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::budget::Budget;
use crate::id::Id;
use crate::krpc::{self, Incoming, Node, Query, Reply};
use crate::stats::Counters;

pub mod lookup;
pub mod rpc;
pub mod serve;
pub mod table;
pub mod walk;

pub use lookup::{Peers, get_peers};
pub use rpc::{QueryError, Rpc};
pub use serve::{Heard, Server};
pub use table::Table;

/// The public routers BitTorrent clients start from (the same ones as DDM's torrents,
/// `mdm_torrent::DHT_BOOTSTRAP`): any one that answers is enough.
pub const BOOTSTRAP: &[&str] = &[
    "dht.libtorrent.org:25401",
    "dht.transmissionbt.com:6881",
    "router.bittorrent.com:6881",
    "router.utorrent.com:6881",
];

/// The DHT the crawler and the searches use: its socket and the nodes it knows.
pub struct Dht {
    pub rpc: Arc<Rpc>,
    pub table: Arc<Mutex<Table>>,
    /// The answers to other nodes, and the torrents heard in their queries.
    pub server: Arc<Server>,
    bootstrap: Vec<String>,
    /// How the routers' names are looked up.
    dns: DnsChoice,
}

/// Our node as kept between runs (`node.json`): its id and its port, so the nodes that keep it
/// in their tables find it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Myself {
    pub id: Id,
    pub port: u16,
}

impl Dht {
    pub fn new(rpc: Arc<Rpc>, table: Table, bootstrap: Vec<String>) -> Dht {
        Dht {
            server: Arc::new(Server::new(rpc.me())),
            rpc,
            table: Arc::new(Mutex::new(table)),
            bootstrap,
            dns: DnsChoice::default(),
        }
    }

    /// The routers' names looked up with `dns` (else the system's).
    pub fn with_dns(mut self, dns: DnsChoice) -> Dht {
        self.dns = dns;
        self
    }

    /// Answers other nodes from now on (the crawl runs), or no longer (read-only again).
    pub fn serve(&self, on: bool) {
        self.rpc
            .serve(on.then(|| (self.server.clone(), self.table.clone())));
    }

    /// Our node, for [`Dht::load_myself`] at the next start.
    pub fn save_myself(&self, path: &Path) {
        let port = self.rpc.local_addr().map_or(0, |a| a.port());
        let json = serde_json::json!({ "id": self.rpc.me().hex(), "port": port });
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    pub fn load_myself(path: &Path) -> Option<Myself> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        Some(Myself {
            id: Id::from_hex(v.get("id")?.as_str()?)?,
            port: u16::try_from(v.get("port")?.as_u64()?).ok()?,
        })
    }

    pub fn nodes(&self) -> usize {
        self.table.lock().unwrap().len()
    }

    /// Asks the routers (and a few saved nodes) for nodes until the table has some.
    pub async fn bootstrap(&self) -> usize {
        let routers = tokio::select! {
            r = self.routers() => r,
            _ = self.rpc.stopped() => return self.nodes(),
        };
        let saved: Vec<SocketAddrV4> = {
            let t = self.table.lock().unwrap();
            t.some(16).into_iter().map(|n| n.addr).collect()
        };
        let mut asks = tokio::task::JoinSet::new();
        for addr in routers.into_iter().chain(saved) {
            let rpc = self.rpc.clone();
            asks.spawn(async move {
                let r = rpc.query(addr, Query::FindNode(Id::random())).await;
                (addr, r)
            });
        }
        while let Some(Ok((addr, r))) = asks.join_next().await {
            let mut t = self.table.lock().unwrap();
            match r {
                Ok(reply) => {
                    t.answered(addr, reply.id);
                    for n in reply.nodes {
                        t.add(n);
                    }
                }
                Err(_) => t.failed(addr),
            }
        }
        self.nodes()
    }

    /// The routers' addresses: their names looked up together, through the DHT's own network.
    async fn routers(&self) -> Vec<SocketAddrV4> {
        let local = self.rpc.local();
        let mut asks = tokio::task::JoinSet::new();
        for name in &self.bootstrap {
            let Some((host, port)) = name.rsplit_once(':') else {
                continue;
            };
            let Ok(port) = port.parse::<u16>() else {
                continue;
            };
            let (host, dns, route) = (host.to_owned(), self.dns.clone(), self.rpc.route().clone());
            asks.spawn(async move {
                let ips = mdm_engine::dns::lookup(&dns, &host, port, &[], &route).await;
                let ips = ips.unwrap_or_default().into_iter();
                ips.map(|ip| SocketAddr::new(ip, port)).collect::<Vec<_>>()
            });
        }
        let mut out = Vec::new();
        while let Some(found) = asks.join_next().await {
            let found = found.unwrap_or_default().into_iter().filter_map(krpc::v4);
            out.extend(found.filter(|a| local || krpc::routable(a, false)));
        }
        out
    }

    /// The nodes worth keeping for the next start (`nodes.json`).
    pub fn save(&self, path: &Path) {
        let nodes = self.table.lock().unwrap().answered_nodes(500);
        let list: Vec<(String, String)> = nodes
            .iter()
            .map(|n| (n.id.hex(), n.addr.to_string()))
            .collect();
        if let Ok(json) = serde_json::to_vec(&list) {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    /// Nodes saved by [`Dht::save`]; none when the file is missing or unreadable.
    pub fn load(path: &Path, local: bool) -> Vec<Node> {
        let Ok(bytes) = std::fs::read(path) else {
            return Vec::new();
        };
        let list: Vec<(String, String)> = serde_json::from_slice(&bytes).unwrap_or_default();
        list.into_iter()
            .filter_map(|(id, addr)| {
                Some(Node {
                    id: Id::from_hex(&id)?,
                    addr: addr.parse().ok()?,
                })
            })
            .filter(|n| krpc::routable(&n.addr, local))
            .collect()
    }
}
