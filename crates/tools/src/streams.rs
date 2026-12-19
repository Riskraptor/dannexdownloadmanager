//! A video's streams downloaded by DDM's engine (#769). yt-dlp looks the page up; the formats are
//! chosen as its `-f` would choose them (by DDM, `crate::resolve::select`, or by yt-dlp for what
//! DDM leaves to it); DDM's engine downloads each stream as it downloads any file, over the
//! connections Options → Connection gives, under the speed limits, with pause and resume and
//! retries, into the very file yt-dlp would have written (`<stem>.f<id>.<ext>` for a stream it
//! merges, `<stem>.<ext>` for a choice of one). yt-dlp then does what it does after its own
//! download: it finds the streams there ("has already been downloaded"), merges them, saves and
//! embeds the subtitles and the metadata, converts the sound. Its post-processing stays the one
//! source of truth for the finished file; only the bytes come down through the engine.
//!
//! A stream in pieces (HLS, DASH) comes down piece by piece, several at once, and is joined into
//! that file as yt-dlp's own downloaders join it ([`crate::pieces`]).
//!
//! What the engine can't download stays yt-dlp's to download ([`Helper`]): a live stream still
//! being recorded, a protocol other than HTTP (RTMP, RTSP, MMS, FTP…), protected streams.
//!
//! A stream's address is signed and expires (YouTube's after six hours). The engine asks for
//! today's one when it dies, or when a download continues after a restart, through
//! [`StreamLink`], an [`Unlocker`] that looks the page up again and takes the same format's
//! address.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use mdm_engine::download::{ConnView, SegmentView, State as DlState};
use mdm_engine::{Destination, Download, Request, ServiceFault, Unlocked, Unlocker};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

mod download;
mod engine;
mod formats;
mod in_pieces;
mod link;
#[cfg(test)]
mod tests;
mod wait;

pub use self::download::*;
pub use self::engine::*;
pub use self::formats::*;
pub(crate) use self::in_pieces::patience;
pub use self::link::*;
pub use self::wait::left;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::in_pieces::*;

/// Why yt-dlp downloads a choice itself rather than the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Helper {
    /// A live stream still being recorded: it has no end to download to.
    Live,
    /// Pieces of a stream the engine doesn't list (Adobe's HDS, Microsoft's Smooth Streaming, a
    /// DASH stream made as it plays), yt-dlp's name for its protocol.
    Pieces(String),
    /// A protocol the engine doesn't speak (RTMP, RTSP, MMS, FTP…), yt-dlp's name for it.
    Protocol(String),
    /// Protected (DRM): yt-dlp refuses it, as before.
    Protected,
    /// yt-dlp gave no address (or no file name) to download it from.
    NoAddress,
    /// Its key's server refused DDM (asked with the format's cookies, after a fresh list):
    /// yt-dlp asks it with the site's cookies for that server.
    KeyRefused,
    /// Its server refused DDM from the first piece on, the way a browser connects too: yt-dlp asks
    /// as the page's player would.
    Refused,
    /// Only a part of the video (`crate::video::Take`): yt-dlp has ffmpeg cut it as it comes.
    Section,
}

impl Helper {
    /// For the download's log (English, as yt-dlp's own lines).
    pub fn english(&self) -> String {
        match self {
            Helper::Live => "a live stream still being recorded".into(),
            Helper::Pieces(p) => format!("a stream in pieces ({p})"),
            Helper::Protocol(p) => format!("its protocol ({p})"),
            Helper::Protected => "a protected stream".into(),
            Helper::NoAddress => "the page gave no address for it".into(),
            Helper::KeyRefused => "the stream's key was refused to DDM".into(),
            Helper::Refused => "its server refused DDM".into(),
            Helper::Section => "only a part of the video".into(),
        }
    }
}

/// One stream of a choice as the engine downloads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// yt-dlp's format id (`137`, `hls-720p`).
    pub format_id: String,
    /// The file yt-dlp looks for: where the engine saves it.
    pub path: PathBuf,
    /// Its size: exact (yt-dlp's `filesize`) or yt-dlp's estimate (`exact` false).
    pub size: Option<u64>,
    pub exact: bool,
    pub url: Url,
    /// yt-dlp's headers for it (`http_headers`) and the cookies it would send (`Cookie`).
    pub headers: Vec<(String, String)>,
    /// The browser that played it (a stream DDM read from a page): its cookies for each host
    /// the stream's requests go to (its keys' server's as much as its pieces').
    pub browser: Option<crate::pieces::Browser>,
    /// When the site gives it out (seconds since 1970): asked for earlier, it is refused
    /// (`wait`).
    pub available_at: Option<u64>,
    pub kind: Kind,
}

/// How a stream comes down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One file (`http`, `https`), in requests of at most `chunk` bytes (yt-dlp's
    /// `http_chunk_size`, `Options::request_cap`).
    File { chunk: Option<u64> },
    /// An HLS media playlist at the stream's address (`m3u8_native`, `m3u8`), read as yt-dlp's
    /// hlsnative reads it, with yt-dlp's extra queries for its pieces and keys.
    Hls {
        extra: Option<String>,
        extra_key: Option<String>,
    },
    /// DASH's pieces (`http_dash_segments`), as yt-dlp lists them.
    Dash(Vec<crate::pieces::Piece>),
}

/// A choice as the engine downloads it: its streams, one after another, and the file yt-dlp makes
/// of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub output: PathBuf,
    pub streams: Vec<Stream>,
}

impl Plan {
    /// What stream `i`'s lines in the download's log start with: nothing for a video of one
    /// stream, "Stream 1 of 2: " beside another (a picture's and a sound's).
    pub fn label(&self, i: usize) -> String {
        match self.streams.len() {
            0 | 1 => String::new(),
            n => format!("Stream {} of {n}: ", i + 1),
        }
    }

    /// Every stream's size, as far as known: the progress's total from the start.
    pub fn total(&self) -> Option<u64> {
        self.streams.iter().map(|s| s.size).sum()
    }
}
