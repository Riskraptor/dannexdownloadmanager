//! Torrents the debrid service has already (#44, Options → Accounts' "Take torrents the service
//! already has from it"): a magnet link or a .torrent from any route (Add URL, the browser, the
//! clipboard, Add torrent's Download Now and Later, an RSS rule, a paired device) is asked about
//! first, at the first account whose service can say (`mdm_debrid::cache`). One it has goes
//! through it, as "Send torrents… to the first account" sends them all: ready at once, its files
//! over HTTP. Every other goes to peers as before.
//!
//! The window never waits: the answer comes beside it, and a torrent waits for it at most
//! [`CACHE_WAIT`] (then it goes to peers). Add torrent asks as soon as it has read the torrent,
//! so Download Now has its answer already.

use std::sync::{Arc, Mutex};

use mdm_debrid::ServiceKind;
use mdm_debrid::cache::Cached;

use super::torrent_cmds::remote_torrent_magnet;
use super::*;

/// The longest a torrent waits for the service's answer: past it, it goes to peers.
pub(super) const CACHE_WAIT: Duration = Duration::from_secs(3);

/// How long an answer is kept (a torrent added again soon isn't asked again).
const CACHE_KEPT: Duration = Duration::from_secs(600);

/// One question to the service, by info hash.
pub(super) struct CacheCheck {
    account: u64,
    service: ServiceKind,
    asked: Instant,
    answer: Arc<Mutex<Option<Cached>>>,
}

/// A torrent waiting for the service's answer.
pub(super) enum CacheWaiting {
    /// A magnet link from Add URL, the browser, the clipboard: Add torrent opens for it if the
    /// service hasn't it.
    Magnet { hash: String, source: String },
    /// Add torrent's Download Now or Later, or a torrent added unasked (RSS, a paired device).
    Add {
        hash: String,
        add: Box<crate::torrentdlg::TorrentAdd>,
        preexisting: Option<bool>,
    },
}

/// Where a torrent goes, as the answer stands.
#[derive(Debug, PartialEq)]
enum Route {
    /// Through the service: its account, and AllDebrid's id for it (the check added it).
    Service {
        account: u64,
        service: ServiceKind,
        transfer: Option<String>,
    },
    Peers,
    Wait,
}

/// A torrent through a debrid account (`add_remote_torrent_at`): its account, its id there when
/// sent already, and whether the service had it already.
pub(super) struct Through {
    pub(super) account: u64,
    pub(super) service: ServiceKind,
    pub(super) transfer: Option<String>,
    pub(super) cached: bool,
    /// The files ticked of a torrent of several (path, size); None: all.
    pub(super) wanted: Option<Vec<(String, u64)>>,
}

impl App {
    /// The account torrents are asked about at: Options → Accounts' choice on, with an account
    /// whose service can say. Not when every torrent goes to the first account anyway.
    pub(super) fn cache_account(&self) -> Option<(u64, ServiceKind)> {
        (self.settings.debrid_on && self.settings.debrid_cached && !self.settings.debrid_torrents)
            .then(|| self.debrid.cache_account())
            .flatten()
    }

    /// Ask the service about `magnet` (its info hash `hash`) unless it was asked already.
    pub(super) fn ask_cache(&mut self, hash: &str, magnet: &url::Url) {
        let Some((account, service)) = self.cache_account() else {
            return;
        };
        if self
            .cache_checks
            .get(hash)
            .is_some_and(|c| c.account == account)
        {
            return;
        }
        let answer = Arc::new(Mutex::new(None));
        let (debrid, magnet, slot, ctx) = (
            self.debrid.clone(),
            magnet.clone(),
            answer.clone(),
            self.ui_ctx.clone(),
        );
        let label = hash.to_owned();
        self.rt.spawn(async move {
            let c = debrid.cached(account, &magnet, CACHE_WAIT).await;
            tracing::info!(
                hash = %label,
                "debrid: {} {}",
                service.name(),
                match &c {
                    Cached::Yes { .. } => "has the torrent already",
                    Cached::No => "hasn't the torrent: it goes to peers",
                    Cached::Unknown => "couldn't say in time: the torrent goes to peers",
                }
            );
            *slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(c);
            ctx.request_repaint();
        });
        self.cache_checks.insert(
            hash.to_owned(),
            CacheCheck {
                account,
                service,
                asked: Instant::now(),
                answer,
            },
        );
    }

    /// Where torrent `hash` goes now. Through the service, AllDebrid's id is taken from the
    /// check: a second torrent of the same hash is sent anew.
    fn cache_route(&mut self, hash: &str) -> Route {
        let Some(c) = self.cache_checks.get(hash) else {
            return Route::Peers;
        };
        let mut answer = c
            .answer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        route(&mut answer, c.asked.elapsed(), c.account, c.service)
    }

    /// A magnet link (Add URL, the browser, the clipboard) before Add torrent opens for it:
    /// true when it is taken, through the service or waiting for its answer; false: it goes to
    /// peers as before.
    pub(super) fn magnet_to_cache(&mut self, source: &str, ctx: &egui::Context) -> bool {
        if self.cache_account().is_none() {
            return false;
        }
        let Some(magnet) = mdm_torrent::Source::magnet(source).and_then(|s| match s {
            mdm_torrent::Source::Magnet(m) => url::Url::parse(&m).ok(),
            mdm_torrent::Source::File(_) => None,
        }) else {
            return false;
        };
        let Some(hash) = mdm_debrid::cache::info_hash(&magnet) else {
            return false;
        };
        if self.torrent_hashes().contains(&hash) {
            // Added already: Add torrent says so, as it always did.
            return false;
        }
        self.ask_cache(&hash, &magnet);
        match self.cache_route(&hash) {
            Route::Service {
                account,
                service,
                transfer,
            } => {
                let dir = self
                    .settings
                    .category_dir(Category::Torrents, &self.downloads);
                let through = Through {
                    account,
                    service,
                    transfer,
                    cached: true,
                    wanted: None,
                };
                self.add_remote_torrent_at(through, magnet, dir, Category::Torrents, true, None);
                self.show_window(ctx);
                true
            }
            Route::Wait => {
                self.cache_waiting.push(CacheWaiting::Magnet {
                    hash,
                    source: source.to_owned(),
                });
                true
            }
            Route::Peers => false,
        }
    }

    /// Add torrent's Download Now or Later (or a torrent added unasked): taken through the service
    /// when it has the torrent, or kept until its answer (None); given back to go to peers. Some
    /// of its files chosen: peers (the service fetches a torrent whole).
    pub(super) fn add_to_cache(
        &mut self,
        add: crate::torrentdlg::TorrentAdd,
        preexisting: Option<bool>,
    ) -> Option<crate::torrentdlg::TorrentAdd> {
        if self.cache_account().is_none() || !every_file(&add) {
            return Some(add);
        }
        let Some(magnet) = remote_torrent_magnet(&add.meta) else {
            return Some(add);
        };
        let hash = mdm_debrid::cache::info_hash(&magnet)
            .unwrap_or_else(|| add.meta.info_hash.to_ascii_lowercase());
        self.ask_cache(&hash, &magnet);
        match self.cache_route(&hash) {
            Route::Service {
                account,
                service,
                transfer,
            } => {
                let through = Through {
                    account,
                    service,
                    transfer,
                    cached: true,
                    wanted: None,
                };
                // Its place is the magnet's name there: looked at again beside the window.
                self.add_remote_torrent_at(
                    through,
                    magnet,
                    add.dir.clone(),
                    add.category,
                    add.start_now,
                    None,
                );
                // As through an account chosen for all torrents (`add_torrent_with`).
                if let Some(item) = self.items.last_mut() {
                    item.rename_on_complete = add.name;
                }
                None
            }
            Route::Wait => {
                self.cache_waiting.push(CacheWaiting::Add {
                    hash,
                    add: Box::new(add),
                    preexisting,
                });
                None
            }
            Route::Peers => Some(add),
        }
    }

    /// Every frame: torrents whose answer came (or waited long enough) go on; Add torrent's
    /// torrent is asked about once read (not at AllDebrid: its check adds the torrent to the
    /// account, so it is asked at Download Now only); answers no longer needed go, with a torrent
    /// AllDebrid's check added and nothing took.
    pub(super) fn cache_tick(&mut self, ctx: &egui::Context) {
        if let Some((hash, magnet)) = self
            .torrent_dlg
            .as_ref()
            .and_then(|d| d.meta())
            .filter(|_| {
                self.cache_account()
                    .is_some_and(|(_, s)| s != ServiceKind::AllDebrid)
            })
            .and_then(|m| {
                let magnet = remote_torrent_magnet(m)?;
                Some((mdm_debrid::cache::info_hash(&magnet)?, magnet))
            })
        {
            self.ask_cache(&hash, &magnet);
        }
        if !self.cache_waiting.is_empty() {
            let waiting = std::mem::take(&mut self.cache_waiting);
            let mut still = Vec::new();
            for w in waiting {
                let hash = match &w {
                    CacheWaiting::Magnet { hash, .. } | CacheWaiting::Add { hash, .. } => hash,
                };
                let answered = self.cache_checks.get(hash).is_none_or(|c| {
                    c.asked.elapsed() >= CACHE_WAIT
                        || c.answer
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .is_some()
                });
                if !answered {
                    still.push(w);
                    continue;
                }
                match w {
                    // Asked again with its answer: through the service, or Add torrent opens.
                    CacheWaiting::Magnet { source, .. } => {
                        self.open_torrent_dialog_with(Some(source), None, ctx);
                    }
                    CacheWaiting::Add {
                        add, preexisting, ..
                    } => {
                        if let Some(add) = self.add_to_cache(*add, preexisting) {
                            self.add_torrent_here(add, preexisting);
                        }
                    }
                }
            }
            // Those that came meanwhile (a magnet asked again waits no more: it has its answer).
            still.append(&mut self.cache_waiting);
            self.cache_waiting = still;
            if !self.cache_waiting.is_empty() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        // Old answers go; a torrent AllDebrid's check added that nothing took is taken off the
        // account's list.
        let old: Vec<String> = self
            .cache_checks
            .iter()
            .filter(|(_, c)| c.asked.elapsed() > CACHE_KEPT)
            .map(|(h, _)| h.clone())
            .collect();
        for hash in old {
            let Some(c) = self.cache_checks.remove(&hash) else {
                continue;
            };
            let left = match c
                .answer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                Some(Cached::Yes {
                    transfer: Some(t), ..
                }) => t,
                _ => continue,
            };
            let debrid = self.debrid.clone();
            self.rt.spawn(async move {
                if let Err(e) = debrid.discard(c.account, &left).await {
                    tracing::info!("debrid: a checked torrent stayed on the account's list: {e:?}");
                }
            });
        }
    }
}

/// Where a torrent goes by the answer so far, `waited` after it was asked: through `account` when
/// the service has it (AllDebrid's id taken: one torrent goes there with it); to peers when it
/// hasn't, couldn't say, or hasn't answered within [`CACHE_WAIT`]; else it waits.
fn route(
    answer: &mut Option<Cached>,
    waited: Duration,
    account: u64,
    service: ServiceKind,
) -> Route {
    match answer.as_mut() {
        Some(Cached::Yes { transfer }) => Route::Service {
            account,
            service,
            transfer: transfer.take(),
        },
        Some(_) => Route::Peers,
        None if waited < CACHE_WAIT => Route::Wait,
        None => Route::Peers,
    }
}

/// Whether `add` takes every file of its torrent (none unticked in Add torrent).
pub(super) fn every_file(add: &crate::torrentdlg::TorrentAdd) -> bool {
    add.files.as_ref().is_none_or(|chosen| {
        let chosen = crate::torrents::chosen_set(Some(chosen)).unwrap_or_default();
        let mut files = add.meta.files.iter().enumerate();
        files.all(|(i, f)| f.padding || chosen.contains(&i))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torrent_goes_where_the_answer_says_and_waits_no_longer() {
        let ad = ServiceKind::AllDebrid;
        let through = |transfer: Option<&str>| Route::Service {
            account: 7,
            service: ad,
            transfer: transfer.map(str::to_owned),
        };
        let now = Duration::ZERO;
        // The service has it: through it, with the id its check added, once.
        let mut yes = Some(Cached::Yes {
            transfer: Some("42".into()),
        });
        assert_eq!(route(&mut yes, now, 7, ad), through(Some("42")));
        assert_eq!(route(&mut yes, now, 7, ad), through(None));
        // It hasn't, or couldn't say: peers, at once.
        for mut answer in [Some(Cached::No), Some(Cached::Unknown)] {
            assert_eq!(route(&mut answer, now, 7, ad), Route::Peers);
        }
        // No answer yet: it waits, never past CACHE_WAIT.
        assert_eq!(
            route(&mut None, Duration::from_millis(400), 7, ad),
            Route::Wait
        );
        assert_eq!(route(&mut None, CACHE_WAIT, 7, ad), Route::Peers);
    }
}
