//! What goes wrong with a torrent, in words the app shows.

use crate::*;

#[derive(Debug, thiserror::Error)]
pub enum TorrentError {
    #[error("this is not a magnet link or a .torrent file")]
    NotATorrent,
    /// A file name this system can't write safely (`names`, #40): the torrent is refused, nothing
    /// is written.
    #[error("this torrent has a file name that isn't safe to write here: {} ({})", .0.path, .0.why)]
    UnsafeName(UnsafeName),
    #[error("no peer sent the torrent's file list in time")]
    MetadataTimeout,
    /// A BitTorrent v2-only torrent or magnet link (BEP 52 without its v1 part): librqbit 9.1
    /// reads v1 torrents and hybrids, not v2 alone.
    #[error(
        "this is a BitTorrent v2-only torrent, which DDM can't download yet (a hybrid v1 and v2 torrent works)"
    )]
    V2Only,
    #[error("this torrent is not in the list")]
    Unknown,
    /// The session was stopped while it was asked (the network adapter changed, DDM quits).
    #[error("the torrent engine was stopped")]
    Stopped,
    #[error("{0}")]
    Engine(String),
}

pub(crate) fn engine(e: impl std::fmt::Display) -> TorrentError {
    TorrentError::Engine(e.to_string())
}
