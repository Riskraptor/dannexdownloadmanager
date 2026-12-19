//! The search's work on the app's runtime: the index opened, the DHT and the crawl started,
//! paused and stopped as the settings and the connection say, the searches and lookups
//! answered. The window asks through a channel and reads what was last said ([`Shared`]); it
//! never waits for the index or the network.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_search::dht::{self, Dht, Rpc, Table};
use mdm_search::{
    Budget, Counters, Crawler, Details, File, Filters, Hit, Id, Index, Order, Results, Settings,
    Snapshot, Totals, Want,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::sources::{self, Indexer, Outcome};

/// Why the crawl waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pause {
    /// The connection is metered (counted or charged data).
    Metered,
    /// The data plan's cap is reached (Scheduler → Data plan).
    DataPlan,
    /// Downloads are running (and the person wants them to have the line).
    Downloads,
}

/// What the window asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub on: bool,
    /// The share now (grown while the line is idle), and the one the person set.
    pub rate: u64,
    pub set_rate: u64,
    pub max_disk: u64,
    pub pause: Option<Pause>,
    pub sources: Sources,
}

/// The sources asked beside the index (`sources.rs`): the person's indexers, the Archive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    pub indexers: Vec<Indexer>,
    pub archive: bool,
}

impl Sources {
    pub fn any(&self) -> bool {
        self.archive || !self.indexers.is_empty()
    }

    /// Their names, in the order their results are shown.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .indexers
            .iter()
            .map(|i| {
                if i.name.trim().is_empty() {
                    url::Url::parse(&i.url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .unwrap_or_else(|| "Torznab".to_owned())
                } else {
                    i.name.trim().to_owned()
                }
            })
            .collect();
        if self.archive {
            out.push(sources::ARCHIVE.to_owned());
        }
        out
    }
}

/// The sources' results for the last search, as they come.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub generation: u64,
    /// The generation that asked the sources: an answer to an earlier one stays out.
    pub asked: u64,
    pub hits: Vec<Hit>,
    /// Each source's name and what it gave so far.
    pub sources: Vec<(String, Outcome)>,
}

/// A result's whole list of files, from its peers (the index keeps the first few).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Files {
    Loading,
    Got(Vec<File>),
    /// No peer gave them now.
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// The crawl is off.
    #[default]
    Off,
    /// Finding the DHT's first nodes.
    Starting,
    Crawling,
    Waiting(Pause),
    /// No node answers (no network, UDP blocked).
    NoNetwork,
}

/// A lookup asked for by hash (a magnet link typed in the search).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    Running,
    Found,
    NotFound,
}

/// The last search's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub generation: u64,
    pub results: Results,
    /// The torrents indexed when it was answered: a search shown is asked again when more came.
    pub indexed: u64,
    pub took: Duration,
}

/// What the service last said (read by the window).
#[derive(Clone, Default)]
pub struct Shared {
    pub state: State,
    pub totals: Totals,
    pub counters: Snapshot,
    pub nodes: usize,
    /// Bytes per second over the last minute, and torrents found per hour since the crawl
    /// started.
    pub rate: f64,
    pub per_hour: f64,
    pub answer: Option<Answer>,
    pub details: Option<Details>,
    pub lookups: Vec<(Id, Lookup)>,
    /// Swarms being checked now.
    pub checking: HashSet<Id>,
    /// The index couldn't be opened (its reason).
    pub broken: Option<String>,
    /// Until when "Look for more" runs the crawl.
    pub burst_until: Option<Instant>,
    /// The sources' results for the last search.
    pub extra: Option<Extra>,
    /// A result's whole list of files, asked of its peers.
    pub files: Option<(Id, Files)>,
    /// What the saved searches were asked, and how many each found (taken by the window).
    pub saved: Option<(super::saved::Wanted, Vec<usize>)>,
    /// The share now, and the one set (more while the line is idle).
    pub rate_now: u64,
    pub set_rate: u64,
}

enum Ask {
    Config(Config),
    Search {
        generation: u64,
        text: String,
        filters: Filters,
        order: Order,
        descending: bool,
        /// The sources asked too (the typing rested, Enter); each key asks the index only.
        sources: bool,
    },
    /// The typing rested on words the index has: the sources asked for them.
    Sources {
        generation: u64,
        text: String,
        filters: Filters,
    },
    Details(Id),
    /// The saved searches: how many torrents each finds.
    Saved(super::saved::Wanted),
    /// A result's whole list of files, from its peers.
    Files(Id),
    Fetch(Id),
    Swarm(Id),
    Burst(Duration),
    Forget,
    /// A paired device's (or the automation API's) question, answered on `reply`.
    Remote(RemoteAsk, std::sync::mpsc::SyncSender<String>),
    Quit,
}

/// What a paired device asks of the index (`GET /api/search`, `GET /api/search/{hash}`).
#[derive(Clone, Debug)]
pub enum RemoteAsk {
    /// The query, and whether adult results show (the computer's setting).
    Search(mdm_ipc::api::SearchQuery, bool),
    Details(Id),
}

pub struct Service {
    tx: mpsc::UnboundedSender<Ask>,
    shared: Arc<Mutex<Shared>>,
    config: Mutex<Option<Config>>,
}

/// [`Service::remote`] from another thread (`lane`); gone with the service.
#[derive(Clone)]
pub struct Asker(mpsc::UnboundedSender<Ask>);

impl Asker {
    /// False: the service is gone (the window answers instead).
    pub fn remote(&self, ask: RemoteAsk, reply: std::sync::mpsc::SyncSender<String>) -> bool {
        self.0.send(Ask::Remote(ask, reply)).is_ok()
    }
}

/// What the crawl runs on while it runs.
struct Running {
    dht: Arc<Dht>,
    crawler: Option<Crawler>,
    stop: CancellationToken,
    /// When the DHT was last used for a lookup (it stays up a while after one).
    used: Instant,
}

/// "Look for more": how long the crawl runs when asked to.
pub const BURST: Duration = Duration::from_secs(10 * 60);

impl Service {
    pub fn start(rt: &tokio::runtime::Handle, ctx: &egui::Context, dir: PathBuf) -> Service {
        let (tx, rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        rt.spawn(run(rx, shared.clone(), ctx.clone(), dir));
        Service {
            tx,
            shared,
            config: Mutex::new(None),
        }
    }

    pub fn read<T>(&self, f: impl FnOnce(&Shared) -> T) -> T {
        f(&self.shared.lock().unwrap())
    }

    pub fn write(&self, f: impl FnOnce(&mut Shared)) {
        f(&mut self.shared.lock().unwrap())
    }

    /// Something runs that needs the service (a lookup, a check, Look for more).
    pub fn busy(&self) -> bool {
        self.read(|s| {
            s.lookups.iter().any(|(_, l)| *l == Lookup::Running)
                || !s.checking.is_empty()
                || s.burst_until.is_some_and(|t| Instant::now() < t)
        })
    }

    /// The settings, sent when they change.
    pub fn configure(&self, c: Config) {
        let mut last = self.config.lock().unwrap();
        if last.as_ref() != Some(&c) {
            *last = Some(c.clone());
            let _ = self.tx.send(Ask::Config(c));
        }
    }

    /// Search the index for `text` (the newest generation wins: an older one not started yet
    /// is skipped), and the sources when `sources`.
    pub fn search(
        &self,
        generation: u64,
        text: &str,
        filters: Filters,
        (order, descending): (Order, bool),
        sources: bool,
    ) {
        let _ = self.tx.send(Ask::Search {
            generation,
            text: text.to_owned(),
            filters,
            order,
            descending,
            sources,
        });
    }

    /// Ask the sources for `text` (the index was asked for it as it was typed).
    pub fn sources(&self, generation: u64, text: &str, filters: Filters) {
        let _ = self.tx.send(Ask::Sources {
            generation,
            text: text.to_owned(),
            filters,
        });
    }

    pub fn saved(&self, wanted: super::saved::Wanted) {
        let _ = self.tx.send(Ask::Saved(wanted));
    }

    pub fn details(&self, hash: Id) {
        let _ = self.tx.send(Ask::Details(hash));
    }

    /// A result's whole list of files, asked of its peers (once per result shown).
    pub fn files(&self, hash: Id) {
        self.write(|s| s.files = Some((hash, Files::Loading)));
        let _ = self.tx.send(Ask::Files(hash));
    }

    /// A torrent by its hash, from the DHT now (a magnet link typed in the search).
    pub fn fetch(&self, hash: Id) {
        self.write(|s| {
            s.lookups.retain(|(h, _)| *h != hash);
            s.lookups.push((hash, Lookup::Running));
        });
        let _ = self.tx.send(Ask::Fetch(hash));
    }

    pub fn check_swarm(&self, hash: Id) {
        self.write(|s| {
            s.checking.insert(hash);
        });
        let _ = self.tx.send(Ask::Swarm(hash));
    }

    pub fn look_more(&self) {
        self.write(|s| s.burst_until = Some(Instant::now() + BURST));
        let _ = self.tx.send(Ask::Burst(BURST));
    }

    /// Empties the index (the setup's Clear).
    pub fn forget(&self) {
        let _ = self.tx.send(Ask::Forget);
    }

    /// A paired device's question, answered on `reply` from the index (off the window's thread).
    pub fn remote(&self, ask: RemoteAsk, reply: std::sync::mpsc::SyncSender<String>) {
        let _ = self.tx.send(Ask::Remote(ask, reply));
    }

    /// Where [`Service::remote`]'s questions go, for asking them beside the window.
    pub fn asker(&self) -> Asker {
        Asker(self.tx.clone())
    }

    pub fn quit(self) {
        let _ = self.tx.send(Ask::Quit);
    }
}

fn now_unix() -> i64 {
    mdm_search::crawler::now()
}

async fn run(
    mut rx: mpsc::UnboundedReceiver<Ask>,
    shared: Arc<Mutex<Shared>>,
    ctx: egui::Context,
    dir: PathBuf,
) {
    let index = {
        let path = dir.join("index.sqlite");
        match crate::launch::blocking_here(move || open_or_set_aside(&path)).await {
            Ok(Ok(ix)) => Arc::new(ix),
            Ok(Err(e)) => {
                tracing::warn!("search: the index can't be opened: {e}");
                shared.lock().unwrap().broken = Some(e.to_string());
                ctx.request_repaint();
                return;
            }
            Err(_) => return,
        }
    };
    let counters = Arc::new(Counters::default());
    let budget = Arc::new(Budget::new(0));
    let mut running: Option<Running> = None;
    let mut config: Option<Config> = None;
    let mut burst_until: Option<Instant> = None;
    let mut window: std::collections::VecDeque<(Instant, u64)> = Default::default();
    let mut crawl_since: Option<(Instant, u64)> = None;
    let mut asked_sources: Option<(String, Filters, Sources)> = None;
    // The newest search asked: an older one not started yet is skipped (typing asks per key).
    let latest = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let refresh = |shared: &Arc<Mutex<Shared>>, index: &Arc<Index>| {
        let totals = index.totals();
        shared.lock().unwrap().totals = totals;
    };
    // The totals being counted now (at most one count at a time).
    let counting = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // A crawl or the DHT being stopped beside the loop (each of its tasks joined: a few ms
    // measured, however long a task takes to see the stop): a search asked meanwhile, the
    // phone's too, never waits for it. A new crawl starts once it
    // is done (the old one's end would turn the node's answers off under the new one).
    let mut stopping: Option<tokio::task::JoinHandle<()>> = None;
    {
        let ix = index.clone();
        let sh = shared.clone();
        let _ = crate::launch::blocking_here(move || refresh(&sh, &ix)).await;
        ctx.request_repaint();
    }
    let mut ticks: u64 = 0;
    loop {
        let ask = tokio::select! {
            a = rx.recv() => match a {
                Some(a) => Some(a),
                // The window is gone (DDM closing).
                None => Some(Ask::Quit),
            },
            _ = tick.tick() => None,
        };
        match ask {
            Some(Ask::Quit) => break,
            Some(Ask::Config(c)) => {
                budget.set_rate(c.rate);
                {
                    let mut s = shared.lock().unwrap();
                    s.rate_now = c.rate;
                    s.set_rate = c.set_rate;
                }
                config = Some(c);
            }
            Some(Ask::Sources {
                generation,
                text,
                filters,
            }) => {
                let wanted = config.as_ref().map(|c| &c.sources);
                sources::step(
                    &mut asked_sources,
                    wanted,
                    &shared,
                    &ctx,
                    generation,
                    &text,
                    &filters,
                    true,
                );
            }
            Some(Ask::Search {
                generation,
                text,
                filters,
                order,
                descending,
                sources,
            }) => {
                let wanted = config.as_ref().map(|c| &c.sources);
                sources::step(
                    &mut asked_sources,
                    wanted,
                    &shared,
                    &ctx,
                    generation,
                    &text,
                    &filters,
                    sources,
                );
                let (ix, sh, cx) = (index.clone(), shared.clone(), ctx.clone());
                let indexed = counters.snapshot().indexed;
                latest.fetch_max(generation, std::sync::atomic::Ordering::Relaxed);
                // The search still running for an earlier key stops where it is: the newest
                // one never waits for an answer that would be thrown away.
                index.stop_older(generation);
                let newest = latest.clone();
                crate::launch::blocking_here(move || {
                    // A newer search came meanwhile (the next key): this one's answer would
                    // be replaced at once.
                    if newest.load(std::sync::atomic::Ordering::Relaxed) > generation {
                        return;
                    }
                    let t = Instant::now();
                    let results = match ix.search_as(generation, &text, &filters, order, descending)
                    {
                        Ok(r) => r,
                        // Stopped for a newer one: its answer comes instead.
                        Err(mdm_search::index::IndexError::Stopped) => return,
                        Err(e) => {
                            tracing::warn!("search: {e}");
                            Default::default()
                        }
                    };
                    if t.elapsed() > Duration::from_millis(250) {
                        tracing::info!(
                            "search: {} ms for {} words",
                            t.elapsed().as_millis(),
                            text.split_whitespace().count()
                        );
                    }
                    let mut s = sh.lock().unwrap();
                    // An older search answered after a newer one: dropped.
                    if s.answer.as_ref().is_none_or(|a| a.generation <= generation) {
                        s.answer = Some(Answer {
                            generation,
                            results,
                            indexed,
                            took: t.elapsed(),
                        });
                    }
                    drop(s);
                    cx.request_repaint();
                });
            }
            Some(Ask::Details(hash)) => {
                let (ix, sh, cx) = (index.clone(), shared.clone(), ctx.clone());
                crate::launch::blocking_here(move || {
                    let d = ix.details(&hash);
                    sh.lock().unwrap().details = d;
                    cx.request_repaint();
                });
            }
            Some(Ask::Files(hash)) => {
                let r = ensure_dht(
                    &mut running,
                    &mut stopping,
                    &counters,
                    &budget,
                    &dir,
                    &shared,
                    &ctx,
                )
                .await;
                let Some(r) = r else {
                    shared.lock().unwrap().files = Some((hash, Files::Failed));
                    continue;
                };
                r.used = Instant::now();
                let (dht, ix, sh, cx) = (r.dht.clone(), index.clone(), shared.clone(), ctx.clone());
                let (b, c) = (budget.clone(), counters.clone());
                tokio::spawn(async move {
                    ready(&dht).await;
                    let got = mdm_search::fetch::metadata(
                        &dht,
                        hash,
                        None,
                        mdm_search::fetch::LOOKUP_QUERIES * 2,
                        Want::Whole,
                        &b,
                        &c,
                    )
                    .await;
                    let files = match got.got {
                        Some(g) => {
                            let files = g.torrent.files.clone();
                            // Its names now checked against its hash.
                            let swarm = got.peers.seeds.zip(got.peers.leechers);
                            let _ = crate::launch::blocking_here(move || {
                                ix.add(&hash, &g.torrent, true, now_unix(), swarm)
                            })
                            .await;
                            Files::Got(files)
                        }
                        None => Files::Failed,
                    };
                    let mut s = sh.lock().unwrap();
                    if s.files.as_ref().is_some_and(|(h, _)| *h == hash) {
                        s.files = Some((hash, files));
                    }
                    drop(s);
                    cx.request_repaint();
                });
            }
            Some(Ask::Fetch(hash)) => {
                let r = ensure_dht(
                    &mut running,
                    &mut stopping,
                    &counters,
                    &budget,
                    &dir,
                    &shared,
                    &ctx,
                )
                .await;
                if let Some(r) = r {
                    r.used = Instant::now();
                    let (dht, ix, sh, cx) =
                        (r.dht.clone(), index.clone(), shared.clone(), ctx.clone());
                    let (b, c) = (budget.clone(), counters.clone());
                    tokio::spawn(async move {
                        ready(&dht).await;
                        let got = mdm_search::fetch::metadata(
                            &dht,
                            hash,
                            None,
                            mdm_search::fetch::LOOKUP_QUERIES * 2,
                            Want::Whole,
                            &b,
                            &c,
                        )
                        .await;
                        let state = match &got.got {
                            Some(g) => {
                                let swarm = got.peers.seeds.zip(got.peers.leechers);
                                let t = g.torrent.clone();
                                let ix2 = ix.clone();
                                let _ = crate::launch::blocking_here(move || {
                                    ix2.add(&hash, &t, true, now_unix(), swarm)
                                })
                                .await;
                                Lookup::Found
                            }
                            None => Lookup::NotFound,
                        };
                        let d = if state == Lookup::Found {
                            crate::launch::blocking_here(move || ix.details(&hash))
                                .await
                                .ok()
                                .flatten()
                        } else {
                            None
                        };
                        let mut s = sh.lock().unwrap();
                        if let Some(l) = s.lookups.iter_mut().find(|(h, _)| *h == hash) {
                            l.1 = state;
                        }
                        if d.is_some() {
                            s.details = d;
                        }
                        drop(s);
                        cx.request_repaint();
                    });
                } else {
                    let mut s = shared.lock().unwrap();
                    if let Some(l) = s.lookups.iter_mut().find(|(h, _)| *h == hash) {
                        l.1 = Lookup::NotFound;
                    }
                }
            }
            Some(Ask::Swarm(hash)) => {
                let r = ensure_dht(
                    &mut running,
                    &mut stopping,
                    &counters,
                    &budget,
                    &dir,
                    &shared,
                    &ctx,
                )
                .await;
                let (ix, sh, cx) = (index.clone(), shared.clone(), ctx.clone());
                let Some(r) = r else {
                    sh.lock().unwrap().checking.remove(&hash);
                    continue;
                };
                r.used = Instant::now();
                let dht = r.dht.clone();
                tokio::spawn(async move {
                    ready(&dht).await;
                    let p =
                        dht::get_peers(&dht, hash, None, mdm_search::fetch::LOOKUP_QUERIES, true)
                            .await;
                    let seeds = p.seeds.unwrap_or(0);
                    let leechers = p.leechers.unwrap_or(p.peers.len() as u32);
                    let _ = crate::launch::blocking_here(move || {
                        let _ = ix.set_swarm(&hash, seeds, leechers, now_unix());
                        let d = ix.details(&hash);
                        let mut s = sh.lock().unwrap();
                        s.checking.remove(&hash);
                        if s.details.as_ref().is_some_and(|x| x.hit.hash == hash) {
                            s.details = d;
                        }
                    })
                    .await;
                    cx.request_repaint();
                });
            }
            Some(Ask::Burst(d)) => burst_until = Some(Instant::now() + d),
            Some(Ask::Saved(wanted)) => {
                let (ix, sh, cx) = (index.clone(), shared.clone(), ctx.clone());
                crate::launch::blocking_here(move || {
                    let found = super::saved::count(&ix, &wanted);
                    sh.lock().unwrap().saved = Some((wanted, found));
                    cx.request_repaint();
                });
            }
            Some(Ask::Remote(ask, reply)) => {
                let (ix, sh) = (index.clone(), shared.clone());
                crate::launch::blocking_here(move || {
                    let _ = reply.send(super::remote::answer(&ix, &sh, ask));
                });
            }
            Some(Ask::Forget) => {
                if let Some(h) = stopping.take() {
                    let _ = h.await;
                }
                if let Some(r) = running.take() {
                    stop_running(r, &dir).await;
                }
                let ix = index.clone();
                let _ = crate::launch::blocking_here(move || ix.clear()).await;
                {
                    let mut s = shared.lock().unwrap();
                    s.answer = None;
                    s.details = None;
                    s.extra = None;
                    s.files = None;
                }
                asked_sources = None;
                crawl_since = None;
            }
            None => {
                // The second's tick: the crawl as it should be, the counters shown.
                ticks += 1;
                let Some(c) = &config else { continue };
                let bursting = burst_until.is_some_and(|t| Instant::now() < t);
                if !bursting && burst_until.is_some() {
                    burst_until = None;
                    shared.lock().unwrap().burst_until = None;
                }
                let wanted = c.on || bursting;
                // Look for more goes on over a download (it was asked for now); a metered
                // connection still stops it.
                let pause = match c.pause {
                    Some(Pause::Downloads) if bursting => None,
                    p => p,
                };
                let lookups_live = running
                    .as_ref()
                    .is_some_and(|r| r.used.elapsed() < Duration::from_secs(120));
                if !wanted
                    && !lookups_live
                    && let Some(r) = running.take()
                {
                    let d = dir.clone();
                    stop_beside(&mut stopping, async move { stop_running(r, &d).await });
                    crawl_since = None;
                }
                let still_stopping = stopping.as_ref().is_some_and(|h| !h.is_finished());
                if wanted && !still_stopping {
                    let r = ensure_dht(
                        &mut running,
                        &mut stopping,
                        &counters,
                        &budget,
                        &dir,
                        &shared,
                        &ctx,
                    )
                    .await;
                    if let Some(r) = r
                        && r.crawler.is_none()
                    {
                        r.crawler = Some(Crawler::start(
                            r.dht.clone(),
                            index.clone(),
                            budget.clone(),
                            Settings {
                                max_disk: c.max_disk,
                                // The names only (one metadata piece for most torrents): on a
                                // slow line about twice the torrents for the same bytes as the
                                // whole dictionary (measured: 90 against 165 KB a torrent). A
                                // torrent added gets its whole metadata from the swarm, checked;
                                // the details say whether the names were.
                                want: Want::Names,
                                // At most; as many at once as the share keeps busy
                                // (`Crawler::set_rate`): 24 at 16 KB/s.
                                fetchers: 128,
                                walkers: mdm_search::crawler::WALKERS,
                                lookup: mdm_search::fetch::LOOKUP_QUERIES,
                                // A node like any BitTorrent client's while it crawls: the
                                // torrents other nodes ask for and announce come to it.
                                serve: true,
                                nodes_file: Some(dir.join("nodes.json")),
                            },
                            r.stop.child_token(),
                        ));
                        crawl_since = Some((Instant::now(), counters.snapshot().indexed));
                        tracing::info!("search: the crawl started ({} KB/s)", c.rate / 1024);
                    }
                } else if !wanted
                    && let Some(r) = &mut running
                    && let Some(cr) = r.crawler.take()
                {
                    stop_beside(&mut stopping, async move {
                        let t = Instant::now();
                        cr.stop().await;
                        let ms = t.elapsed().as_millis();
                        tracing::info!("search: the crawl stopped (in {ms} ms, beside the loop)");
                    });
                    crawl_since = None;
                }
                if let Some(cr) = running.as_ref().and_then(|r| r.crawler.as_ref()) {
                    cr.set_paused(pause.is_some());
                    cr.set_rate(c.rate);
                    cr.set_max_disk(c.max_disk);
                }
                // What the window shows.
                let snap = counters.snapshot();
                let now = Instant::now();
                window.push_back((now, snap.bytes()));
                while window.len() > 60 {
                    window.pop_front();
                }
                let rate = match (window.front(), window.back()) {
                    (Some(a), Some(b)) if b.0 > a.0 => {
                        (b.1 - a.1) as f64 / b.0.duration_since(a.0).as_secs_f64()
                    }
                    _ => 0.0,
                };
                let per_hour = crawl_since
                    .filter(|(t, _)| t.elapsed() > Duration::from_secs(60))
                    .map(|(t, n)| (snap.indexed - n) as f64 * 3600.0 / t.elapsed().as_secs_f64())
                    .unwrap_or(0.0);
                let nodes = running.as_ref().map_or(0, |r| r.dht.nodes());
                let state = match &running {
                    Some(r) if r.crawler.is_some() => match pause {
                        Some(p) => State::Waiting(p),
                        None if nodes == 0 => State::NoNetwork,
                        None if snap.replies == 0 => State::Starting,
                        None => State::Crawling,
                    },
                    _ => State::Off,
                };
                {
                    let mut s = shared.lock().unwrap();
                    s.state = state;
                    s.counters = snap;
                    s.nodes = nodes;
                    s.rate = rate;
                    s.per_hour = per_hour;
                }
                // The totals counted beside the loop (a million rows take a while, and the
                // index may be busy keeping its size): a search asked meanwhile never waits.
                if ticks.is_multiple_of(5) && !counting.swap(true, Ordering::Relaxed) {
                    let (ix, sh, busy) = (index.clone(), shared.clone(), counting.clone());
                    crate::launch::blocking_here(move || {
                        refresh(&sh, &ix);
                        busy.store(false, Ordering::Relaxed);
                    });
                }
                if running.is_some() || ticks.is_multiple_of(5) {
                    ctx.request_repaint();
                }
            }
        }
    }
    if let Some(h) = stopping.take() {
        let _ = h.await;
    }
    if let Some(r) = running.take() {
        stop_running(r, &dir).await;
    }
    index.tidy();
}

/// The DHT, started if it isn't: its socket, the nodes saved last time, the routers asked. One
/// still being stopped (`stopping`) ends first: the new one takes its port and its nodes.
async fn ensure_dht<'a>(
    running: &'a mut Option<Running>,
    stopping: &mut Option<tokio::task::JoinHandle<()>>,
    counters: &Arc<Counters>,
    budget: &Arc<Budget>,
    dir: &std::path::Path,
    shared: &Arc<Mutex<Shared>>,
    ctx: &egui::Context,
) -> Option<&'a mut Running> {
    if running.is_none() {
        if let Some(h) = stopping.take() {
            let _ = h.await;
        }
        let stop = CancellationToken::new();
        // Our node as last time (its id and port: the nodes that keep it find it again), else
        // a new one.
        let me = Dht::load_myself(&dir.join("node.json"));
        let id = me.map_or_else(Id::random, |m| m.id);
        let mut rpc = None;
        for port in [me.map_or(0, |m| m.port), 0] {
            match Rpc::bind_as(
                SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
                id,
                counters.clone(),
                budget.clone(),
                false,
                stop.clone(),
            )
            .await
            {
                Ok(r) => {
                    rpc = Some(r);
                    break;
                }
                Err(e) if port == 0 => {
                    tracing::warn!("search: no UDP socket for the DHT: {e}");
                    return None;
                }
                Err(_) => {}
            }
        }
        let rpc = rpc?;
        let saved = Dht::load(&dir.join("nodes.json"), false);
        let n = saved.len();
        let d = Arc::new(Dht::new(
            rpc,
            Table::new(saved),
            dht::BOOTSTRAP.iter().map(|s| (*s).to_owned()).collect(),
        ));
        shared.lock().unwrap().state = State::Starting;
        ctx.request_repaint();
        // The routers asked beside the service's loop: a search typed meanwhile never waits for
        // the network.
        let boot = d.clone();
        boot.save_myself(&dir.join("node.json"));
        tokio::spawn(async move {
            let found = boot.bootstrap().await;
            tracing::info!("search: the DHT started ({n} saved nodes, {found} known after asking)");
        });
        *running = Some(Running {
            dht: d,
            crawler: None,
            stop,
            used: Instant::now(),
        });
    }
    running.as_mut()
}

/// The index, opened; one that can't be (a damaged file) is set aside as
/// `index.sqlite.damaged` and a new one started, so the search goes on (its torrents are found
/// again).
pub(super) fn open_or_set_aside(
    path: &std::path::Path,
) -> Result<Index, mdm_search::index::IndexError> {
    match Index::open(path) {
        Ok(ix) => Ok(ix),
        Err(e) if path.exists() => {
            tracing::warn!("search: the index can't be opened ({e}): set aside, a new one started");
            for ext in ["", "-wal", "-shm"] {
                let mut from = path.as_os_str().to_owned();
                from.push(ext);
                let mut to = path.as_os_str().to_owned();
                to.push(".damaged");
                to.push(ext);
                let _ = std::fs::remove_file(&to);
                let _ = std::fs::rename(&from, &to);
            }
            Index::open(path)
        }
        Err(e) => Err(e),
    }
}

/// Waits until the DHT knows enough nodes to look a torrent up (asking the routers again when
/// it knows none), for at most a few seconds.
async fn ready(dht: &Dht) {
    // A lookup asks the eight closest nodes it knows.
    const READY_NODES: usize = 8;
    let until = Instant::now() + Duration::from_secs(8);
    while dht.nodes() < READY_NODES && Instant::now() < until {
        if dht.nodes() == 0 {
            dht.bootstrap().await;
        } else {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

/// `stop` run beside the service's loop, after what was being stopped already (`stopping`):
/// the DHT's port and nodes are let go in order, before a new crawl or DHT takes them.
fn stop_beside(
    stopping: &mut Option<tokio::task::JoinHandle<()>>,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let before = stopping.take();
    *stopping = Some(tokio::spawn(async move {
        if let Some(h) = before {
            let _ = h.await;
        }
        stop.await;
    }));
}

async fn stop_running(r: Running, dir: &std::path::Path) {
    if let Some(c) = r.crawler {
        c.stop().await;
    }
    r.dht.save(&dir.join("nodes.json"));
    r.dht.save_myself(&dir.join("node.json"));
    r.stop.cancel();
}
