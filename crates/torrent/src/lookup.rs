//! A magnet link's metadata lookup as it goes (#92): the sources asked, the peers they gave, how
//! many answered; what the window shows while it waits, and DDM's log once it ends.

use crate::*;

/// A magnet's metadata lookup as it goes (`Torrents::metadata`), shared with whoever shows the
/// wait (#92): the sources asked, the peers they gave, and how many answered.
#[derive(Default)]
pub struct Lookup {
    /// librqbit's counts, one per round of the lookup (`Torrents::metadata`), the last one
    /// going on.
    pub(crate) rounds: std::sync::Mutex<Vec<Arc<librqbit::MetadataProgress>>>,
    pub(crate) trackers: AtomicUsize,
    pub(crate) dht_on: AtomicBool,
    pub(crate) dht: OnceLock<librqbit::dht::Dht>,
}

/// What a lookup has got so far (`Lookup::status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookupStatus {
    /// The trackers asked (those DDM may contact, `trackers`).
    pub trackers: usize,
    /// Whether the DHT is asked (Torrent settings, no proxy).
    pub dht: bool,
    /// The nodes the DHT knows now: few or none means it can't reach the network.
    pub dht_nodes: usize,
    /// Peer addresses each source gave (repeats included).
    pub from_trackers: usize,
    pub from_dht: usize,
    pub from_lsd: usize,
    /// Different peers asked for the file list.
    pub peers: usize,
    /// Peers that answered.
    pub connected: usize,
    /// Peers given up on.
    pub failed: usize,
}

impl Lookup {
    /// The addresses given add up over the rounds; the peers asked, answered and given up on
    /// are the busiest round's, as a round asks again the peers of the one before.
    pub fn status(&self) -> LookupStatus {
        let n = |c: &AtomicUsize| c.load(Ordering::Relaxed);
        let mut s = LookupStatus {
            trackers: n(&self.trackers),
            dht: self.dht_on.load(Ordering::Relaxed),
            dht_nodes: self.dht.get().map_or(0, |d| {
                let s = d.stats();
                s.routing_table_size + s.routing_table_size_v6
            }),
            ..Default::default()
        };
        for e in self.rounds.lock().unwrap().iter() {
            s.from_trackers += n(&e.from_trackers);
            s.from_dht += n(&e.from_dht);
            s.from_lsd += n(&e.from_lsd);
            s.peers = s.peers.max(n(&e.peers));
            s.connected = s.connected.max(n(&e.connected));
            s.failed = s.failed.max(n(&e.failed));
        }
        s
    }

    /// A new round's counts, for librqbit to fill.
    pub(crate) fn next_round(&self) -> Arc<librqbit::MetadataProgress> {
        let e = Arc::new(librqbit::MetadataProgress::default());
        self.rounds.lock().unwrap().push(e.clone());
        e
    }
}

/// A lookup's counts, for DDM's log: never which torrent (a crash report carries the log's end,
/// and names no download).
pub(crate) fn lookup_summary(s: &LookupStatus) -> String {
    format!(
        "{} peers found (trackers {}, DHT {}, local network {}), {} asked, {} answered; \
         {} trackers, DHT {}",
        s.from_trackers + s.from_dht + s.from_lsd,
        s.from_trackers,
        s.from_dht,
        s.from_lsd,
        s.peers,
        s.connected,
        s.trackers,
        if s.dht {
            format!("{} nodes", s.dht_nodes)
        } else {
            "off".to_owned()
        }
    )
}
