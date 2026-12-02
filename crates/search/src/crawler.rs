//! The crawler: walkers sample the DHT (BEP 51) while there is room for more work, fetchers
//! get the sampled torrents' metadata and index it, a keeper keeps the index under its size and
//! the nodes saved. Everything within the budget; paused while told to (a metered connection,
//! downloads that need the line); stopped cleanly, the nodes saved for the next start.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::budget::Budget;
use crate::dht::Dht;
use crate::dht::walk::{self, Sample};
use crate::fetch;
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
    /// The questions a lookup toward a torrent may cost when the node that sampled it gave no
    /// peers (0: none, the torrent is left).
    pub lookup: u32,
    /// Where the DHT's nodes are saved between runs.
    pub nodes_file: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            max_disk: 1 << 30,
            want: Want::Names,
            fetchers: 6,
            lookup: 0,
            nodes_file: None,
        }
    }
}

/// Samples waiting for their metadata at most: the walk stops while this many wait.
const QUEUE: usize = 400;

/// Walkers: questions in flight for samples.
const WALKERS: usize = 2;

/// How often the index's size is checked and the nodes saved.
const KEEP_EVERY: Duration = Duration::from_secs(60);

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

struct Shared {
    dht: Arc<Dht>,
    index: Arc<Index>,
    budget: Arc<Budget>,
    counters: Arc<Counters>,
    settings: Settings,
    queue: Mutex<VecDeque<Sample>>,
    seen: Mutex<Seen>,
    paused: Arc<AtomicBool>,
    /// The index's most bytes, changed while it runs (`Crawler::set_max_disk`).
    max_disk: AtomicU64,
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
        let shared = Arc::new(Shared {
            dht,
            index,
            budget,
            counters,
            max_disk: AtomicU64::new(settings.max_disk),
            settings,
            queue: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Seen::default()),
            paused: Arc::new(AtomicBool::new(false)),
            stop,
        });
        let mut tasks = JoinSet::new();
        for _ in 0..WALKERS {
            tasks.spawn(walker(shared.clone()));
        }
        for _ in 0..shared.settings.fetchers.max(1) {
            tasks.spawn(fetcher(shared.clone()));
        }
        tasks.spawn(keeper(shared.clone()));
        Crawler { shared, tasks }
    }

    pub fn counters(&self) -> &Arc<Counters> {
        &self.shared.counters
    }

    /// Holds the crawl (no new question, no new fetch) or lets it go on.
    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// The index's most bytes from now on (kept at the keeper's next round).
    pub fn set_max_disk(&self, bytes: u64) {
        self.shared.max_disk.store(bytes, Ordering::Relaxed);
    }

    /// Samples waiting for their metadata.
    pub fn waiting(&self) -> usize {
        self.shared.queue.lock().unwrap().len()
    }

    /// Stops every task and saves the nodes.
    pub async fn stop(mut self) {
        self.shared.stop.cancel();
        while self.tasks.join_next().await.is_some() {}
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
        let mut known = Vec::new();
        {
            let mut seen = self.seen.lock().unwrap();
            for s in samples {
                if seen.insert(s.hash) {
                    fresh.push(s);
                }
            }
        }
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
            q.push_back(s);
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

async fn fetcher(s: Arc<Shared>) {
    while !s.stop.is_cancelled() {
        let next = if s.paused.load(Ordering::Relaxed) {
            None
        } else {
            // The newest sample first: its node has just said it tracks the torrent.
            s.queue.lock().unwrap().pop_back()
        };
        let Some(sample) = next else {
            if !s.rest(Duration::from_millis(250)).await {
                break;
            }
            continue;
        };
        let fetched = tokio::select! {
            f = fetch::metadata(
                &s.dht,
                sample.hash,
                Some(sample.from),
                s.settings.lookup,
                s.settings.want,
                &s.budget,
                &s.counters,
            ) => f,
            _ = s.stop.cancelled() => break,
        };
        let Some(got) = fetched.got else { continue };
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
