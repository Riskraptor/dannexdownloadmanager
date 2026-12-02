//! The crawler's own DHT client (BEP 5), read-only (BEP 43): it asks nodes for samples of the
//! torrents they track (BEP 51) and for a torrent's peers, and answers no one. librqbit's DHT
//! (which DDM's torrents use) can't ask for samples, and a crawler's thousands of short-lived
//! nodes don't belong in a torrent session's routing table.
//!
//! * [`rpc`]: the socket, queries and their answers.
//! * [`table`]: the nodes known, which to sample next, the closest to a hash.
//! * [`walk`]: the walk that samples node after node.
//! * [`lookup`]: a torrent's peers and swarm size (BEP 33).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::net::{SocketAddr, SocketAddrV4, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
pub mod table;
pub mod walk;

pub use lookup::{Peers, get_peers};
pub use rpc::{QueryError, Rpc};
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
    bootstrap: Vec<String>,
}

impl Dht {
    pub fn new(rpc: Arc<Rpc>, table: Table, bootstrap: Vec<String>) -> Dht {
        Dht {
            rpc,
            table: Arc::new(Mutex::new(table)),
            bootstrap,
        }
    }

    pub fn nodes(&self) -> usize {
        self.table.lock().unwrap().len()
    }

    /// Asks the routers (and a few saved nodes) for nodes until the table has some: the
    /// routers' names are resolved here, on a blocking thread.
    pub async fn bootstrap(&self) -> usize {
        let names = self.bootstrap.clone();
        let local = self.rpc.local();
        let routers: Vec<SocketAddrV4> = tokio::task::spawn_blocking(move || {
            names
                .iter()
                .filter_map(|n| n.to_socket_addrs().ok())
                .flatten()
                .filter_map(krpc::v4)
                .filter(|a| local || krpc::routable(a, false))
                .collect()
        })
        .await
        .unwrap_or_default();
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
