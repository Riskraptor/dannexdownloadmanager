//! A torrent's numbers as the window shows them (phase, bytes, speeds, peers, pieces), read from
//! librqbit: the chosen files' bytes to the byte, a check that stopped told from one going on.

use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Checking the pieces already on disk.
    Checking,
    Downloading,
    /// Everything chosen is there (it may still share).
    Finished,
    Paused,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub phase: Phase,
    /// Bytes read and verified so far while the session is initializing or rechecking.
    pub checked: Option<u64>,
    /// Bytes of the chosen files that are there and checked.
    pub done: u64,
    /// Bytes of the chosen files.
    pub total: u64,
    pub uploaded: u64,
    /// Bytes received from peers since it last started (0 while paused; it starts again at 0
    /// each time it resumes).
    pub fetched: u64,
    /// Bytes/s.
    pub down_speed: f64,
    pub up_speed: f64,
    /// Per file, bytes there (same order as `Meta::files`).
    pub file_done: Vec<u64>,
    pub peers_live: usize,
    pub peers_seen: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub addr: String,
    pub client: Option<String>,
    /// Bytes received from it so far.
    pub fetched: u64,
    pub uploaded: u64,
    /// "tcp" or "utp".
    pub kind: Option<String>,
}

/// A torrent's peers, trackers and pieces (the progress window's tabs), as last read
/// ([`Torrents::seen_swarm`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swarm {
    pub peers: Vec<Peer>,
    pub trackers: Vec<String>,
    /// Which pieces are there (empty while it isn't checked yet).
    pub pieces: Vec<bool>,
}

pub(crate) type Checks =
    std::sync::Mutex<std::collections::HashMap<String, (u64, std::time::Instant)>>;

/// A paused torrent whose checked bytes haven't moved for this long has stopped checking.
pub(crate) const CHECK_HALTED_AFTER: Duration = Duration::from_secs(5);

/// Whether a paused torrent's check has stopped: its bytes checked haven't moved for
/// [`CHECK_HALTED_AFTER`].
pub(crate) fn check_halted(checks: &Checks, hash: &str, checked: u64) -> bool {
    let now = std::time::Instant::now();
    let mut checks = checks.lock().unwrap();
    let seen = checks.entry(hash.to_owned()).or_insert((checked, now));
    if seen.0 != checked {
        *seen = (checked, now);
    }
    now.duration_since(seen.1) >= CHECK_HALTED_AFTER
}

/// A torrent's numbers now: waits while librqbit holds its state (#693).
pub(crate) fn stats_of(h: &librqbit::ManagedTorrent, hash: &str, checks: &Checks) -> Stats {
    let s = h.stats();
    let live = s.live.as_ref();
    let mib = |m: f64| m * 1024.0 * 1024.0;
    let phase = match s.state {
        // Paused while checking: librqbit stopped the check (it stays Initializing).
        TorrentStatsState::Initializing { paused } => {
            if paused && check_halted(checks, hash, s.progress_bytes) {
                Phase::Paused
            } else {
                Phase::Checking
            }
        }
        TorrentStatsState::Paused => Phase::Paused,
        TorrentStatsState::Error => Phase::Error,
        TorrentStatsState::Live if s.finished => Phase::Finished,
        TorrentStatsState::Live => Phase::Downloading,
    };
    let (mut done, mut total) = (s.progress_bytes, s.total_bytes);
    if !matches!(s.state, TorrentStatsState::Initializing { .. }) {
        checks.lock().unwrap().remove(hash);
        // While it checks: what is checked of the whole torrent. Then its chosen files only.
        if let Some((d, t)) = chosen_bytes(h, &s.file_progress) {
            (done, total) = (d, t);
        }
    }
    Stats {
        phase,
        checked: (phase == Phase::Checking).then_some(s.progress_bytes),
        done,
        total,
        uploaded: s.uploaded_bytes,
        fetched: live.map_or(0, |l| l.snapshot.fetched_bytes),
        down_speed: live.map_or(0.0, |l| mib(l.download_speed.mbps)),
        up_speed: live.map_or(0.0, |l| mib(l.upload_speed.mbps)),
        file_done: s.file_progress.clone(),
        peers_live: live.map_or(0, |l| l.snapshot.peer_stats.live as usize),
        peers_seen: live.map_or(0, |l| l.snapshot.peer_stats.seen as usize),
        error: s.error.clone(),
    }
}

/// Its chosen files (None: all), in order (librqbit keeps a changed choice in any order).
pub(crate) fn chosen_of(h: &librqbit::ManagedTorrent) -> Option<Vec<usize>> {
    let mut files = h.only_files()?;
    files.sort_unstable();
    Some(files)
}

/// Its chosen files' bytes there and in all (padding never counts), from each file's bytes
/// there (`file_done`): what the person chose, to the byte. librqbit's counts are whole pieces,
/// with the parts of unticked files in the pieces they share with ticked ones.
pub(crate) fn chosen_bytes(h: &librqbit::ManagedTorrent, file_done: &[u64]) -> Option<(u64, u64)> {
    let only = h.only_files();
    h.with_metadata(|m| {
        let mut chosen = vec![only.is_none(); m.file_infos.len()];
        for i in only.iter().flatten() {
            if let Some(c) = chosen.get_mut(*i) {
                *c = true;
            }
        }
        m.file_infos
            .iter()
            .enumerate()
            .filter(|(i, f)| chosen[*i] && !f.attrs.padding)
            .fold((0, 0), |(d, t), (i, f)| {
                (
                    d + file_done.get(i).copied().unwrap_or(0).min(f.len),
                    t + f.len,
                )
            })
    })
    .ok()
}

/// A torrent's files and piece size, from its metadata (which doesn't wait on its state).
pub(crate) fn files_of(h: &librqbit::ManagedTorrent) -> Option<(Vec<FileEntry>, u32)> {
    h.with_metadata(|m| {
        let files = m
            .info
            .iter_file_details()
            .map(|f| FileEntry {
                path: f.filename.to_pathbuf(),
                size: f.len,
                padding: f.attrs().padding,
            })
            .collect::<Vec<_>>();
        (files, m.info.lengths().default_piece_length())
    })
    .ok()
}

pub(crate) fn trackers_of(h: &librqbit::ManagedTorrent) -> Vec<String> {
    let mut t: Vec<String> = h.shared().trackers.iter().map(|u| u.to_string()).collect();
    t.sort();
    t
}

pub(crate) fn peers_of(api: &Api, i: TorrentIdOrHash) -> Vec<Peer> {
    let Ok(snap) = api.api_peer_stats(i, Default::default()) else {
        return Vec::new();
    };
    let mut out: Vec<Peer> = snap
        .peers
        .into_iter()
        .map(|(addr, p)| Peer {
            addr,
            client: p.client_name,
            fetched: p.counters.fetched_bytes,
            uploaded: p.counters.uploaded_bytes,
            kind: p.conn_kind.map(|k| format!("{k:?}").to_lowercase()),
        })
        .collect();
    out.sort_by(|a, b| b.fetched.cmp(&a.fetched).then(a.addr.cmp(&b.addr)));
    out
}

pub(crate) fn pieces_of(api: &Api, i: TorrentIdOrHash) -> Vec<bool> {
    match api.api_dump_haves(i) {
        Ok((bits, len)) => bits.iter().by_vals().take(len as usize).collect(),
        Err(_) => Vec::new(),
    }
}

/// One torrent read now, for the window's [`Torrents::seen`] (its details only when wanted, by
/// [`read_all`]). Waits as [`stats_of`] does.
pub(crate) fn read_one(h: &Handle, hash: &str, checks: &Checks) -> watch::Seen {
    watch::Seen {
        stats: stats_of(h, hash, checks),
        chosen: chosen_of(h),
        handle: Some(h.clone()),
        swarm: None,
    }
}

/// Every torrent of the session read now, by info hash; with its peers, trackers and pieces
/// when `wanted`. On the watch's thread (and once as the session starts): it waits as
/// [`stats_of`] does.
pub(crate) fn read_all(
    session: &Session,
    api: &Api,
    checks: &Checks,
    wanted: &HashSet<String>,
) -> std::collections::HashMap<String, Arc<watch::Seen>> {
    let all: Vec<(String, Handle)> = session.with_torrents(|all| {
        all.map(|(_, h)| (h.info_hash().as_string(), h.clone()))
            .collect()
    });
    all.into_iter()
        .map(|(hash, h)| {
            let mut seen = read_one(&h, &hash, checks);
            if wanted.contains(&hash) {
                let i = TorrentIdOrHash::Hash(h.info_hash());
                seen.swarm = Some(Swarm {
                    peers: peers_of(api, i),
                    trackers: trackers_of(&h),
                    pieces: pieces_of(api, i),
                });
            }
            (hash, Arc::new(seen))
        })
        .collect()
}
