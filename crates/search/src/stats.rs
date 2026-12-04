//! What the crawler did, counted as it goes: what the Search view's status line and DDM's log
//! say, and what the measurements were made of.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Default)]
pub struct Counters {
    pub udp_out: AtomicU64,
    pub udp_in: AtomicU64,
    pub tcp_out: AtomicU64,
    pub tcp_in: AtomicU64,
    pub queries: AtomicU64,
    pub replies: AtomicU64,
    pub timeouts: AtomicU64,
    /// Nodes that answered `sample_infohashes` with samples, and those that don't know it.
    pub sampling_nodes: AtomicU64,
    pub non_sampling_nodes: AtomicU64,
    /// Info hashes sampled (repeats included) and new ones (not seen before).
    pub samples: AtomicU64,
    pub new_hashes: AtomicU64,
    /// Torrents whose peers were looked up, and those that had some.
    pub lookups: AtomicU64,
    pub with_peers: AtomicU64,
    /// Peers asked for metadata, those that connected, and the torrents' metadata got.
    pub peers_tried: AtomicU64,
    pub peers_connected: AtomicU64,
    /// Why connected peers gave nothing: not this torrent or no extensions, no metadata
    /// offered, out of time, anything else (a refusal, a cut connection, bad data).
    pub peer_handshake_failed: AtomicU64,
    pub peer_no_metadata: AtomicU64,
    pub peer_timeout: AtomicU64,
    pub peer_other: AtomicU64,
    /// Lookups the sampling node's own answer was enough for.
    pub peers_from_sampler: AtomicU64,
    pub fetched: AtomicU64,
    /// Of those, read whole and checked against the info hash.
    pub verified: AtomicU64,
    /// Metadata bytes received, and the whole metadata's size of the torrents got (what
    /// reading only the names saved).
    pub metadata_bytes: AtomicU64,
    pub metadata_whole: AtomicU64,
    pub indexed: AtomicU64,
    /// Other nodes' queries answered, and those left unanswered (the share or the second
    /// full); the `get_peers` and `announce_peer` among them (torrents heard of as they pass).
    pub answered: AtomicU64,
    pub not_answered: AtomicU64,
    pub heard_get_peers: AtomicU64,
    pub heard_announces: AtomicU64,
    /// Fetches given up (no peer gave the metadata), and those tried again later.
    pub fetch_failed: AtomicU64,
    pub retried: AtomicU64,
    /// Metadata got from a peer that announced the torrent to us (no DHT question asked).
    pub peers_from_announce: AtomicU64,
    /// Lookups not made: the node that tracks the torrent said its swarm is empty.
    pub dead_skipped: AtomicU64,
}

/// The counters at one moment (`Counters::snapshot`), serializable for the measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub answered: u64,
    pub not_answered: u64,
    pub heard_get_peers: u64,
    pub heard_announces: u64,
    pub fetch_failed: u64,
    pub retried: u64,
    pub peers_from_announce: u64,
    pub dead_skipped: u64,
    pub udp_out: u64,
    pub udp_in: u64,
    pub tcp_out: u64,
    pub tcp_in: u64,
    pub queries: u64,
    pub replies: u64,
    pub timeouts: u64,
    pub sampling_nodes: u64,
    pub non_sampling_nodes: u64,
    pub samples: u64,
    pub new_hashes: u64,
    pub lookups: u64,
    pub with_peers: u64,
    pub peers_tried: u64,
    pub peers_connected: u64,
    pub peer_handshake_failed: u64,
    pub peer_no_metadata: u64,
    pub peer_timeout: u64,
    pub peer_other: u64,
    pub peers_from_sampler: u64,
    pub fetched: u64,
    pub verified: u64,
    pub metadata_bytes: u64,
    pub metadata_whole: u64,
    pub indexed: u64,
}

impl Snapshot {
    /// Everything sent and received, DHT and metadata.
    pub fn bytes(&self) -> u64 {
        self.udp_out + self.udp_in + self.tcp_out + self.tcp_in
    }
}

impl Counters {
    pub fn add(c: &AtomicU64, n: u64) {
        c.fetch_add(n, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> Snapshot {
        let g = |c: &AtomicU64| c.load(Ordering::Relaxed);
        Snapshot {
            udp_out: g(&self.udp_out),
            udp_in: g(&self.udp_in),
            tcp_out: g(&self.tcp_out),
            tcp_in: g(&self.tcp_in),
            queries: g(&self.queries),
            replies: g(&self.replies),
            timeouts: g(&self.timeouts),
            sampling_nodes: g(&self.sampling_nodes),
            non_sampling_nodes: g(&self.non_sampling_nodes),
            samples: g(&self.samples),
            new_hashes: g(&self.new_hashes),
            lookups: g(&self.lookups),
            with_peers: g(&self.with_peers),
            peers_tried: g(&self.peers_tried),
            peers_connected: g(&self.peers_connected),
            peer_handshake_failed: g(&self.peer_handshake_failed),
            peer_no_metadata: g(&self.peer_no_metadata),
            peer_timeout: g(&self.peer_timeout),
            peer_other: g(&self.peer_other),
            peers_from_sampler: g(&self.peers_from_sampler),
            fetched: g(&self.fetched),
            verified: g(&self.verified),
            metadata_bytes: g(&self.metadata_bytes),
            metadata_whole: g(&self.metadata_whole),
            indexed: g(&self.indexed),
            answered: g(&self.answered),
            not_answered: g(&self.not_answered),
            heard_get_peers: g(&self.heard_get_peers),
            heard_announces: g(&self.heard_announces),
            fetch_failed: g(&self.fetch_failed),
            retried: g(&self.retried),
            peers_from_announce: g(&self.peers_from_announce),
            dead_skipped: g(&self.dead_skipped),
        }
    }
}
