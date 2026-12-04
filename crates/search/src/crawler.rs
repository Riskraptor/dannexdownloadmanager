//! The crawler: walkers sample the DHT (BEP 51) while there is room for more work, the node
//! answers other nodes and hears the torrents they ask for and announce (`dht::serve`), fetchers
//! get the torrents' metadata and index it (a few at a time; a failure remembered and tried
//! again once later, from another node), a keeper keeps the index under its size and the nodes
//! saved. Everything within the budget; paused while told to (a metered connection, downloads
//! that need the line), answering no one meanwhile; stopped cleanly, the nodes saved for the
//! next start.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::budget::Budget;
use crate::dht::Dht;
use crate::dht::walk::{self, Sample};
use crate::fetch::{self, PeerMemory};
use crate::id::Id;
use crate::index::Index;
use crate::stats::Counters;
use crate::wire::Want;

/// How the crawler runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The index's most bytes on the disk.
    pub max_disk: u64,
    /// The start of each torrent's metadata only (its names), or the whole of it, checked.
    pub want: Want,
    /// Torrents fetched at once.
    pub fetchers: usize,
    /// Nodes asked for samples at once.
    pub walkers: usize,
    /// The questions a lookup toward a torrent may cost when the node that sampled it gave no
    /// peers (0: none, the torrent is left).
    pub lookup: u32,
    /// Answer other nodes as any BitTorrent client's node does (and hear the torrents they
    /// name) while it runs.
    pub serve: bool,
    /// Where the DHT's nodes are saved between runs.
    pub nodes_file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            max_disk: 1 << 30,
            want: Want::Names,
            fetchers: 6,
            walkers: WALKERS,
            lookup: 0,
            serve: true,
            nodes_file: None,
        }
    }
}

/// Samples waiting for their metadata at most: the walk stops while this many wait.
const QUEUE: usize = 600;

/// Walkers by default: questions in flight for samples (the budget paces them all).
pub const WALKERS: usize = 8;

/// How often the index's size is checked and the nodes saved.
const KEEP_EVERY: Duration = Duration::from_secs(60);

/// How often the torrents heard from other nodes are taken.
const HEAR_EVERY: Duration = Duration::from_millis(500);

/// A torrent whose metadata no peer gave is tried again after this, at most `MAX_TRIES` times
/// in all, when a node names it again.
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
const MAX_TRIES: u8 = 3;

/// The hashes already handled, in two generations so the set never grows without end.
#[derive(Default)]
struct Seen {
    now: HashSet<Id>,
    before: HashSet<Id>,
}

impl Seen {
    const GENERATION: usize = 200_000;

    /// True when new.
    fn insert(&mut self, id: Id) -> bool {
        if self.now.contains(&id) || self.before.contains(&id) {
            return false;
        }
        if self.now.len() >= Self::GENERATION {
            self.before = std::mem::take(&mut self.now);
        }
        self.now.insert(id)
    }
}

/// The torrents whose metadata no peer gave: how often, and when last.
#[derive(Default)]
struct Failures {
    map: HashMap<Id, (u8, Instant)>,
}

impl Failures {
    const MAX: usize = 100_000;

    fn record(&mut self, h: Id) {
        if self.map.len() >= Self::MAX {
            // The old ones go: tried long ago, they would be tried again anyway.
            self.map.retain(|_, (_, at)| at.elapsed() < RETRY_AFTER * 4);
            if self.map.len() >= Self::MAX {
                self.map.clear();
            }
        }
        let e = self.map.entry(h).or_insert((0, Instant::now()));
        e.0 = e.0.saturating_add(1);
        e.1 = Instant::now();
    }

    /// Whether it may be tried again now (and if so, it is: not twice at once).
    fn retry(&mut self, h: &Id) -> bool {
        match self.map.get_mut(h) {
            Some((n, at)) if *n < MAX_TRIES && at.elapsed() >= RETRY_AFTER => {
                *at = Instant::now();
                true
            }
            _ => false,
        }
    }

    fn forget(&mut self, h: &Id) {
        self.map.remove(h);
    }
}

struct Shared {
    dht: Arc<Dht>,
    index: Arc<Index>,
    budget: Arc<Budget>,
    counters: Arc<Counters>,
    settings: Settings,
    queue: Mutex<VecDeque<Sample>>,
    seen: Mutex<Seen>,
    failures: Mutex<Failures>,
    memory: Arc<PeerMemory>,
    paused: Arc<AtomicBool>,
    /// The index's most bytes, changed while it runs (`Crawler::set_max_disk`).
    max_disk: AtomicU64,
    /// Fetches allowed at once now, and under way.
    allowed: AtomicUsize,
    active: AtomicUsize,
    stop: CancellationToken,
}

pub struct Crawler {
    shared: Arc<Shared>,
    tasks: JoinSet<()>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Crawler {
    /// Starts crawling on `dht` (which the crawler shares with on-demand lookups).
    pub fn start(
        dht: Arc<Dht>,
        index: Arc<Index>,
        budget: Arc<Budget>,
        settings: Settings,
        stop: CancellationToken,
    ) -> Crawler {
        let counters = dht.rpc.counters.clone();
        dht.serve(settings.serve);
        let shared = Arc::new(Shared {
            dht,
            index,
            budget,
            counters,
            max_disk: AtomicU64::new(settings.max_disk),
            allowed: AtomicUsize::new(settings.fetchers.max(1)),
            active: AtomicUsize::new(0),
            settings,
            queue: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Seen::default()),
            failures: Mutex::new(Failures::default()),
            memory: Arc::new(PeerMemory::default()),
            paused: Arc::new(AtomicBool::new(false)),
            stop,
        });
        let mut tasks = JoinSet::new();
        for _ in 0..shared.settings.walkers.max(1) {
            tasks.spawn(walker(shared.clone()));
        }
        for _ in 0..shared.settings.fetchers.max(1) {
            tasks.spawn(fetcher(shared.clone()));
        }
        tasks.spawn(keeper(shared.clone()));
        tasks.spawn(listener(shared.clone()));
        Crawler { shared, tasks }
    }

    pub fn counters(&self) -> &Arc<Counters> {
        &self.shared.counters
    }

    /// Holds the crawl (no new question, no new fetch, no answer to other nodes) or lets it go
    /// on.
    pub fn set_paused(&self, paused: bool) {
        let was = self.shared.paused.swap(paused, Ordering::Relaxed);
        if was != paused {
            self.shared.dht.serve(!paused && self.shared.settings.serve);
        }
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// The index's most bytes from now on (kept at the keeper's next round).
    /// The share now (it grows while the line is idle): as many fetches at once as it keeps
    /// busy, up to `Settings::fetchers`.
    pub fn set_rate(&self, rate: u64) {
        let n = fetchers_for(rate, self.shared.settings.fetchers.max(1));
        self.shared.allowed.store(n, Ordering::Relaxed);
    }

    pub fn set_max_disk(&self, bytes: u64) {
        self.shared.max_disk.store(bytes, Ordering::Relaxed);
    }

    /// Samples waiting for their metadata.
    pub fn waiting(&self) -> usize {
        self.shared.queue.lock().unwrap().len()
    }

    /// Stops every task, answers no one any more and saves the nodes.
    pub async fn stop(mut self) {
        self.shared.stop.cancel();
        while self.tasks.join_next().await.is_some() {}
        self.shared.dht.serve(false);
        if let Some(f) = &self.shared.settings.nodes_file {
            self.shared.dht.save(f);
        }
    }
}

impl Shared {
    /// Sleeps `d` unless stopped first; false when stopped.
    async fn rest(&self, d: Duration) -> bool {
        tokio::select! {
            _ = self.stop.cancelled() => false,
            _ = tokio::time::sleep(d) => true,
        }
    }

    fn take_samples(&self, samples: Vec<Sample>) {
        let mut fresh = Vec::new();
        let mut retried = 0u64;
        {
            let mut seen = self.seen.lock().unwrap();
            let mut failures = self.failures.lock().unwrap();
            for s in samples {
                if seen.insert(s.hash) {
                    fresh.push(s);
                } else if (s.from.is_some() || s.peer.is_some()) && failures.retry(&s.hash) {
                    // No peer gave it last time; this node (or peer) may.
                    retried += 1;
                    fresh.push(s);
                }
            }
        }
        Counters::add(&self.counters.retried, retried);
        let mut known = Vec::new();
        let mut new = Vec::new();
        for s in fresh {
            if self.index.has(&s.hash) {
                known.push(s.hash);
            } else {
                new.push(s);
            }
        }
        if !known.is_empty() {
            let _ = self.index.seen(&known, now());
        }
        Counters::add(&self.counters.new_hashes, new.len() as u64);
        let mut q = self.queue.lock().unwrap();
        for s in new {
            if q.len() >= QUEUE {
                q.pop_front();
            }
            // Fetchers take from the back: a torrent a node just named, or one announced with
            // its peer, first; one only asked for (its peers to be looked up) last.
            if s.from.is_none() && s.peer.is_none() {
                q.push_front(s);
            } else {
                q.push_back(s);
            }
        }
    }
}

async fn walker(s: Arc<Shared>) {
    let mut quiet = Duration::from_secs(1);
    while !s.stop.is_cancelled() {
        let full = s.queue.lock().unwrap().len() >= QUEUE / 2;
        if s.paused.load(Ordering::Relaxed) || full {
            if !s.rest(Duration::from_millis(500)).await {
                break;
            }
            continue;
        }
        if let Some(samples) = walk::step(&s.dht).await {
            if !samples.is_empty() {
                s.take_samples(samples);
            }
            quiet = Duration::from_secs(1);
            continue;
        }
        // No node waiting to be asked: more from the routers, waiting longer each time they
        // give none.
        if s.dht.bootstrap().await > 0 && s.dht.table.lock().unwrap().fresh() > 0 {
            quiet = Duration::from_secs(1);
        } else {
            quiet = (quiet * 2).min(Duration::from_secs(60));
        }
        if !s.rest(quiet).await {
            break;
        }
    }
}

/// The torrents other nodes asked us for or announced to us, into the queue.
async fn listener(s: Arc<Shared>) {
    while s.rest(HEAR_EVERY).await {
        let heard = s.dht.server.take_heard();
        if heard.is_empty() || s.paused.load(Ordering::Relaxed) {
            continue;
        }
        // Those only asked for need a lookup to find their peers: left when lookups are off.
        let lookups = s.settings.lookup > 0;
        let samples: Vec<Sample> = heard
            .into_iter()
            .filter(|h| h.peer.is_some() || lookups)
            .map(Sample::heard)
            .collect();
        s.take_samples(samples);
    }
}

/// A fetch under way, counted while it lasts.
struct Active<'a>(&'a AtomicUsize);

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Fetches at once for a share of `rate` bytes a second: a fetch moves about this many bytes a
/// second while it waits on nodes and peers (measured: 24 fetchers kept 16 KB/s busy, and
/// stayed at 19 KB/s given 64).
pub const BYTES_PER_FETCHER: u64 = 680;

pub fn fetchers_for(rate: u64, most: usize) -> usize {
    if rate == 0 {
        return most;
    }
    ((rate / BYTES_PER_FETCHER) as usize).clamp(8.min(most), most)
}

async fn fetcher(s: Arc<Shared>) {
    while !s.stop.is_cancelled() {
        // As many fetches at once as the share allows (`Crawler::set_rate`).
        let room = s.active.fetch_add(1, Ordering::Relaxed) < s.allowed.load(Ordering::Relaxed);
        let next = if s.paused.load(Ordering::Relaxed) || !room {
            None
        } else {
            // The newest sample first: its node has just said it tracks the torrent.
            s.queue.lock().unwrap().pop_back()
        };
        let Some(sample) = next else {
            s.active.fetch_sub(1, Ordering::Relaxed);
            if !s.rest(Duration::from_millis(250)).await {
                break;
            }
            continue;
        };
        let _active = Active(&s.active);
        let fetched = tokio::select! {
            f = fetch::metadata_from(
                &s.dht,
                sample.hash,
                sample.from,
                sample.peer,
                s.settings.lookup,
                s.settings.want,
                &s.budget,
                &s.counters,
                Some(&s.memory),
            ) => f,
            _ = s.stop.cancelled() => break,
        };
        let Some(got) = fetched.got else {
            s.failures.lock().unwrap().record(sample.hash);
            Counters::add(&s.counters.fetch_failed, 1);
            continue;
        };
        s.failures.lock().unwrap().forget(&sample.hash);
        let swarm = fetched.peers.seeds.zip(fetched.peers.leechers);
        if s.index
            .add(&sample.hash, &got.torrent, got.verified, now(), swarm)
            .unwrap_or(false)
        {
            Counters::add(&s.counters.indexed, 1);
        }
    }
}

async fn keeper(s: Arc<Shared>) {
    loop {
        if !s.rest(KEEP_EVERY).await {
            break;
        }
        let index = s.index.clone();
        let max = s.max_disk.load(Ordering::Relaxed);
        let _ = tokio::task::spawn_blocking(move || {
            let _ = index.keep_under(max);
            index.tidy();
        })
        .await;
        if let Some(f) = &s.settings.nodes_file {
            s.dht.save(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetches_at_once_follow_the_share() {
        assert_eq!(fetchers_for(16 * 1024, 128), 24);
        assert_eq!(fetchers_for(64 * 1024, 128), 96);
        assert_eq!(fetchers_for(1 << 20, 128), 128, "never past the most");
        assert_eq!(fetchers_for(1024, 128), 8, "a few at least");
        assert_eq!(fetchers_for(0, 6), 6, "no limit: all of them");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_torrent_is_tried_again_later_a_few_times_only() {
        let mut f = Failures::default();
        let h = Id([1; 20]);
        assert!(!f.retry(&h), "never failed: nothing to retry");
        f.record(h);
        assert!(!f.retry(&h), "too soon");
        tokio::time::advance(RETRY_AFTER).await;
        assert!(f.retry(&h));
        assert!(!f.retry(&h), "once at a time");
        for _ in 0..MAX_TRIES {
            f.record(h);
        }
        tokio::time::advance(RETRY_AFTER).await;
        assert!(!f.retry(&h), "given up");
        f.forget(&h);
        assert!(!f.retry(&h));
    }
}
