//! Torrent search (beyond IDM, crates/search): torrents DDM finds on the public BitTorrent DHT,
//! indexed on this computer, searched in a view of the main window (its node beside the
//! categories, as the Library's). Off until the person turns it on: nothing is asked of the
//! network before, and a search shows nothing until the person types one. DDM hosts nothing and
//! shares no index; it reads what the DHT's nodes say they track.
//!
//! Its parts: `service` (the crawler, the index and the searches on the app's runtime: the
//! window only reads what they last said), `view` (the view in the list's place: the search
//! bar, `filters`, `results`, `details` and `tree` beside them, `states`: what shows when
//! there are no results, the status line), `setup` (turning it on, its limits, the index:
//! `setup_cards`, `setup_sources`), `sources` (the person's own Torznab indexers, the Internet
//! Archive), `remote` and `lane` (a paired phone's searches, answered beside the window),
//! `release` (what a name says: quality, languages), `menu` (its commands), `words`, `sample`
//! (made-up results for the screenshots), `tests`.

mod details;
mod filters;
mod lane;
mod menu;
pub(crate) mod release;
mod remote;
mod results;
mod sample;
pub mod saved;
mod service;
mod setup;
mod setup_cards;
mod setup_sources;
pub mod sources;
mod states;
mod tree;
mod view;
pub(crate) mod words;

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use lane::Lane;
pub use menu::{NodeCmd, SearchCmd, magnet, node_entries};
pub use service::{Pause, Service};
pub use view::Page;

/// Its settings (in `Settings`, flattened: their keys are its own, `search_*`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchSettings {
    /// The crawl: DDM looks at the DHT for torrents in the background. Off.
    #[serde(rename = "search_on")]
    pub on: bool,
    /// Its share of the connection, KBytes/sec (sent and received together).
    #[serde(rename = "search_rate_kb")]
    pub rate_kb: u64,
    /// The index's most room on the disk, MB: the torrents seen longest ago make room.
    #[serde(rename = "search_disk_mb")]
    pub disk_mb: u64,
    /// Crawl while downloads run too (off: it waits while any download runs).
    #[serde(rename = "search_with_downloads")]
    pub with_downloads: bool,
    /// Results include adult content (off: names that plainly say so are left out).
    #[serde(rename = "search_adult")]
    pub adult: bool,
    /// Its share grows while the line is idle (no download for a while, not metered), up to
    /// [`IDLE_GROWTH`] times the share set, and falls back at once when a download starts. On.
    #[serde(rename = "search_grow_idle")]
    pub grow_idle: bool,
    /// The Internet Archive's public search asked beside the index (legal torrents). Off.
    #[serde(rename = "search_archive")]
    pub archive: bool,
    /// The person's own Torznab indexers (Jackett, Prowlarr), asked beside the index while on.
    #[serde(rename = "search_indexers")]
    pub indexers: Vec<sources::Indexer>,
}

/// The share of the line it takes unless the person says otherwise: a sixth of a slow line.
pub const DEFAULT_RATE_KB: u64 = 16;
pub const MIN_RATE_KB: u64 = 4;
/// 8 MB/s: a fast line's share. The look took 1 MB/s at most until 2.4, and its idle growth
/// stopped there too, so on a fast line both did nothing; what it really uses is shown beside
/// the limit (the crawl uses far less than its share: it waits on nodes and peers).
pub const MAX_RATE_KB: u64 = 8 * 1024;
/// A quarter of a gigabyte: about 700,000 torrents (measured: under 400 bytes each).
pub const DEFAULT_DISK_MB: u64 = 256;
pub const MIN_DISK_MB: u64 = 64;
pub const MAX_DISK_MB: u64 = 64 * 1024;
/// While the line is idle the share grows to this many times the share set.
pub const IDLE_GROWTH: u64 = 4;
/// The line counts as idle after this long without a download.
const IDLE_AFTER: Duration = Duration::from_secs(120);

impl Default for SearchSettings {
    fn default() -> Self {
        SearchSettings {
            on: false,
            rate_kb: DEFAULT_RATE_KB,
            disk_mb: DEFAULT_DISK_MB,
            with_downloads: false,
            adult: false,
            grow_idle: true,
            archive: false,
            indexers: Vec::new(),
        }
    }
}

impl SearchSettings {
    pub fn rate(&self) -> u64 {
        self.rate_kb.clamp(MIN_RATE_KB, MAX_RATE_KB) * 1024
    }

    pub fn max_disk(&self) -> u64 {
        self.disk_mb.clamp(MIN_DISK_MB, MAX_DISK_MB) << 20
    }

    /// The most its share can be: the one set, grown while the line is idle when it may grow
    /// (what a day can cost at most).
    pub fn most_rate(&self) -> u64 {
        if self.grow_idle {
            (self.rate() * IDLE_GROWTH).min(MAX_RATE_KB * 1024)
        } else {
            self.rate()
        }
    }

    /// The share now: the one set, grown while the line has been idle `idle_for` (a minute
    /// more for each step, up to [`IDLE_GROWTH`] times), never past the most allowed.
    pub fn rate_now(&self, idle_for: Option<Duration>) -> u64 {
        let set = self.rate();
        let Some(idle) = idle_for.filter(|_| self.grow_idle) else {
            return set;
        };
        let Some(over) = idle.checked_sub(IDLE_AFTER) else {
            return set;
        };
        let steps = 1 + over.as_secs() / 60;
        (set * (1 + steps).min(IDLE_GROWTH)).min(MAX_RATE_KB * 1024)
    }

    /// The sources asked beside the index.
    pub fn sources(&self) -> service::Sources {
        service::Sources {
            indexers: self
                .indexers
                .iter()
                .filter(|i| i.on && !i.url.trim().is_empty())
                .cloned()
                .collect(),
            archive: self.archive,
        }
    }
}

/// Why the crawl must wait now, if it must: a metered connection or the data plan's cap
/// reached always; running downloads unless the person lets it go on beside them.
pub fn pause_for(
    metered: bool,
    capped: bool,
    with_downloads: bool,
    downloading: bool,
) -> Option<Pause> {
    if metered {
        Some(Pause::Metered)
    } else if capped {
        Some(Pause::DataPlan)
    } else if downloading && !with_downloads {
        Some(Pause::Downloads)
    } else {
        None
    }
}

/// How long the service stays up after the view was last shown while the crawl is off (a
/// search's index open, a lookup's DHT).
const IDLE_STOP: Duration = Duration::from_secs(120);

/// The saved searches as they were written last.
fn kept_searches() -> saved::List {
    mdm_ipc::data_dir().map_or_else(saved::List::default, |d| {
        saved::List::load(&d.join("search"))
    })
}

/// The Search on the window's side: the service (started when first needed) and the view.
#[derive(Default)]
pub struct Search {
    service: Option<Service>,
    pub(crate) view: view::ViewState,
    /// When the view was last shown.
    shown_at: Option<Instant>,
    /// Made-up results (`/show search:sample`): the service isn't asked.
    sample: bool,
    /// The service's bytes counted into the data plan's usage so far.
    counted: u64,
    /// What the view asked of the app, waiting for the app's command to take it.
    asked: Vec<SearchCmd>,
    /// Since when no download runs and nothing holds the crawl (its share grows meanwhile).
    idle_since: Option<Instant>,
    /// A paired phone asked for the search to be turned on: its name, until the person
    /// answers the notice (`dialogs::SearchAsk`).
    pub asked_on_by: Option<String>,
    /// The phones' searches answered beside the window ([`Search::open_lane`]).
    pub lane: Lane,
    /// The searches the person wants to be told about (read when the service first starts).
    saved: Option<saved::List>,
    /// What they found and nobody was told yet.
    news: Vec<(String, usize)>,
}

impl Search {
    /// At every tick: the service started while it is needed (the crawl on, the view shown
    /// lately), told the settings, its share now and why it must wait; stopped when it isn't.
    pub fn tick(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        s: &SearchSettings,
        pause: Option<Pause>,
        downloading: bool,
        shown: bool,
    ) {
        if shown {
            self.shown_at = Some(Instant::now());
        }
        if downloading || pause.is_some() {
            self.idle_since = None;
        } else if self.idle_since.is_none() {
            self.idle_since = Some(Instant::now());
        }
        if self.sample {
            return;
        }
        let recently = self.shown_at.is_some_and(|t| t.elapsed() < IDLE_STOP);
        let needed = s.on || recently || self.service.as_ref().is_some_and(Service::busy);
        if needed && self.service.is_none() {
            match mdm_ipc::data_dir() {
                Some(dir) => self.service = Some(Service::start(rt, ctx, dir.join("search"))),
                None => tracing::warn!("search: no data folder, so no index"),
            }
        }
        if !needed && let Some(svc) = self.service.take() {
            svc.quit();
            return;
        }
        if let Some(svc) = &self.service {
            svc.configure(service::Config {
                on: s.on,
                rate: s.rate_now(self.idle_since.map(|t| t.elapsed())),
                set_rate: s.rate(),
                max_disk: s.max_disk(),
                pause,
                sources: s.sources(),
            });
        }
        self.tick_saved(s);
    }

    /// The saved searches asked of the index when it is time, and their answer taken.
    fn tick_saved(&mut self, s: &SearchSettings) {
        let Some(svc) = &self.service else { return };
        let saved = self.saved.get_or_insert_with(kept_searches);
        if svc.read(|x| x.saved.is_some()) {
            let mut answer = None;
            svc.write(|x| answer = x.saved.take());
            if let Some((wanted, found)) = answer {
                self.news.extend(saved.answered(&wanted, &found));
            }
        }
        // Nothing new comes while the look for torrents is off.
        if s.on
            && let Some(wanted) = saved.due(s.adult, mdm_search::crawler::now())
        {
            svc.saved(wanted);
        }
    }

    /// What the saved searches found since the last call, as a notification says it.
    pub fn take_news(&mut self) -> Option<(String, String)> {
        let news = std::mem::take(&mut self.news);
        (!news.is_empty()).then(|| saved::told(&news))
    }

    /// DDM's connections go another way from now on: the DHT follows at once.
    pub fn network_changed(&self) {
        if let Some(svc) = &self.service {
            svc.network_changed();
        }
    }

    /// The lane open to the phones' searches while torrent search is on with its service
    /// started (closed, the window answers them, its refusals too).
    pub fn open_lane(&self, s: &SearchSettings, remote_on: bool, api_on: bool) {
        let asker = self
            .service
            .as_ref()
            .filter(|_| s.on && !self.sample)
            .map(Service::asker);
        self.lane.open(asker, s.adult, remote_on, api_on);
    }

    /// The tree's count beside its node: the index's torrents, once known.
    pub fn indexed(&self) -> Option<u64> {
        let svc = self.service.as_ref()?;
        let n = svc.read(|s| s.totals.torrents);
        (n > 0).then_some(n)
    }

    /// A paired device's (or the automation API's) torrent search question, answered on
    /// `reply` off the window's thread: 409's `search-off` while the crawl is off, so the phone
    /// can say where to turn it on.
    pub fn answer_remote(
        &mut self,
        cmd: &mdm_ipc::Command,
        s: &SearchSettings,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        reply: std::sync::mpsc::SyncSender<String>,
    ) {
        use mdm_ipc::api::search as codes;
        // A phone asks for it to be turned on: the computer asks the person (a notice); the
        // phone never turns it on itself.
        if let Some(device) = &cmd.search_ask_on {
            let started = if s.on {
                codes::ALREADY_ON
            } else {
                self.asked_on_by = Some(device.clone());
                ctx.request_repaint();
                codes::ASKED
            };
            let _ = reply.send(mdm_ipc::api::line(&mdm_ipc::api::SearchNowAnswer {
                started: started.into(),
                hash: None,
                minutes: None,
            }));
            return;
        }
        if !s.on {
            let _ = reply.send(remote::error(codes::OFF, "torrent search is off in DDM"));
            return;
        }
        if self.service.is_none()
            && let Some(dir) = mdm_ipc::data_dir()
        {
            self.service = Some(Service::start(rt, ctx, dir.join("search")));
        }
        let Some(svc) = &self.service else {
            let _ = reply.send(remote::error(
                codes::OFF,
                "torrent search has no index here",
            ));
            return;
        };
        if let Some(q) = &cmd.search {
            svc.remote(service::RemoteAsk::Search(q.clone(), s.adult), reply);
        } else if let Some(h) = &cmd.search_details {
            match remote::hash(h) {
                Some(h) => svc.remote(service::RemoteAsk::Details(h), reply),
                None => {
                    let _ = reply.send(remote::error(codes::BAD, "not an info hash"));
                }
            }
        } else if let Some(q) = &cmd.search_now {
            let _ = reply.send(remote::now(svc, q));
        }
    }

    /// The view in `rect` (English, the list's place); true when it asked the app for something
    /// ([`Search::take_asked`]).
    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        s: &SearchSettings,
        later: &crate::movies::Later,
    ) -> bool {
        let saved = self.saved.get_or_insert_with(kept_searches);
        let svc = self.service.as_ref();
        let asked = view::show(ui, rect, &mut self.view, s, svc, later, saved);
        let any = !asked.is_empty();
        self.asked.extend(asked);
        any
    }

    /// What the view asked of the app since the last call.
    pub fn take_asked(&mut self) -> Vec<SearchCmd> {
        std::mem::take(&mut self.asked)
    }

    /// The bytes the search sent and received since the last call (the data plan's usage).
    pub fn take_bytes(&mut self) -> u64 {
        let now = self
            .service
            .as_ref()
            .map_or(0, |s| s.read(|s| s.counters.bytes()));
        // A new service counts from zero.
        let used = now.saturating_sub(self.counted.min(now));
        self.counted = now;
        used
    }

    /// Made-up results for the screenshots (`/show search:sample`).
    pub fn show_sample(&mut self) {
        self.sample = true;
        self.view.load_sample(sample::results());
    }

    /// A loading state, made up (screenshots): `looking`, the sample's results on their way;
    /// `details`, its first result's details on their way and its swarm being asked.
    pub fn show_loading(&mut self, which: &str) {
        self.show_sample();
        if let Some(sm) = self.view.sample.as_mut() {
            if which == "looking" {
                sm.hits.clear();
                self.view.sample_looking = true;
            } else {
                sm.details.clear();
                self.view.sample_checking = true;
            }
        }
    }

    /// The service stopped (DDM closing): the crawl ends and its nodes are saved.
    pub fn stop(&mut self) {
        if let Some(s) = self.service.take() {
            s.quit();
        }
    }
}
