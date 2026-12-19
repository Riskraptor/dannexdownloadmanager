//! The app's one torrent session (`Host`): started on first use as Torrent settings say,
//! stopped when idle, and the torrent actions done on it (Recheck, Add trackers, the Files
//! tab's choices, a finished torrent's rename).

use super::*;

/// How the torrent session is held to the network adapter as it is (#35, #143): None without
/// one chosen; else why torrents can't start (it isn't connected).
pub fn route_bind(route: &mdm_engine::Route) -> Result<Option<mdm_torrent::Bind>, String> {
    mdm_torrent::Bind::through(route).map_err(|_| {
        crate::i18n::fmt(
            // i18n: an error: the network adapter chosen in Options (a VPN's, usually) is off or gone; {adapter} its name
            crate::i18n::t("the network adapter {adapter} is not connected"),
            &[("adapter", route.label().unwrap_or_default())],
        )
    })
}

/// The settings the next torrent session starts with, as Torrent settings say (None: they ask for
/// a proxy there isn't, `Settings::torrent_config`, or DDM has no folder for its data).
pub fn wanted_config(settings: &crate::settings::Settings) -> Option<Config> {
    settings.torrent_config(state_dir()?)
}

/// The most torrents whose met peers wait for their first start (`Host::met_peers`).
pub(super) const MET_KEPT: usize = 64;

/// The app's one session, started on first use, as Torrent settings say (`set_config`); it
/// stops when no torrent needs it (`stop_if_idle`), and a new one takes the settings of then.
#[derive(Clone)]
pub struct Host {
    pub(super) cell: Arc<tokio::sync::Mutex<Option<Arc<Torrents>>>>,
    /// The settings the next session starts with (None: they can't be met, see
    /// Settings::torrent_config) and those of the one running.
    pub(super) wanted: Arc<Mutex<Option<Config>>>,
    pub(super) running: Arc<Mutex<Option<Running>>>,
    /// How connections leave this computer now (`own_route`; a test's own).
    pub(super) route: Arc<dyn Fn() -> mdm_engine::Route + Send + Sync>,
    /// DDM is closing (`shutdown`): no session starts any more.
    pub(super) closed: Arc<std::sync::atomic::AtomicBool>,
    /// The global cap (D-012), bytes/s: every torrent together stays under it (`set_cap`).
    pub(super) cap: Arc<Mutex<Option<u64>>>,
    /// Torrent settings' upload limit for all torrents together, bytes/s (`set_upload`).
    pub(super) upload: Arc<Mutex<Option<u64>>>,
    /// Torrent settings' "Also ask torrent cache websites" (`set_cache`).
    pub(super) cache: Arc<std::sync::atomic::AtomicBool>,
    /// The torrents an action is busy with (`act`): taken out of the session and added again,
    /// or paused a moment. Their `Run` shows them checking meanwhile.
    pub(super) busy: Arc<Mutex<HashSet<String>>>,
    /// What each finished action says, by info hash, for its event log (`take_outcomes`).
    pub(super) outcomes: Arc<Mutex<Vec<Outcome>>>,
    /// The peers a magnet's file list came from (`Meta::peers`), by info hash, until its first
    /// start takes them (`met_peers`): its download asks them first instead of waiting for
    /// the trackers and the DHT to name peers again.
    pub(super) met: Arc<Mutex<std::collections::HashMap<String, Vec<std::net::SocketAddr>>>>,
    /// Files chosen in the Files tab, by info hash, while a choice is being applied: there, the
    /// next one waiting (only the latest: a click after a click replaces it). A torrent never
    /// shows busy for it, so the next click isn't refused while one is applied.
    pub(super) choosing: Arc<Mutex<std::collections::HashMap<String, Option<Choice>>>>,
    /// What each torrent's trackers said when last asked (`scrapes`), by info hash.
    pub(super) scrapes: Arc<Mutex<std::collections::HashMap<String, super::Scraped>>>,
    /// How many others share each finished torrent (`others`), by info hash.
    pub(super) others: Arc<Mutex<std::collections::HashMap<String, super::scrapes::Others>>>,
}

/// How the session running was started: its settings, and the network adapter it is held to.
pub(super) type Running = (Config, mdm_engine::Route);

/// A Files tab choice waiting (`Host::choose`): the torrent as the list has it, its files, and
/// whether it is held paused.
pub(super) type Choice = (TorrentSpec, Vec<usize>, bool);

/// A torrent action (#39): the list's right-click menu (Torrent), or the Files tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Read and check every piece again.
    Recheck,
    /// Ask the trackers for peers again now.
    Reannounce,
    /// Trackers to add, by address (kept in its .torrent, `torrent_file`).
    AddTrackers(Vec<String>),
    /// Its trackers from now on, all of them (the Trackers window).
    SetTrackers(Vec<String>),
    /// Share it, finished (`Torrents::share`): only when its files are all there.
    Share,
    /// The files to download from now on (indexes into the torrent's list); `pause`: it isn't
    /// running in the list (stopped, or finished and shared), so it is held paused, not left to
    /// fetch the files out of sight.
    Choose { files: Vec<usize>, pause: bool },
}

/// A finished action: on which torrent, what was asked, and what it did or why it couldn't.
pub struct Outcome {
    pub hash: String,
    pub act: Act,
    pub res: Result<Done, String>,
}

/// What a finished action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// The check started (the app notes what it found once it ends).
    Rechecking,
    Reannounced,
    /// How many trackers it has now that it hadn't, and the other way round.
    Trackers {
        added: usize,
        removed: usize,
    },
    Chosen,
    Shared,
    /// Not shared: files of it are gone or changed.
    NotWhole,
}

impl Host {
    /// `wanted`: the settings the first session starts with ([`wanted_config`]), known from the
    /// start: the magnet link that opened DDM starts one at once.
    pub fn new(wanted: Option<Config>) -> Self {
        Host {
            cell: Arc::new(tokio::sync::Mutex::new(None)),
            wanted: Arc::new(Mutex::new(wanted)),
            running: Arc::new(Mutex::new(None)),
            route: Arc::new(crate::settings::own_route),
            closed: Default::default(),
            cap: Arc::new(Mutex::new(None)),
            upload: Arc::new(Mutex::new(None)),
            cache: Default::default(),
            busy: Arc::new(Mutex::new(HashSet::new())),
            outcomes: Arc::new(Mutex::new(Vec::new())),
            met: Default::default(),
            choosing: Default::default(),
            scrapes: Default::default(),
            others: Default::default(),
        }
    }

    /// Keep the peers `hash`'s file list came from for its first start (`Run::start`). None
    /// (a .torrent file is read, not asked for): nothing kept.
    pub fn met_peers(&self, hash: &str, peers: &[std::net::SocketAddr]) {
        if !peers.is_empty() {
            let mut met = self.met.lock().unwrap();
            // Torrents added "Later" and never started keep theirs no longer than this.
            if met.len() >= MET_KEPT {
                met.clear();
            }
            met.insert(hash.to_owned(), peers.to_vec());
        }
    }

    /// The peers kept for `hash`'s first start, taken.
    pub(super) fn take_met(&self, hash: &str) -> Vec<std::net::SocketAddr> {
        self.met.lock().unwrap().remove(hash).unwrap_or_default()
    }

    /// Do `act` on `spec`'s torrent, in the background; its outcome comes back through
    /// `take_outcomes`. `known`: the list's torrents (for a session it starts).
    pub fn act(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        spec: &TorrentSpec,
        act: Act,
    ) {
        if let Act::Choose { files, pause } = act {
            self.choose(rt, known, spec, files, pause);
            return;
        }
        let (host, spec) = (self.clone(), spec.clone());
        self.busy.lock().unwrap().insert(spec.hash.clone());
        rt.spawn(async move {
            let res = host.act_now(known, &spec, act.clone()).await;
            host.busy.lock().unwrap().remove(&spec.hash);
            host.outcomes.lock().unwrap().push(Outcome {
                hash: spec.hash,
                act,
                res,
            });
        });
    }

    /// Files chosen in the Files tab (`Act::Choose`), applied one choice at a time per torrent:
    /// the clicks made meanwhile come down to the last one (holding the torrent paused if any
    /// of them asked), each applied choice's outcome reported.
    pub(super) fn choose(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        spec: &TorrentSpec,
        files: Vec<usize>,
        pause: bool,
    ) {
        let hash = spec.hash.clone();
        {
            let mut choosing = self.choosing.lock().unwrap();
            if let Some(next) = choosing.get_mut(&hash) {
                let pause = pause || next.as_ref().is_some_and(|n| n.2);
                *next = Some((spec.clone(), files, pause));
                return;
            }
            choosing.insert(hash.clone(), Some((spec.clone(), files, pause)));
        }
        let host = self.clone();
        rt.spawn(async move {
            loop {
                let next = host
                    .choosing
                    .lock()
                    .unwrap()
                    .get_mut(&hash)
                    .and_then(Option::take);
                let Some((spec, files, pause)) = next else {
                    host.choosing.lock().unwrap().remove(&hash);
                    break;
                };
                let act = Act::Choose {
                    files: files.clone(),
                    pause,
                };
                let res = host.choose_now(known.clone(), &spec, files, pause).await;
                host.outcomes.lock().unwrap().push(Outcome {
                    hash: hash.clone(),
                    act,
                    res,
                });
            }
        });
    }

    /// One Files tab choice (`choose`): the session follows it now; one not in the session
    /// waits for its next start (`Run::start` adds it with the list's files), unless it gains
    /// files and isn't running in the list (`pause`): it is added paused then, so the list
    /// shows what is missing, and nothing downloads out of sight.
    pub(super) async fn choose_now(
        &self,
        known: HashSet<String>,
        spec: &TorrentSpec,
        files: Vec<usize>,
        pause: bool,
    ) -> Result<Done, String> {
        let err = |e: mdm_torrent::TorrentError| crate::errors::torrent(&e);
        let hash = spec.hash.as_str();
        let t = match self.get() {
            Some(t) => t,
            None if pause => self.session(known).await?,
            None => return Ok(Done::Chosen),
        };
        if !t.has(hash) {
            if pause {
                let file = torrent_file(hash).ok_or(crate::i18n::t("no data folder"))?;
                let bytes = std::fs::read(&file)
                    .map_err(|_| crate::i18n::t("the .torrent file kept for it is gone"))?;
                t.add(&bytes, &spec.folder, Some(files), Vec::new(), true)
                    .await
                    .map_err(err)?;
            }
            return Ok(Done::Chosen);
        }
        t.choose(hash, &files.into_iter().collect())
            .await
            .map_err(err)?;
        if pause {
            if t.stats(hash).is_ok_and(|s| s.phase == Phase::Finished) {
                t.remove(hash).await.map_err(err)?;
            } else {
                t.pause(hash).await.map_err(err)?;
            }
        }
        Ok(Done::Chosen)
    }

    pub(super) async fn act_now(
        &self,
        known: HashSet<String>,
        spec: &TorrentSpec,
        act: Act,
    ) -> Result<Done, String> {
        let err = |e: mdm_torrent::TorrentError| crate::errors::torrent(&e);
        let hash = spec.hash.as_str();
        match act {
            Act::AddTrackers(more) => {
                self.retrack(hash, spec, |b| mdm_torrent::trackers::add(b, &more))
                    .await
            }
            Act::SetTrackers(all) => {
                self.retrack(hash, spec, |b| mdm_torrent::trackers::set(b, &all))
                    .await
            }
            Act::Recheck => {
                let t = self.session(known).await?;
                let file = torrent_file(hash).ok_or(crate::i18n::t("no data folder"))?;
                let bytes = std::fs::read(&file)
                    .map_err(|_| crate::i18n::t("the .torrent file kept for it is gone"))?;
                if t.has(hash) {
                    // The files the list has chosen, whatever the session had.
                    t.readd_with(hash, &bytes, true, spec.files.clone())
                        .await
                        .map_err(err)?;
                } else {
                    // Not in the session: added paused, which checks what is there, all of it.
                    t.forget_pieces(hash);
                    t.add(&bytes, &spec.folder, spec.files.clone(), Vec::new(), true)
                        .await
                        .map_err(err)?;
                }
                Ok(Done::Rechecking)
            }
            Act::Reannounce => {
                if let Some(t) = self.get().filter(|t| t.has(hash)) {
                    t.reannounce(hash).await.map_err(err)?;
                }
                Ok(Done::Reannounced)
            }
            Act::Share => {
                let t = self.session(known).await?;
                let file = torrent_file(hash).ok_or(crate::i18n::t("no data folder"))?;
                let bytes = std::fs::read(&file)
                    .map_err(|_| crate::i18n::t("the .torrent file kept for it is gone"))?;
                let on = t
                    .share(&bytes, &spec.folder, spec.files.clone())
                    .await
                    .map_err(err)?;
                Ok(if on { Done::Shared } else { Done::NotWhole })
            }
            Act::Choose { files, pause } => self.choose_now(known, spec, files, pause).await,
        }
    }

    /// The .torrent kept for it changed by `change` (its trackers), and the running session's
    /// copy with it, with the files the list has chosen; a session isn't started for it (the
    /// next one adds it from the file).
    async fn retrack(
        &self,
        hash: &str,
        spec: &TorrentSpec,
        change: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<Done, String> {
        let err = |e: mdm_torrent::TorrentError| crate::errors::torrent(&e);
        let file = torrent_file(hash).ok_or(crate::i18n::t("no data folder"))?;
        let bytes = std::fs::read(&file)
            .map_err(|_| crate::i18n::t("the .torrent file kept for it is gone"))?;
        let with = change(&bytes).ok_or_else(|| err(mdm_torrent::TorrentError::NotATorrent))?;
        let (had, has) = (
            mdm_torrent::trackers::listed(&bytes),
            mdm_torrent::trackers::listed(&with),
        );
        if with != bytes {
            save_torrent(hash, &with).map_err(|e| e.to_string())?;
            if let Some(t) = self.get().filter(|t| t.has(hash)) {
                t.readd_with(hash, &with, false, spec.files.clone())
                    .await
                    .map_err(err)?;
            }
        }
        Ok(Done::Trackers {
            added: has.iter().filter(|t| !had.contains(t)).count(),
            removed: had.iter().filter(|t| !has.contains(t)).count(),
        })
    }

    /// Whether an action is busy with this torrent.
    pub fn busy(&self, hash: &str) -> bool {
        self.busy.lock().unwrap().contains(hash)
    }

    /// Rename a finished torrent's file or folder on disk through the host's busy guard.
    ///
    /// Returns `Err(hold)` when another host action is currently busy with `spec.hash` so the
    /// caller can retry on a later tick. When `keep_sharing` is on:
    /// - a renamed multi-file folder torrent is re-attached at the new folder with its saved
    ///   piece bitmap, rate limits and piece order;
    /// - if the rename fails after detaching, the torrent is re-attached at `spec.folder` so
    ///   sharing does not stop.
    #[allow(clippy::too_many_arguments)]
    pub fn rename_finished(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        spec: &TorrentSpec,
        from: PathBuf,
        initial_to: PathBuf,
        hold: Option<mdm_engine::naming::Reservation>,
        is_dir: bool,
        keep_sharing: bool,
        tx: std::sync::mpsc::Sender<(Result<PathBuf, String>, Option<String>)>,
    ) -> Result<(), Option<mdm_engine::naming::Reservation>> {
        {
            let mut busy = self.busy.lock().unwrap();
            if busy.contains(&spec.hash) {
                return Err(hold);
            }
            busy.insert(spec.hash.clone());
        }
        let (host, spec) = (self.clone(), spec.clone());
        rt.spawn(async move {
            let mut sharing_error: Option<String> = None;
            let session = if keep_sharing && is_dir {
                match host.session(known).await {
                    Ok(t) => Some(t),
                    Err(e) => {
                        sharing_error = Some(e);
                        None
                    }
                }
            } else {
                host.get()
            };
            let detached = match &session {
                Some(t) => t.detach(&spec.hash).await.ok().flatten(),
                None => None,
            };
            let mut res = crate::deferred_rename::rename_entry_io(&from, &initial_to);
            for _ in 1..6 {
                match &res {
                    Ok(()) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => break,
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                        res = crate::deferred_rename::rename_entry_io(&from, &initial_to);
                    }
                }
            }
            let final_res = match res {
                Ok(()) => {
                    drop(hold);
                    Ok(initial_to)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    crate::deferred_rename::rename_reserved_or_number(
                        &from, initial_to, hold, is_dir,
                    )
                    .map_err(|e| e.to_string())
                }
                Err(e) => {
                    drop(hold);
                    Err(e.to_string())
                }
            };
            let reattach_at = match &final_res {
                Ok(actual_to) if is_dir => Some(actual_to.as_path()),
                Err(_) if detached.is_some() => Some(spec.folder.as_path()),
                _ => None,
            };
            if keep_sharing
                && let Some(t) = &session
                && let Some(folder) = reattach_at
            {
                let bytes = match torrent_file(&spec.hash) {
                    None => Err(crate::i18n::t("no data folder").to_owned()),
                    Some(file) => std::fs::read(&file).map_err(|_| {
                        crate::i18n::t("the .torrent file kept for it is gone").to_owned()
                    }),
                };
                match bytes {
                    Ok(bytes) => {
                        if let Err(e) = t
                            .attach(&spec.hash, &bytes, folder, spec.files.clone(), detached)
                            .await
                        {
                            sharing_error = Some(crate::errors::torrent(&e));
                        }
                    }
                    Err(why) => sharing_error = Some(why),
                }
            }
            host.busy.lock().unwrap().remove(&spec.hash);
            let _ = tx.send((final_res, sharing_error));
        });
        Ok(())
    }

    /// The finished actions' outcomes since last asked, by info hash.
    pub fn take_outcomes(&self) -> Vec<Outcome> {
        std::mem::take(&mut *self.outcomes.lock().unwrap())
    }

    /// Torrent settings' upload limit for all torrents (None: unlimited), for the session.
    /// Cheap: called each frame, as `set_cap`; a session that starts takes it at once.
    pub fn set_upload(&self, rate: Option<u64>) {
        *self.upload.lock().unwrap() = rate;
        if let Some(t) = self.get() {
            t.set_upload_limit(rate);
        }
    }

    /// Torrent settings' "Also ask torrent cache websites", for the session's next magnet
    /// lookups: off stops them asking at once, no new session needed. Cheap: called each frame,
    /// as `set_upload`; a session that starts takes it at once.
    pub fn set_cache(&self, on: bool) {
        self.cache.store(on, std::sync::atomic::Ordering::Relaxed);
        if let Some(t) = self.get() {
            t.set_cache(on);
        }
    }

    /// The torrents' share of the global cap now (None: off), for the session's download limit:
    /// torrents together stay under it (`App::apply_global_limit` splits the cap with file
    /// downloads). Cheap: called each frame; the session's limit changes only when it
    /// differs (`Torrents::set_download_limit`), and a session that starts takes it at once.
    pub fn set_cap(&self, rate: Option<u64>) {
        *self.cap.lock().unwrap() = rate;
        if let Some(t) = self.get() {
            t.set_download_limit(rate);
        }
    }

    /// The settings for the next session (Torrent settings changed, or at start). Encryption
    /// holds at once in the one running, for the connections made from now on: it needn't start
    /// again for it.
    pub fn set_config(&self, cfg: Option<Config>) {
        if let (Some(cfg), Some(t)) = (&cfg, self.get()) {
            t.set_encryption(cfg.encryption);
            if let Some((running, _)) = self.running.lock().unwrap().as_mut() {
                running.encryption = cfg.encryption;
            }
        }
        *self.wanted.lock().unwrap() = cfg;
    }

    /// The session if it already runs.
    pub fn get(&self) -> Option<Arc<Torrents>> {
        self.cell.try_lock().ok().and_then(|s| s.clone())
    }

    /// Whether the running session was started with other settings than those wanted now.
    pub fn settings_changed(&self) -> bool {
        self.get().is_some()
            && self.running.lock().unwrap().as_ref().map(|(cfg, _)| cfg)
                != self.wanted.lock().unwrap().as_ref()
    }

    /// The session, started if needed. `known`: the torrents the list has (the rest of what
    /// the session restores is forgotten).
    pub async fn session(&self, known: HashSet<String>) -> Result<Arc<Torrents>, String> {
        let mut cell = self.cell.lock().await;
        if let Some(t) = cell.as_ref() {
            return Ok(t.clone());
        }
        let (t, running) = self.start_held().await?;
        for hash in t.hashes() {
            if known.contains(&hash) {
                let _ = t.pause(&hash).await;
            } else {
                let _ = t.remove(&hash).await;
            }
        }
        t.set_download_limit(*self.cap.lock().unwrap());
        t.set_upload_limit(*self.upload.lock().unwrap());
        t.set_cache(self.cache.load(std::sync::atomic::Ordering::Relaxed));
        let t = Arc::new(t);
        *cell = Some(t.clone());
        *self.running.lock().unwrap() = Some(running);
        Ok(t)
    }

    /// A new session, held to the network adapter as it is once it runs. The adapter can change
    /// while one starts (a VPN that comes up or goes down): its sockets were bound as things were
    /// before, so it is stopped, unused, and another one started.
    async fn start_held(&self) -> Result<(Torrents, Running), String> {
        loop {
            let route = (self.route)();
            let bind = route_bind(&route)?;
            if self.closed.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::errors::torrent(&mdm_torrent::TorrentError::Stopped));
            }
            let mut cfg = self.wanted.lock().unwrap().clone().ok_or_else(|| {
                if state_dir().is_none() {
                    // i18n: an error: the app has no folder for its torrent data
                    return crate::i18n::t("no data folder for torrents").to_owned();
                }
                // i18n: an error: Torrent settings ask for the proxy, and Options → Proxy / Socks has no SOCKS5 one
                crate::i18n::t(
                    "Torrent settings say to use the proxy, but Proxy / Socks has no SOCKS5 proxy",
                )
                .to_owned()
            })?;
            cfg.bind = bind;
            let started = Torrents::start(cfg.clone()).await;
            if (self.route)() != route {
                tracing::info!("torrents: the network adapter changed meanwhile: starting again");
                if let Ok(t) = started {
                    t.stop().await;
                }
                continue;
            }
            let t = started.map_err(|e| {
                crate::i18n::fmt(
                    // i18n: an error, with the reason
                    crate::i18n::t("torrents could not start: {error}"),
                    &[("error", &e.to_string())],
                )
            })?;
            return Ok((t, (cfg, route)));
        }
    }

    /// A torrent's file list (`Torrents::metadata`), from the session, started if needed. A
    /// session stopped meanwhile (the network adapter changed) ends the look-up with it: asked
    /// again of the next one. The error says whether it only took too long (no peer answered).
    pub async fn metadata(
        &self,
        known: HashSet<String>,
        src: &mdm_torrent::Source,
        wait: std::time::Duration,
        lookup: Option<&mdm_torrent::Lookup>,
    ) -> Result<mdm_torrent::Meta, (String, bool)> {
        use mdm_torrent::TorrentError as E;
        loop {
            let t = self.session(known.clone()).await.map_err(|e| (e, false))?;
            match t.metadata(src, wait, lookup).await {
                Err(E::Stopped) if !self.closed.load(std::sync::atomic::Ordering::Relaxed) => {
                    // The stopped session is taken out of the cell before it is stopped: the
                    // next turn never finds it again.
                }
                Err(e) => {
                    let late = matches!(e, E::MetadataTimeout);
                    return Err((crate::errors::torrent(&e), late));
                }
                Ok(meta) => return Ok(meta),
            }
        }
    }

    /// The session taken out (the next one starts anew); None when none runs, or one is starting.
    fn take(&self) -> Option<Arc<Torrents>> {
        let t = self.cell.try_lock().ok()?.take()?;
        *self.running.lock().unwrap() = None;
        Some(t)
    }

    /// Stop the session now, whatever it is doing (the network adapter changed, #35: its sockets
    /// were bound to the one before, or to none). The next one starts as things are then.
    pub fn stop_now(&self, rt: &tokio::runtime::Handle) {
        if let Ok(mut cell) = self.cell.try_lock() {
            let t = cell.take();
            *self.running.lock().unwrap() = None;
            drop(cell);
            if let Some(t) = t {
                rt.spawn(async move { t.stop().await });
            }
            return;
        }
        // One is starting: waited for, and stopped unless it started on the adapter as it is now
        // (`start_held` looks once more as it ends).
        let host = self.clone();
        rt.spawn(async move {
            let mut cell = host.cell.lock().await;
            let held = host
                .running
                .lock()
                .unwrap()
                .as_ref()
                .map(|(_, r)| r.clone());
            if held.is_none_or(|r| r == (host.route)()) {
                return;
            }
            let t = cell.take();
            *host.running.lock().unwrap() = None;
            drop(cell);
            if let Some(t) = t {
                t.stop().await;
            }
        });
    }

    /// Stop the session as DDM exits, waiting for it (5 s at most): each torrent's pieces are
    /// saved for the next start (`Torrents::stop`). Ending the process without it lost what came
    /// since librqbit's last write of them (up to 16 MiB a torrent, fetched again).
    pub fn shutdown(&self, rt: &tokio::runtime::Handle) {
        self.closed
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let Some(t) = self.take() else {
            return;
        };
        let rt = rt.clone();
        // On a thread of its own: blocking on the runtime from inside it (a headless run) isn't
        // allowed.
        let stop = std::thread::Builder::new()
            .name("torrents-stop".into())
            .spawn(move || {
                rt.block_on(async {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), t.stop()).await;
                })
            });
        // No thread for it (the system out of memory): the torrents end with the process.
        if let Ok(stop) = stop {
            let _ = stop.join();
        }
    }

    /// Stop the session when no torrent needs it (`idle`) and Torrent settings say so, or its
    /// settings changed: it stops listening, and the next one starts with the new ones.
    pub fn stop_if_idle(&self, rt: &tokio::runtime::Handle, idle: bool, stop_idle: bool) {
        if !idle || !(stop_idle || self.settings_changed()) {
            return;
        }
        if let Some(t) = self.take() {
            rt.spawn(async move { t.stop().await });
        }
    }

    /// Stop sharing these finished torrents: out of the session, their files stay.
    pub fn stop_sharing(&self, rt: &tokio::runtime::Handle, hashes: Vec<String>) {
        let Some(t) = self.get().filter(|_| !hashes.is_empty()) else {
            return;
        };
        rt.spawn(async move {
            for h in hashes {
                let _ = t.remove(&h).await;
            }
        });
    }

    /// Forget a torrent the list no longer has, with what was kept of it. Its files stay, or are
    /// deleted too when `delete` is there, which is told beside the window which of them couldn't
    /// be. In the session or not: a finished one has left it, and it may not run.
    pub fn forget(
        &self,
        rt: &tokio::runtime::Handle,
        spec: &TorrentSpec,
        delete: Option<Box<dyn FnOnce(Vec<(PathBuf, std::io::Error)>) + Send>>,
    ) {
        super::kept::leaving(&spec.hash);
        let (host, spec) = (self.clone(), spec.clone());
        rt.spawn(async move {
            // One that is starting now is waited for: it may have it.
            let t = host.cell.lock().await.clone();
            if let Some(t) = t {
                let _ = t.remove(&spec.hash).await;
            }
            crate::launch::blocking_here(move || super::kept::forget_copy(&spec, delete)).await;
        });
    }
}
