//! What a download shows while it runs (`View`), read without waiting: the app's list, progress
//! window and Properties, and the command line's progress.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::SystemTime;

/// Where a download is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Its part file and state being opened.
    Starting,
    /// Looking for sources: logging in to a server, asking it, trying the clients it named.
    Searching,
    /// Every source that has what it needs has it in an upload queue (`View::queue_rank`).
    Queued,
    Downloading,
    /// Every part is there: the whole file is being checked against the link's hash.
    Verifying,
    Done,
    Failed,
    /// Stopped by the person (its part file and state kept).
    Stopped,
}

impl Phase {
    pub fn ended(self) -> bool {
        matches!(self, Phase::Done | Phase::Failed | Phase::Stopped)
    }
}

/// Why a download failed, for the app to say in its own words (`View::error` has the English).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The finished file's hash isn't the link's, and no part could be found wrong.
    HashMismatch,
    /// Its part file couldn't be written or read, or put in place.
    Disk(String),
}

/// One peer: a client DDM is connected to or trying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerView {
    pub id: u64,
    pub addr: SocketAddr,
    /// Its client's name, once it said hello.
    pub name: String,
    pub state: PeerState,
    /// Bytes/s received from it lately.
    pub speed: u64,
    /// Bytes received from it in this run.
    pub downloaded: u64,
    /// Bytes sent to it in this run (its part of the file DDM shares).
    pub uploaded: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerState {
    Connecting,
    /// Saying hello, asking for the file, its parts and hashes.
    Asking,
    /// In its upload queue, at this place (1 is next).
    Queued(u32),
    Downloading,
    /// It has no part DDM still needs.
    NoNeededParts,
    /// It asked DDM for parts DDM has, and is getting them.
    Uploading,
}

/// The server the client is logged in to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerView {
    pub addr: SocketAddr,
    pub name: String,
    /// Logged in (else trying it).
    pub connected: bool,
    /// The server couldn't reach DDM (no incoming connections): only "high ID" clients can be
    /// downloaded from.
    pub low_id: bool,
    pub users: u32,
    pub files: u32,
}

/// A download as it is now.
#[derive(Clone, Debug)]
pub struct View {
    pub phase: Phase,
    pub size: u64,
    /// Bytes in its part file (checked or not).
    pub done: u64,
    /// Bytes in parts whose hash was checked.
    pub verified: u64,
    /// The byte ranges there, for the progress bar.
    pub ranges: Vec<(u64, u64)>,
    /// Bytes/s received lately.
    pub speed: u64,
    pub upload_speed: u64,
    /// Bytes sent to other clients in this run.
    pub uploaded: u64,
    pub peers: Vec<PeerView>,
    /// Sources known (from the server, the link, clients that connected).
    pub sources: usize,
    /// Its best place in a source's upload queue, while it waits.
    pub queue_rank: Option<u32>,
    pub server: Option<ServerView>,
    /// No server to ask and no source in the link: nothing can be found until one is added.
    pub no_servers: bool,
    /// What happened, oldest first: (when, what), in English; the last ones only.
    pub events: Vec<(SystemTime, String)>,
    /// How many events there have been in all: `events[i]` is the
    /// `events_total - events.len() + i + 1`th.
    pub events_total: u64,
    /// The file: where it will be, then where it is.
    pub file: PathBuf,
    pub error: Option<String>,
    pub failure: Option<Failure>,
}

impl View {
    pub fn starting(size: u64, file: PathBuf) -> View {
        View {
            phase: Phase::Starting,
            size,
            done: 0,
            verified: 0,
            ranges: Vec::new(),
            speed: 0,
            upload_speed: 0,
            uploaded: 0,
            peers: Vec::new(),
            sources: 0,
            queue_rank: None,
            server: None,
            no_servers: false,
            events: Vec::new(),
            events_total: 0,
            file,
            error: None,
            failure: None,
        }
    }
}
