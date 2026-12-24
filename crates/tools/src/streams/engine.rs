//! DDM's engine for a video's streams, the download under way shared with the video job, and what
//! its progress shows.

use super::*;

/// DDM's engine for a video's streams: the app's runtime, and the options a file from the page
/// would get (connections, proxy, network adapter, DNS, the limit for all downloads, the hosts'
/// learned limits, this download's own speed limit).
#[derive(Clone)]
pub struct Engine {
    pub handle: tokio::runtime::Handle,
    pub opts: mdm_engine::Options,
}

/// The engine's download under way and its speed limit, shared with [`crate::video::VideoJob`]:
/// a new limit applies to it at once, and Stop cancels it.
pub struct Current {
    pub(super) dl: Mutex<Option<Download>>,
    /// A stream in pieces under way: Stop cancels it.
    pub(super) pieces: Mutex<Option<CancellationToken>>,
    limit: Mutex<Option<u64>>,
    /// The pieces' own speed limit (the download's), shared by their connections.
    pub(super) limiter: Arc<mdm_engine::limiter::Limiter>,
    /// An engine download is under way or ending: its resume state isn't saved yet.
    pub(super) busy: AtomicBool,
}

impl Current {
    pub fn new(limit: Option<u64>) -> Current {
        Current {
            dl: Mutex::new(None),
            pieces: Mutex::new(None),
            limit: Mutex::new(limit),
            limiter: Arc::new(mdm_engine::limiter::Limiter::new(limit)),
            busy: AtomicBool::new(false),
        }
    }

    pub fn set_limit(&self, rate: Option<u64>) {
        *self.limit.lock().unwrap() = rate;
        self.limiter.set(rate);
        if let Some(dl) = self.dl.lock().unwrap().as_ref() {
            dl.set_speed_limit(rate);
        }
    }

    pub fn limit(&self) -> Option<u64> {
        *self.limit.lock().unwrap()
    }

    pub fn cancel(&self) {
        if let Some(dl) = self.dl.lock().unwrap().as_ref() {
            dl.cancel();
        }
        if let Some(t) = self.pieces.lock().unwrap().as_ref() {
            t.cancel();
        }
    }

    /// An engine download is still ending (Stop was asked, its state isn't saved yet).
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }
}

/// What the engine's part showed last: the streams' segments one after another, the
/// connections of the stream under way, its server.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub segments: Vec<SegmentView>,
    pub connections: Vec<ConnView>,
    pub server: Option<mdm_engine::Server>,
}

/// How the engine's part of a run ended.
#[derive(Debug)]
pub enum Fetched {
    /// Every stream is in place.
    Done,
    Stopped,
    Failed(String),
    /// A stream turned out to be yt-dlp's to download (a playlist without an end yet: live).
    Helper(Helper),
}

/// What [`fetch`] reports as it goes: bytes in, the total (and whether it is the real size, not
/// an estimate), the speed (bytes/s), the view, and the engine's own log lines.
pub trait Report {
    fn progress(&self, downloaded: u64, total: Option<u64>, exact: bool, speed: f64, view: View);
    fn note(&self, text: String);
    /// The site gives the stream out at this moment (seconds since 1970), waited for. None: the
    /// wait is over.
    fn waits(&self, until: Option<u64>);
    /// A stream is in without some of it, which its server doesn't have any more: that many
    /// milliseconds (0: not known).
    fn missing(&self, ms: u64);
    fn stopped(&self) -> bool;
}

/// Whether the total of [`sizes`] is the real size (#2): every stream's size is the engine's own
/// (its server's length, a whole file's) or yt-dlp's exact `filesize`; never while stream
/// `estimating`'s pieces are still being counted (their total is an estimate until the last).
pub(super) fn sizes_exact(plan: &Plan, known: &[Option<u64>], estimating: Option<usize>) -> bool {
    plan.streams
        .iter()
        .zip(known)
        .enumerate()
        .all(|(i, (s, k))| Some(i) != estimating && (k.is_some() || (s.exact && s.size.is_some())))
}

/// Each stream's size for the total: the engine's own once it knows it, else the plan's.
pub(super) fn sizes(plan: &Plan, known: &[Option<u64>]) -> Vec<Option<u64>> {
    plan.streams
        .iter()
        .zip(known)
        .map(|(s, k)| k.or(s.size))
        .collect()
}

/// The streams' segments one after another: those before `at` whole, `at`'s from the engine
/// (`now`), those after it waiting.
pub(super) fn segments(sizes: &[Option<u64>], at: usize, now: &[SegmentView]) -> Vec<SegmentView> {
    let mut out = Vec::new();
    let mut offset = 0u64;
    for (i, size) in sizes.iter().enumerate() {
        let len = size.unwrap_or(0);
        if i < at {
            out.push(SegmentView {
                start: offset,
                cursor: offset + len,
                end: offset + len,
            });
        } else if i == at {
            out.extend(now.iter().map(|s| SegmentView {
                start: offset + s.start,
                cursor: offset + s.cursor,
                end: offset + s.end,
            }));
        } else if len > 0 {
            out.push(SegmentView {
                start: offset,
                cursor: offset,
                end: offset + len,
            });
        }
        offset += len;
    }
    out
}
