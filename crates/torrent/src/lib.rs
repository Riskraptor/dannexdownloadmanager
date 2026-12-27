//! BitTorrent and magnet downloads (D-014): librqbit, pure Rust, behind the few calls the app
//! needs. Read what a torrent holds without starting it, add it with the files and folder the
//! person chose, then watch it (stats, peers, trackers, pieces), pause, resume and remove it.
//! Torrents are named by their info hash (40 hex digits), which the app keeps in its own list.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The library itself, for what this wrapper doesn't cover (making torrents, tests).
pub use librqbit;
/// Protocol encryption of the connections to peers (Torrent settings → Encryption).
pub use librqbit::EncryptionPolicy as Encryption;
/// The order a torrent's pieces are downloaded in (#39): in order (the file's start first, for
/// playing it while it downloads) or the rarest first.
pub use librqbit::PieceOrder;
use librqbit::api::{Api, TorrentIdOrHash};
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions, ListenerOptions,
    PeerConnectionOptions, Session, SessionOptions, SessionPersistenceConfig, TorrentStatsState,
};

pub mod archive;
pub mod blocklist;
pub mod cache;
mod config;
mod error;
pub mod find;
mod guard;
mod http;
mod lookup;
pub mod magnet;
pub mod media;
mod meta;
mod names;
mod parking;
mod remove;
pub mod scrape;
mod session;
mod stats;
pub mod trackers;
mod watch;
pub mod webseed;
pub use names::UnsafeName;
#[cfg(test)]
mod tests;

pub use config::{Bind, Config};
pub use error::TorrentError;
pub use lookup::{CacheAsk, Lookup, LookupStatus};
pub use meta::{
    Contents, FileEntry, MAX_TORRENT_FILE, Meta, Source, contents_from_bytes, files_from_bytes,
    is_private, magnet_link, read_file,
};
pub use parking::discard_parts;
pub use remove::delete_files;
pub use scrape::{Counts, Scrape};
pub use session::kept::file_progress;
pub use session::start::{BLOCKING_PERMITS, DHT_BOOTSTRAP};
pub use session::{DetachedTorrent, MIN_RATE, SeenFiles, Torrents};
pub use stats::{Peer, Phase, Stats, Swarm};

use error::engine;
use lookup::lookup_summary;
use meta::{check_bytes, safe_names};
use parking::PARTS;
use session::Handle;
use stats::{
    Checks, PeerRates, check_halted, chosen_of, files_of, peers_of, pieces_of, read_all, read_one,
    stats_of, trackers_of,
};
