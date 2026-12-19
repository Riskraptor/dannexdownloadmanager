//! A running torrent download (`Run`): added or resumed in the session, read for the list and
//! the progress window (never waiting on librqbit, #693), its files marked from the internet.

use super::*;

/// Make the session's choice of `spec`'s files the list's, when they differ: a change it
/// missed (made while another action held the torrent) is made now. Waits on librqbit.
pub(super) async fn follow_choice(t: &Torrents, spec: &TorrentSpec) {
    let Some((files, chosen, _)) = t.files(&spec.hash) else {
        return;
    };
    let of = |c: Option<&[usize]>| -> std::collections::BTreeSet<usize> {
        let c = super::chosen_set(c);
        (0..files.len())
            .filter(|i| !files[*i].padding && c.as_ref().is_none_or(|c| c.contains(i)))
            .collect()
    };
    let (want, has) = (of(spec.files.as_deref()), of(chosen.as_deref()));
    if want != has && !want.is_empty() {
        tracing::info!("torrents: the session's chosen files follow the list's again");
        let _ = t.choose(&spec.hash, &want.into_iter().collect()).await;
    }
}

pub(super) enum RunState {
    Starting,
    Ready(Arc<Torrents>),
    Failed(String),
}

/// Off-screen test runs only (MDM_OFFSCREEN): peers every torrent added tries first, from
/// MDM_LAB_PEERS (`127.0.0.1:6881,…`), the local test swarm (`crates/torrent/examples/swarm.rs`):
/// with no DHT, no local discovery and no incoming connections, a test copy finds it so.
pub(super) fn lab_peers() -> Vec<std::net::SocketAddr> {
    if !crate::offscreen() {
        return Vec::new();
    }
    std::env::var("MDM_LAB_PEERS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|a| a.trim().parse().ok())
        .collect()
}

/// A running torrent download.
pub struct Run {
    pub(super) state: Arc<Mutex<RunState>>,
    pub(super) rt: tokio::runtime::Handle,
    pub(super) hash: String,
    pub(super) url: url::Url,
    pub(super) stopped: Arc<Mutex<bool>>,
    /// Keep sharing once finished (D-018; off by default).
    pub(super) keep_sharing: Arc<std::sync::atomic::AtomicBool>,
    /// Where its files are (`TorrentSpec::folder`).
    pub(super) folder: PathBuf,
    /// Its files' Mark-of-the-Web (#40): 0 not yet, 1 once librqbit created them, 2 finished.
    pub(super) marked: Arc<std::sync::atomic::AtomicU8>,
    /// Finished, it is leaving the session (`leave`).
    pub(super) leaving: Arc<std::sync::atomic::AtomicBool>,
    /// Its own limits, bytes/s, (download, upload): the download one from the Speed Limiter's
    /// "for one file" or the progress window, the upload one from the progress window
    /// (`TorrentSpec::upload_limit`). Set on the torrent once it is in the session, and again
    /// on each change.
    pub(super) limit: Arc<Mutex<(Option<u64>, Option<u64>)>>,
    /// The order its pieces are downloaded in (`TorrentSpec::order`): set once it is in the
    /// session, and again on each change.
    pub(super) order: Arc<Mutex<mdm_torrent::PieceOrder>>,
    /// The torrents an action is busy with (`Host::act`): while this one is, it shows as
    /// checking, with the bytes last seen (`last`: done, total), not as gone or stopped.
    pub(super) busy: Arc<Mutex<HashSet<String>>>,
    pub(super) last: Mutex<(u64, Option<u64>)>,
}

/// The origin a torrent's files are marked with: not one website, and never the magnet link
/// (its trackers), as Windows' guidance for an unknown source says (and qBittorrent does).
pub(super) const TORRENT_ORIGIN: &str = "about:internet";

/// Mark `files` (padding left out) under `folder` as downloaded from the internet, as web
/// downloads are (Windows' zone, so SmartScreen and Office's Protected View check them; macOS'
/// quarantine; Linux's origin attribute, which nothing enforces). Every one there: the ticked
/// ones, and an unticked one there before with something in it (`mdm_torrent`'s storage keeps
/// it open, and writes the parts of the pieces it shares into it); unticked ones aren't made.
pub(super) fn mark_files(folder: &Path, files: &[mdm_torrent::FileEntry]) {
    for f in files.iter().filter(|f| !f.padding) {
        let path = folder.join(&f.path);
        if !path.is_file() {
            continue;
        }
        #[cfg(windows)]
        crate::win32::mark_downloaded(&path, TORRENT_ORIGIN, None);
        #[cfg(unix)]
        crate::unix::mark_downloaded(&path, TORRENT_ORIGIN, None);
    }
}

/// What the progress window's torrent tabs show. Its files are shared, not copied: the window
/// asks at every frame, and a torrent may have tens of thousands.
pub struct Details {
    /// The torrent's files, as in `Meta::files` (padding included).
    pub entries: Arc<Vec<mdm_torrent::FileEntry>>,
    /// The order the Files tab lists them in, padding left out (`file_order`): indexes into
    /// `entries`.
    pub order: Arc<Vec<usize>>,
    /// Per entry: chosen.
    pub chosen: Vec<bool>,
    /// Per entry: downloaded before the others.
    pub first: Vec<bool>,
    /// Per entry: bytes there.
    pub done: Vec<u64>,
    pub piece_length: u32,
    /// Private (BEP 27): peers from its trackers only.
    pub private: bool,
    pub peers: Vec<mdm_torrent::Peer>,
    pub trackers: Vec<String>,
    pub pieces: Vec<bool>,
    pub stats: Option<mdm_torrent::Stats>,
}

impl Details {
    /// Whether the Files tab's row `k` goes before the others.
    pub fn is_first(&self, k: usize) -> bool {
        self.order
            .get(k)
            .is_some_and(|i| self.first.get(*i).copied().unwrap_or(false))
    }

    /// How many files the Files tab lists.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The Files tab's row `k`: its index in the torrent's list, its entry, chosen, bytes there.
    pub fn file(&self, k: usize) -> Option<(usize, &mdm_torrent::FileEntry, bool, u64)> {
        let i = *self.order.get(k)?;
        let f = self.entries.get(i)?;
        Some((
            i,
            f,
            self.chosen.get(i).copied().unwrap_or(true),
            self.done.get(i).copied().unwrap_or(0).min(f.size),
        ))
    }

    /// Every row, in the Files tab's order.
    pub fn files(
        &self,
    ) -> impl Iterator<Item = (usize, &mdm_torrent::FileEntry, bool, u64)> + Clone + '_ {
        (0..self.len()).filter_map(|k| self.file(k))
    }
}

impl Run {
    /// Start (or resume) `spec`'s torrent, at most `limit` bytes/s down for this torrent (and
    /// its own upload limit, `spec.upload_limit`); `lan`: LAN Boost while on, which gives the
    /// paired DDMs sharing it as its first peers.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        host: &Host,
        rt: &tokio::runtime::Handle,
        spec: &TorrentSpec,
        url: url::Url,
        known: HashSet<String>,
        limit: Option<u64>,
        keep_sharing: bool,
        lan: Option<mdm_lan::Lan>,
    ) -> Run {
        let state = Arc::new(Mutex::new(RunState::Starting));
        let own = Arc::new(Mutex::new((limit, spec.upload_limit)));
        let order = Arc::new(Mutex::new((spec.order(), spec.first.clone())));
        let busy = host.busy.clone();
        let (out, host, spec2, own2) = (state.clone(), host.clone(), spec.clone(), own.clone());
        let order2 = order.clone();
        rt.spawn(async move {
            let res = async {
                let t = host.session(known).await?;
                if t.has(&spec2.hash) {
                    // The files the list has chosen, and its order, before it asks any peer
                    // for a piece.
                    follow_choice(&t, &spec2).await;
                    {
                        let order = order2.lock().unwrap();
                        let _ = t.set_order(&spec2.hash, order.0);
                        let _ = t.set_first(&spec2.hash, &order.1);
                    }
                    t.resume(&spec2.hash)
                        .await
                        .map_err(|e| crate::errors::torrent(&e))?;
                } else {
                    let file = torrent_file(&spec2.hash).ok_or(crate::i18n::t("no data folder"))?;
                    let bytes = std::fs::read(&file).map_err(|_| {
                        // i18n: an error: the copy of the .torrent file the app keeps is missing
                        crate::i18n::t("the .torrent file kept for it is gone").to_owned()
                    })?;
                    // A magnet's first start: the peers its file list came from first.
                    let mut peers = host.take_met(&spec2.hash);
                    peers.extend(lab_peers());
                    // The paired DDMs that share it now (LAN Boost): first, directly.
                    if let Some(lan) = &lan {
                        let near = lan.torrent_peers(&spec2.hash).await;
                        if !near.is_empty() {
                            tracing::info!(
                                "torrents: {} paired DDM(s) share it: asked first",
                                near.len()
                            );
                        }
                        peers.splice(0..0, near);
                    }
                    t.add(&bytes, &spec2.folder, spec2.files.clone(), peers, false)
                        .await
                        .map_err(|e| crate::errors::torrent(&e))?;
                }
                Ok::<_, String>(t)
            }
            .await;
            match res {
                Ok(t) => {
                    // Under the limit's lock, so a change made meanwhile (set_speed_limit) is
                    // either seen here or applied there once it is Ready. librqbit keeps a
                    // torrent's limits only while the session runs: set them each start.
                    let own = own2.lock().unwrap();
                    let order = order2.lock().unwrap();
                    *out.lock().unwrap() = RunState::Ready(t.clone());
                    let _ = t.set_torrent_limits(&spec2.hash, own.0, own.1);
                    // Added just now: still checking its files, no piece asked for yet.
                    let _ = t.set_order(&spec2.hash, order.0);
                    let _ = t.set_first(&spec2.hash, &order.1);
                }
                Err(e) => *out.lock().unwrap() = RunState::Failed(e),
            }
        });
        Run {
            state,
            rt: rt.clone(),
            hash: spec.hash.clone(),
            url,
            stopped: Arc::new(Mutex::new(false)),
            keep_sharing: Arc::new(std::sync::atomic::AtomicBool::new(keep_sharing)),
            folder: spec.folder.clone(),
            marked: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            leaving: Default::default(),
            limit: own,
            order,
            busy,
            last: Mutex::new((0, None)),
        }
    }

    /// Mark its files once librqbit has created them (it leaves Checking) and again once it
    /// finishes, off the window's thread (reading which files it has waits on librqbit too).
    pub(super) fn mark_when(&self, t: &Arc<Torrents>, phase: Phase) {
        use std::sync::atomic::Ordering;
        // Paused: perhaps never started, its files not created yet.
        let step = match phase {
            Phase::Downloading => 1,
            Phase::Finished => 2,
            Phase::Checking | Phase::Paused | Phase::Error => return,
        };
        if self.marked.fetch_max(step, Ordering::SeqCst) >= step {
            return;
        }
        let (t, hash, folder) = (t.clone(), self.hash.clone(), self.folder.clone());
        crate::launch::blocking(&self.rt, move || {
            if let Some((files, _, _)) = t.files(&hash) {
                mark_files(&folder, &files);
            }
        });
    }

    /// Finished and not shared: its files marked, then out of the session, once. In this order:
    /// marking a file can change its time, by which the pieces kept for later are believed.
    fn leave(&self, t: &Arc<Torrents>) {
        use std::sync::atomic::Ordering;
        if self.leaving.swap(true, Ordering::SeqCst) {
            return;
        }
        let mark = self.marked.fetch_max(2, Ordering::SeqCst) < 2;
        let (t, hash, folder) = (t.clone(), self.hash.clone(), self.folder.clone());
        let leaving = self.leaving.clone();
        self.rt.spawn(async move {
            if mark {
                let (t, hash) = (t.clone(), hash.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    if let Some((files, _, _)) = t.files(&hash) {
                        mark_files(&folder, &files);
                    }
                })
                .await;
            }
            // Tried again at the next look when it didn't go.
            if t.remove(&hash).await.is_err() {
                leaving.store(false, Ordering::SeqCst);
            }
        });
    }

    pub(super) fn session(&self) -> Option<Arc<Torrents>> {
        match &*self.state.lock().unwrap() {
            RunState::Ready(t) => Some(t.clone()),
            _ => None,
        }
    }

    /// What the list shows. On the window's thread: the session's numbers as last read
    /// (`Torrents::seen`), never waiting on librqbit (#693).
    pub fn snapshot(&self) -> Snapshot {
        // As it last was, until the session says: starting, checking its files (librqbit counts
        // what it has checked then, from 0), busy, failed or gone, the list read 0 %.
        let (done, size) = *self.last.lock().unwrap();
        let mut s = Snapshot {
            state: State::Probing,
            url: self.url.clone(),
            file: None,
            size,
            downloaded: done,
            resumable: Some(true),
            segments: Vec::new(),
            connections: Vec::new(),
            error: None,
            failure: None,
            events: Vec::new(),
            // A torrent has peers, not one server (#140).
            server: None,
            at_service: None,
        };
        if *self.stopped.lock().unwrap() {
            s.state = State::Cancelled;
            if let Some(st) = self.session().and_then(|t| t.seen(&self.hash))
                && st.phase != Phase::Checking
            {
                s.downloaded = st.done;
                s.size = Some(st.total);
            }
            return s;
        }
        if self.busy.lock().unwrap().contains(&self.hash) {
            s.state = State::Verifying;
            return s;
        }
        let t = match &*self.state.lock().unwrap() {
            RunState::Starting => return s,
            RunState::Failed(e) => {
                s.state = State::Failed;
                s.error = Some(e.clone());
                return s;
            }
            RunState::Ready(t) => t.clone(),
        };
        let Some(st) = t.seen(&self.hash) else {
            if size.is_some_and(|total| total > 0 && done >= total) {
                s.state = State::Done;
                return s;
            }
            s.state = State::Failed;
            // i18n: an error: the torrent is gone from the torrent session
            s.error = Some(crate::i18n::t("the torrent is no longer there").into());
            return s;
        };
        if st.phase == Phase::Checking {
            s.size = size.or(Some(st.total));
        } else {
            s.downloaded = st.done;
            s.size = Some(st.total);
            *self.last.lock().unwrap() = (st.done, s.size);
        }
        s.state = match st.phase {
            Phase::Checking => State::Verifying,
            Phase::Downloading => State::Downloading,
            Phase::Finished => State::Done,
            Phase::Paused => State::Cancelled,
            Phase::Error => State::Failed,
        };
        s.error = st.error;
        // Done: it stops sharing (a download manager finishes downloads; D-018), unless the
        // person chose to keep sharing.
        if s.state == State::Done && !self.keep_sharing.load(std::sync::atomic::Ordering::Relaxed) {
            self.leave(&t);
        } else {
            self.mark_when(&t, st.phase);
        }
        s
    }

    pub(super) fn pause_in_background(&self, t: &Arc<Torrents>) {
        let (t, hash) = (t.clone(), self.hash.clone());
        self.rt.spawn(async move {
            let _ = t.pause(&hash).await;
        });
    }

    pub(super) fn remove_in_background(&self, t: &Arc<Torrents>) {
        let (t, hash) = (t.clone(), self.hash.clone());
        self.rt.spawn(async move {
            let _ = t.remove(&hash).await;
        });
    }

    /// Stop: a completed run leaves the session; an incomplete one pauses to resume later.
    pub fn cancel(&self) {
        *self.stopped.lock().unwrap() = true;
        if let Some(t) = self.session() {
            if t.seen(&self.hash)
                .is_some_and(|s| s.phase == Phase::Finished)
            {
                self.remove_in_background(&t);
            } else {
                self.pause_in_background(&t);
            }
        }
    }

    /// What the list had of it before this run (bytes there, its size): shown until the session
    /// has looked at its files.
    pub fn had(&self, done: u64, size: Option<u64>) {
        *self.last.lock().unwrap() = (done, size);
    }

    /// The bytes checked so far, and of how many, while its files are read and checked.
    pub fn checking(&self) -> Option<(u64, u64)> {
        let st = self.session()?.seen(&self.hash)?;
        st.checked.map(|checked| (checked, st.total))
    }

    /// This torrent's own download limit (#39: not every torrent's): now if it is in the
    /// session, else once it is.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        let mut own = self.limit.lock().unwrap();
        own.0 = rate;
        if let Some(t) = self.session() {
            let _ = t.set_torrent_limits(&self.hash, own.0, own.1);
        }
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.limit.lock().unwrap().0
    }

    /// The order its pieces are downloaded in (#39): now if it is in the session, else once it
    /// is.
    pub fn set_order(&self, order: mdm_torrent::PieceOrder) {
        let mut own = self.order.lock().unwrap();
        own.0 = order;
        if let Some(t) = self.session() {
            let _ = t.set_order(&self.hash, order);
        }
    }

    /// The files downloaded before the others: now if it is in the session, else once it is.
    pub fn set_first(&self, files: &[usize]) {
        let mut own = self.order.lock().unwrap();
        files.clone_into(&mut own.1);
        if let Some(t) = self.session() {
            let _ = t.set_first(&self.hash, files);
        }
    }

    /// Whether it goes on being shared once finished, changed while it runs (its own choice).
    pub fn set_keep_sharing(&self, on: bool) {
        self.keep_sharing
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// This torrent's own upload limit: now if it is in the session, else once it is.
    pub fn set_upload_limit(&self, rate: Option<u64>) {
        let mut own = self.limit.lock().unwrap();
        own.1 = rate;
        if let Some(t) = self.session() {
            let _ = t.set_torrent_limits(&self.hash, own.0, own.1);
        }
    }

    /// Bytes received from peers since it last started (for the global cap, which HTTP
    /// downloads share with torrents); None until it is in the session.
    pub fn fetched(&self) -> Option<u64> {
        let t = self.session()?;
        t.seen(&self.hash).map(|s| s.fetched)
    }

    /// Bytes/s arriving from its peers (and web seeds) while it downloads, as the session last
    /// read them; None while it starts, checks, is busy with an action or is stopped.
    pub fn receiving(&self) -> Option<f64> {
        if *self.stopped.lock().unwrap() || self.busy.lock().unwrap().contains(&self.hash) {
            return None;
        }
        let st = self.session()?.seen(&self.hash)?;
        (st.phase == Phase::Downloading).then_some(st.down_speed)
    }

    pub fn details(&self) -> Details {
        self.session()
            .and_then(|t| details_of(&t, &self.hash))
            .unwrap_or(Details {
                entries: Default::default(),
                order: Default::default(),
                chosen: Vec::new(),
                first: Vec::new(),
                done: Vec::new(),
                piece_length: 0,
                private: false,
                peers: Vec::new(),
                trackers: Vec::new(),
                pieces: Vec::new(),
                stats: None,
            })
    }
}

/// What the progress window's torrent tabs show for `hash`, from the session: a `Run`'s
/// torrent, or a finished one still shared without a `Run` (None: not in the session). As last
/// read: the window's thread never waits on librqbit (#693).
pub fn details_of(t: &Torrents, hash: &str) -> Option<Details> {
    let stats = t.seen(hash)?;
    let done = stats.file_done.clone();
    let (entries, chosen, piece_length) = t
        .seen_files_shared(hash)
        .unwrap_or_else(|| (Default::default(), None, 0));
    let swarm = t.seen_swarm(hash);
    let order = file_order(hash, &entries);
    let mut on = vec![chosen.is_none(); entries.len()];
    for i in chosen.iter().flatten() {
        if let Some(c) = on.get_mut(*i) {
            *c = true;
        }
    }
    let mut first = vec![false; entries.len()];
    for i in t.first(hash).unwrap_or_default() {
        if let Some(f) = first.get_mut(i) {
            *f = true;
        }
    }
    Some(Details {
        entries,
        order,
        chosen: on,
        first,
        done,
        piece_length,
        private: t.seen_private(hash),
        peers: swarm.peers,
        trackers: swarm.trackers,
        pieces: swarm.pieces,
        stats: Some(stats),
    })
}

/// The order a torrent's files are listed in (the Files tab): a series' episodes in order, the
/// rest as people sort names (`mdm_torrent::media::file_order`); padding left out. Worked out
/// once per torrent: the window asks at every frame.
pub(super) fn file_order(hash: &str, files: &[mdm_torrent::FileEntry]) -> Arc<Vec<usize>> {
    type Orders = std::collections::HashMap<String, Arc<Vec<usize>>>;
    static ORDERS: Mutex<Option<Orders>> = Mutex::new(None);
    let mut orders = ORDERS.lock().unwrap_or_else(|e| e.into_inner());
    let orders = orders.get_or_insert_with(Default::default);
    if let Some(o) = orders
        .get(hash)
        .filter(|o| o.iter().all(|i| *i < files.len()))
    {
        return o.clone();
    }
    let mut order: Vec<usize> = (0..files.len()).filter(|i| !files[*i].padding).collect();
    order.sort_by_cached_key(|i| mdm_torrent::media::OrderKey::of(&files[*i].path));
    let order = Arc::new(order);
    if orders.len() > 64 {
        orders.clear();
    }
    orders.insert(hash.to_owned(), order.clone());
    order
}
