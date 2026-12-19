//! One torrent's metadata from the DHT: a peer that announced it to us asked first (no question
//! to any node), then its peers looked up (first at the node that sampled it, one question; else
//! the usual lookup), then asked a few at a time until one gives it. Peers that couldn't be
//! reached are remembered for a while ([`PeerMemory`]) and not asked again meanwhile.

use std::collections::HashMap;
use std::net::{SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_engine::Route;
use tokio::time::Instant;

use crate::budget::Budget;
use crate::dht::{self, Dht, Peers};
use crate::id::Id;
use crate::stats::Counters;
use crate::wire::{self, Got, Want, WireError};

/// Peers asked for one torrent's metadata at most, and at once.
const MAX_PEERS: usize = 12;
const AT_ONCE: usize = 3;

/// The questions a full lookup may cost when the node that sampled it gave no peers.
pub const LOOKUP_QUERIES: u32 = 16;

/// What getting a torrent's metadata found.
#[derive(Debug)]
pub struct Fetched {
    pub got: Option<Got>,
    pub peers: Peers,
}

/// Peers that couldn't be reached lately (no connection): skipped for [`PeerMemory::FOR`], so a
/// peer gone or behind a firewall isn't tried for torrent after torrent.
#[derive(Default)]
pub struct PeerMemory {
    gone: Mutex<HashMap<SocketAddrV4, Instant>>,
}

impl PeerMemory {
    pub const FOR: Duration = Duration::from_secs(30 * 60);
    const MAX: usize = 50_000;

    pub fn usable(&self, p: &SocketAddrV4) -> bool {
        self.gone
            .lock()
            .unwrap()
            .get(p)
            .is_none_or(|at| at.elapsed() >= Self::FOR)
    }

    fn failed(&self, p: SocketAddrV4) {
        let mut g = self.gone.lock().unwrap();
        if g.len() >= Self::MAX {
            g.retain(|_, at| at.elapsed() < Self::FOR);
            if g.len() >= Self::MAX {
                g.clear();
            }
        }
        g.insert(p, Instant::now());
    }

    pub fn len(&self) -> usize {
        self.gone.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `from`: the node that sampled it (it tracks the torrent), when there is one. `lookup`: the
/// questions a lookup toward the hash may cost when that node gave no peers (0: none).
pub async fn metadata(
    dht: &Dht,
    hash: Id,
    from: Option<SocketAddrV4>,
    lookup: u32,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
) -> Fetched {
    metadata_from(dht, hash, from, None, lookup, want, budget, counters, None).await
}

/// [`metadata`], with a peer that announced it (`peer`, asked first) and the peers that
/// couldn't be reached lately (`memory`). It ends with the DHT (stopped, or started again
/// through another network): no peer is asked on after it.
#[allow(clippy::too_many_arguments)]
pub async fn metadata_from(
    dht: &Dht,
    hash: Id,
    from: Option<SocketAddrV4>,
    peer: Option<SocketAddrV4>,
    lookup: u32,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
    memory: Option<&Arc<PeerMemory>>,
) -> Fetched {
    tokio::select! {
        f = ask(dht, hash, from, peer, lookup, want, budget, counters, memory) => f,
        _ = dht.rpc.stopped() => Fetched {
            got: None,
            peers: Peers::default(),
        },
    }
}

#[allow(clippy::too_many_arguments)]
async fn ask(
    dht: &Dht,
    hash: Id,
    from: Option<SocketAddrV4>,
    peer: Option<SocketAddrV4>,
    lookup: u32,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
    memory: Option<&Arc<PeerMemory>>,
) -> Fetched {
    let usable = |p: &SocketAddrV4| memory.is_none_or(|m| m.usable(p));
    let route = dht.rpc.route();
    if let Some(p) = peer.filter(usable) {
        let got = from_peers_with(route, &[p], hash, want, budget, counters, memory).await;
        if got.is_some() {
            Counters::add(&counters.peers_from_announce, 1);
            let peers = Peers {
                peers: vec![p],
                ..Peers::default()
            };
            return Fetched { got, peers };
        }
    }
    let mut peers = match from {
        Some(f) => dht::get_peers(dht, hash, Some(f), 1, true).await,
        None => Peers::default(),
    };
    if !peers.peers.is_empty() {
        Counters::add(&counters.peers_from_sampler, 1);
    }
    // The node that tracks it says its swarm is empty (BEP 33): a lookup of a dozen questions
    // would find no one either.
    let dead = peers.seeds == Some(0) && peers.leechers == Some(0);
    if dead {
        Counters::add(&counters.dead_skipped, 1);
    }
    if peers.peers.is_empty() && lookup > 0 && !dead {
        let more = dht::get_peers(dht, hash, None, lookup, true).await;
        peers = Peers {
            queries: peers.queries + more.queries,
            ..more
        };
    }
    let mut ask: Vec<SocketAddrV4> = peers.peers.iter().copied().filter(usable).collect();
    ask.retain(|p| Some(*p) != peer);
    let got = from_peers_with(route, &ask, hash, want, budget, counters, memory).await;
    Fetched { got, peers }
}

/// The metadata from the first of `peers` that gives it, `AT_ONCE` asked together.
pub async fn from_peers(
    route: &Route,
    peers: &[SocketAddrV4],
    hash: Id,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
) -> Option<Got> {
    from_peers_with(route, peers, hash, want, budget, counters, None).await
}

async fn from_peers_with(
    route: &Route,
    peers: &[SocketAddrV4],
    hash: Id,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
    memory: Option<&Arc<PeerMemory>>,
) -> Option<Got> {
    let mut queue = peers.iter().take(MAX_PEERS).copied();
    let mut running = tokio::task::JoinSet::new();
    // Peers connect together; one at a time receives the metadata.
    let turn = Arc::new(tokio::sync::Semaphore::new(1));
    loop {
        while running.len() < AT_ONCE {
            let Some(p) = queue.next() else { break };
            let (budget, counters, turn) = (budget.clone(), counters.clone(), turn.clone());
            let route = route.clone();
            running.spawn(async move {
                let at = SocketAddr::V4(p);
                let turn = Some(turn);
                let r = wire::fetch_in_turn(&route, at, hash, want, &budget, &counters, turn).await;
                (p, r)
            });
        }
        match running.join_next().await {
            Some(Ok((_, Ok(got)))) => {
                running.abort_all();
                Counters::add(&counters.fetched, 1);
                Counters::add(&counters.metadata_whole, got.metadata_size as u64);
                if got.verified {
                    Counters::add(&counters.verified, 1);
                }
                return Some(got);
            }
            Some(Ok((p, Err(WireError::Connect)))) => {
                if let Some(m) = memory {
                    m.failed(p);
                }
            }
            Some(_) => continue,
            None => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_peer_that_couldnt_be_reached_is_skipped_for_a_while() {
        let m = PeerMemory::default();
        let p: SocketAddrV4 = "8.8.8.8:1".parse().unwrap();
        assert!(m.usable(&p));
        m.failed(p);
        assert!(!m.usable(&p));
        tokio::time::advance(PeerMemory::FOR).await;
        assert!(m.usable(&p));
    }
}
