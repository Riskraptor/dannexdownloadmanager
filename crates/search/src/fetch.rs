//! One torrent's metadata from the DHT: its peers looked up (first at the node that sampled it,
//! one question; else the usual lookup), then asked a few at a time until one gives it.

use std::net::{SocketAddr, SocketAddrV4};
use std::sync::Arc;

use crate::budget::Budget;
use crate::dht::{self, Dht, Peers};
use crate::id::Id;
use crate::stats::Counters;
use crate::wire::{self, Got, Want};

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
    let mut peers = match from {
        Some(f) => dht::get_peers(dht, hash, Some(f), 1, true).await,
        None => Peers::default(),
    };
    if !peers.peers.is_empty() {
        Counters::add(&counters.peers_from_sampler, 1);
    }
    if peers.peers.is_empty() && lookup > 0 {
        let more = dht::get_peers(dht, hash, None, lookup, true).await;
        peers = Peers {
            queries: peers.queries + more.queries,
            ..more
        };
    }
    let got = from_peers(&peers.peers, hash, want, budget, counters).await;
    Fetched { got, peers }
}

/// The metadata from the first of `peers` that gives it, `AT_ONCE` asked together.
pub async fn from_peers(
    peers: &[SocketAddrV4],
    hash: Id,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
) -> Option<Got> {
    let mut queue = peers.iter().take(MAX_PEERS).copied();
    let mut running = tokio::task::JoinSet::new();
    // Peers connect together; one at a time receives the metadata.
    let turn = Arc::new(tokio::sync::Semaphore::new(1));
    loop {
        while running.len() < AT_ONCE {
            let Some(p) = queue.next() else { break };
            let (budget, counters, turn) = (budget.clone(), counters.clone(), turn.clone());
            running.spawn(async move {
                let at = SocketAddr::V4(p);
                wire::fetch_in_turn(at, hash, want, &budget, &counters, Some(turn)).await
            });
        }
        match running.join_next().await {
            Some(Ok(Ok(got))) => {
                running.abort_all();
                Counters::add(&counters.fetched, 1);
                Counters::add(&counters.metadata_whole, got.metadata_size as u64);
                if got.verified {
                    Counters::add(&counters.verified, 1);
                }
                return Some(got);
            }
            Some(_) => continue,
            None => return None,
        }
    }
}
