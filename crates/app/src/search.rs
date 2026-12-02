//! Torrent search (beyond IDM, crates/search): torrents DDM finds on the public BitTorrent DHT,
//! indexed on this computer, searched in a view of the main window (its node beside the
//! categories, as the Library's). Off until the person turns it on: nothing is asked of the
//! network before, and a search shows nothing until the person types one. DDM hosts nothing and
//! shares no index; it reads what the DHT's nodes say they track.
//!
//! Its parts: `service` (the crawler, the index and the searches on the app's runtime: the
//! window only reads what they last said), `view` (the view in the list's place: the search
//! bar, `filters`, `results`, `details`, the status line), `setup` (turning it on, its limits),
//! `menu` (its commands), `words`, `sample` (made-up results for the screenshots), `tests`.

mod details;
mod filters;
mod menu;
mod remote;
mod results;
mod sample;
mod service;
mod setup;
mod view;
mod words;

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use menu::{NodeCmd, SearchCmd, node_entries};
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
}

/// The share of the line it takes unless the person says otherwise: a sixth of a slow line.
pub const DEFAULT_RATE_KB: u64 = 16;
pub const MIN_RATE_KB: u64 = 4;
pub const MAX_RATE_KB: u64 = 1024;
pub const DEFAULT_DISK_MB: u64 = 1024;
pub const MIN_DISK_MB: u64 = 64;
pub const MAX_DISK_MB: u64 = 64 * 1024;

impl Default for SearchSettings {
    fn default() -> Self {
        SearchSettings {
            on: false,
            rate_kb: DEFAULT_RATE_KB,
            disk_mb: DEFAULT_DISK_MB,
            with_downloads: false,
            adult: false,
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
}

impl Search {
    /// At every tick: the service started while it is needed (the crawl on, the view shown
    /// lately), told the settings and why it must wait; stopped when it isn't.
    pub fn tick(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        s: &SearchSettings,
        pause: Option<Pause>,
        shown: bool,
    ) {
        if shown {
            self.shown_at = Some(Instant::now());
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
                rate: s.rate(),
                max_disk: s.max_disk(),
                pause,
            });
        }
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
    pub fn paint(&mut self, ui: &mut egui::Ui, rect: egui::Rect, s: &SearchSettings) -> bool {
        let asked = view::show(ui, rect, &mut self.view, s, self.service.as_ref());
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

    /// The service stopped (DDM closing): the crawl ends and its nodes are saved.
    pub fn stop(&mut self) {
        if let Some(s) = self.service.take() {
            s.quit();
        }
    }
}
