//! What a download tells while it runs: its state, each connection's and segment's view, the
//! snapshot the progress window draws, and its events.

use super::*;

/// What the server's range answers have shown so far.
pub(super) const RANGES_UNKNOWN: u8 = 0;

pub(super) const RANGES_YES: u8 = 1;

pub(super) const RANGES_NO: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Probing,
    Downloading,
    /// Checking the finished file against its checksum.
    Verifying,
    Completing,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum ConnStatus {
    Connecting,
    Receiving,
    /// Waiting before a retry, with the last error.
    Retrying(Error),
    Finished,
    Failed(Error),
    /// Closed for good: `host` allows `cap` connections and the others fill them (learned).
    Retired {
        host: String,
        cap: u32,
    },
    /// Waiting in the source's upload queue, at this place (1 is next): an eD2k client's.
    Queued(u32),
}

#[derive(Clone, Debug)]
pub struct ConnView {
    pub id: WorkerId,
    pub downloaded: u64,
    pub status: ConnStatus,
    /// Bytes/s over the current response (0 while not receiving).
    pub speed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentView {
    pub start: u64,
    pub cursor: u64,
    pub end: u64,
}

/// What a finished download can't vouch for in its file (`Download::doubt`): it is kept, and the
/// person told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Doubt {
    /// The server never said how long it is, and wouldn't say when asked after it came: a
    /// connection cut half-way would have looked the same.
    Size,
    /// The checksum the server sent beside it isn't the file's. Servers get theirs wrong (a
    /// file replaced, its checksum not), so only a checksum the person gave fails a download.
    Checksum,
}

/// A point-in-time view for progress displays.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub state: State,
    pub url: Url,
    pub file: Option<PathBuf>,
    pub size: Option<u64>,
    pub downloaded: u64,
    pub resumable: Option<bool>,
    pub segments: Vec<SegmentView>,
    pub connections: Vec<ConnView>,
    /// Why the download failed (state `Failed`), in English (the command line, logs).
    pub error: Option<String>,
    /// The same failure as data, for an interface that words it in its own language.
    pub failure: Option<Error>,
    /// What happened, oldest first (the last `EVENTS`): the download's event log. Never
    /// cookies or credentials.
    pub events: Vec<Event>,
    /// While a service account prepares the file's link (#44): the service, and how far it is
    /// (0 to 1) when it says. The list shows it instead of "Connecting...".
    pub at_service: Option<(String, Option<f32>)>,
    /// Where its server is, as its connections saw it (#140).
    pub server: Option<crate::Server>,
}

/// The networks a download goes over at once (`Options::networks`), as its progress shows them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Networks {
    pub list: Vec<NetworkView>,
    /// Which network each connection (`ConnView::id`) is on: its place in `list`.
    pub of: Vec<(WorkerId, usize)>,
    /// What each brought in this run: `[from, to)` of the file, and its place in `list`.
    pub brought: Vec<(u64, u64, usize)>,
    /// Measured: together they bring no more than one of them did alone (they share the same
    /// line, or the server is the limit).
    pub no_gain: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkView {
    /// `networks::Given::id` and `name`.
    pub id: String,
    pub name: String,
    pub state: NetworkState,
    /// Bytes it brought in this run.
    pub downloaded: u64,
    /// Bytes/s now (over the last seconds).
    pub speed: u64,
    /// Its connections open, and those of them receiving.
    pub connections: u32,
    pub receiving: u32,
    /// How many connections the server takes from it, when fewer than DDM would open (learned).
    pub cap: Option<u32>,
    /// Its speed limit, bytes/s.
    pub limit: Option<u64>,
}

/// How a network of a download does.
#[derive(Clone, Debug, PartialEq)]
pub enum NetworkState {
    /// In use.
    Active,
    /// The server can't be reached through it now; tried again every few seconds.
    Unreachable,
    /// The server turns it away (its answer); tried again now and then.
    Refused(String),
    /// Not connected.
    Offline,
    /// Its data allowance is used up.
    LimitReached,
    /// Switched off for this download.
    Off,
}

/// One entry of a download's event log; `seq` counts up within one `Download`.
#[derive(Clone, Debug)]
pub struct Event {
    pub seq: u64,
    pub at: std::time::SystemTime,
    pub text: String,
}

/// Events kept per download.
pub const EVENTS: usize = 50;
