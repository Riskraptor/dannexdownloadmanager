//! The torrent session (`Torrents`): one librqbit session for every torrent, started with
//! Torrent settings (`start`), asked for a magnet's file list (`metadata`), told what to download
//! and where (`files`), run, paused and limited (`control`), and read without waiting (`read`).

use crate::*;

pub(crate) mod control;
pub(crate) mod files;
pub(crate) mod kept;
pub(crate) mod metadata;
pub(crate) mod ports;
pub(crate) mod read;
pub(crate) mod saved;
pub(crate) mod share;
pub(crate) mod start;

pub struct Torrents {
    pub(crate) session: Arc<Session>,
    api: Api,
    /// Through a proxy: UDP trackers are dropped (`trackers::allowed`).
    proxied: bool,
    /// Tests (`Config::offline`): a magnet link's peers on this computer are asked too
    /// (`magnet::peers`), and its trackers are scraped there (`scrape`).
    pub(crate) local: bool,
    /// DDM's own requests' HTTP client (`crate::http`: the session's proxy and adapter), for
    /// trackers' scrapes; None when it couldn't be built.
    http: Option<reqwest::Client>,
    /// How a scrape's UDP leaves: held to the adapter as the session is (`Config::bind`).
    udp: crate::scrape::Udp,
    /// One add at a time: librqbit gives a new torrent the saved ids' highest plus one, so two
    /// adds at once both took id 0, and the second was answered "already managed" with the
    /// first one's handle: it was never added (two torrents started together, #39).
    adding: tokio::sync::Mutex<()>,
    /// librqbit's saved state (`session.json`, and each torrent's .torrent and piece map).
    session_dir: PathBuf,
    /// Each checking torrent's bytes checked and when they last moved: librqbit leaves a check
    /// it was asked to pause in Initializing, its count frozen, which isn't checking any more.
    /// Shared with the thread that reads every torrent (`watch`).
    checks: Arc<Checks>,
    /// Every torrent as last read, on a thread of its own (#693): what the window's thread
    /// asks ([`Torrents::seen`] and the rest that never wait).
    watch: watch::Watch,
    /// Torrents waiting for their check to end before they pause ([`Torrents::pause`]); a Start
    /// meanwhile takes the pause back ([`Torrents::resume`]).
    pause_after_check: Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
    /// Each torrent's chosen files, for its storage: unticked files never reach its folder.
    parking: Arc<parking::Registry>,
    /// Each torrent's files and piece size by info hash, read from its metadata once
    /// ([`Torrents::seen_files_shared`]).
    files_cache: FilesCache,
    /// The Internet Archive's address (`Config::archive`): its items get its web seed and
    /// trackers (`archive`).
    pub(crate) archive: url::Url,
    /// Torrent cache websites (`cache`): asked for a magnet's file list only while this is on
    /// (Torrent settings, [`Torrents::set_cache`]; off at start), at `caches`
    /// (`Config::caches`), through `cache_http` (no redirect followed).
    cache_on: AtomicBool,
    caches: Vec<String>,
    cache_http: Option<reqwest::Client>,
}

/// A torrent's files (as in `Meta::files`), shared; which are chosen (None: all); its piece size
/// ([`Torrents::seen_files_shared`]).
pub type SeenFiles = (Arc<Vec<FileEntry>>, Option<Vec<usize>>, u32);

/// Each torrent's files and piece size, by info hash.
type FilesCache = std::sync::Mutex<std::collections::HashMap<String, (Arc<Vec<FileEntry>>, u32)>>;

pub(crate) type Handle = Arc<librqbit::ManagedTorrent>;

/// The lowest limit a torrent can have, bytes/s: librqbit's limiter holds one second's budget
/// and asks it for a whole 16 KiB block at once; under that, every request fails and each peer
/// is dropped, so the torrent would stall instead of going slowly.
pub const MIN_RATE: u64 = 16 * 1024;

/// A rate for librqbit's limiter: 0 and None are unlimited; at least `MIN_RATE`, and above
/// u32::MAX bytes/s is clamped.
pub(crate) fn rate(bps: Option<u64>) -> Option<NonZeroU32> {
    bps.filter(|b| *b > 0)
        .and_then(|b| NonZeroU32::new(b.clamp(MIN_RATE, u32::MAX as u64) as u32))
}

pub(crate) fn id(hash: &str) -> Result<TorrentIdOrHash, TorrentError> {
    TorrentIdOrHash::parse(hash).map_err(|_| TorrentError::Unknown)
}

/// Session state captured by [`Torrents::detach`] and restored by [`Torrents::attach`].
pub struct DetachedTorrent {
    files: Option<Vec<usize>>,
    paused: bool,
    limits: Option<(Option<u64>, Option<u64>)>,
    order: PieceOrder,
    first: Vec<usize>,
    piece_map: Option<Vec<u8>>,
}
