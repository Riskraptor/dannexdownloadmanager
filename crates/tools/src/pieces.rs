//! A stream in pieces downloaded by DDM's engine (#769): HLS (yt-dlp's `m3u8_native`) and DASH
//! (`http_dash_segments`), brought in as yt-dlp's own downloaders for them (hlsnative,
//! dashsegments) do, by DDM: the pieces listed (an HLS media playlist read as hlsnative reads it,
//! DASH's from yt-dlp's `fragments` or DDM's own reading of the manifest, `crate::direct`),
//! downloaded several at once (as many as Options → Connection gives a file) over the engine's
//! connections (proxy, network adapter, DNS), under the speed limits, each kept on disk once whole
//! so that a stop goes on from the pieces there, AES-128 pieces decrypted with the playlist's key,
//! and joined in order into the stream's file as they come: what hlsnative would have written.
//!
//! It never gives up on a stream for a blip:
//! - a piece that fails for a network reason (no connection, a connection dropped or gone quiet,
//!   a piece cut short) waits and is tried again, longer and longer (up to 30 s apart), as long as
//!   the network is down, up to [`PATIENCE`] without a byte from any piece; the other pieces go on
//!   meanwhile (a failed piece goes back in the queue, its connection takes the next one);
//! - a server's error (5xx, 429) is tried again a few times, after its `Retry-After`;
//! - a piece refused (401, 403, 404, 410: its signed address expired) has the list asked for again
//!   (`Relist`: the playlist read again, else yt-dlp or DDM's own reading of the stream), and the
//!   pieces go on from the new one;
//! - what a piece holds is taken by its content ([`content`]): pieces served as pictures or pages
//!   (`.jpg`, `image/jpeg`, `.html`), or behind a real picture's header, are media all the same; a
//!   web page that comes instead of a piece (200 OK, "Access denied") is never saved;
//! - a piece the server no longer has (404, 410) while it still serves the others is asked for once
//!   more and then left out, a few at most, the log saying which and how long the gap is (`missing`):
//!   the video is kept without it rather than lost whole;
//! - a site that refuses DDM's own connection as a program's is asked the way a browser connects
//!   ([`ask`]), and the pieces go on that way, those already whole kept;
//! - what a server compressed unasked is undone ([`coded`]);
//! - the list and its keys are kept with the pieces ([`saved`]): a download that goes on later
//!   takes them, asking nothing again until the addresses are dead.
//!
//! Every request carries what the browser's would ([`Browser`]): the page's Referer and Origin,
//! its User-Agent, and the cookies the browser keeps for that request's own host (a key on the
//! site's server gets the site's session, a piece on a CDN the CDN's).
//!
//! A key is asked once for all the pieces it locks, before any of their bytes (a refused key takes
//! nothing back), and not at all when the browser's page gave it (the extension hands over the keys
//! the page's player got, [`give_keys`]). Refused, the playlist is read again from its server and
//! the key asked again (a key server that answers only just after its playlist was read, or once
//! for each read); refused again, the stream is asked for again (today's key address); refused a
//! third time the stream ends (`Ended::KeyRefused`), its refusal said once, with what the request
//! carried (in the log too: its host and what went, never an address or a value).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_engine::download::{ConnStatus, ConnView, SegmentView};
use mdm_engine::limiter::Limiter;
use reqwest::header::{HeaderMap, HeaderValue, RANGE};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

mod ask;
mod browser;
mod coded;
mod content;
mod list;
mod run;
mod saved;
#[cfg(test)]
mod tests;

pub(crate) use self::ask::*;
pub use self::browser::*;
pub(crate) use self::coded::*;
pub use self::content::*;
pub use self::list::*;
pub use self::run::*;
pub use self::saved::*;

/// How long the network may stay down (no byte of any piece) before a stream is given up: its
/// pieces are kept, and a resume goes on from them.
pub const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// The longest wait between two tries of a piece that failed on the network.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// One piece: its address, a part of it (`start`, length) when the playlist names one, and the
/// key it is encrypted with.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Piece {
    pub url: Url,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    /// How long it plays, in milliseconds, when the list says (an HLS playlist's; its init
    /// section plays nothing and says nothing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u32>,
}

/// An AES-128 key's address and the piece's IV.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Key {
    pub uri: Url,
    #[serde(with = "iv_hex")]
    pub iv: [u8; 16],
}

/// An IV written as hex.
mod iv_hex {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(iv: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(iv))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        let text = String::deserialize(d)?;
        let bytes = hex::decode(text).map_err(serde::de::Error::custom)?;
        bytes
            .try_into()
            .map_err(|_| serde::de::Error::custom("an IV is 16 bytes"))
    }
}

/// Why a playlist's pieces can't be DDM's to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlisted {
    /// No end yet: a live stream still being recorded.
    Live,
    /// Encrypted otherwise than with AES-128 (SAMPLE-AES, a DRM's): its method.
    Protected(String),
    /// Not a media playlist with pieces (a master playlist, an empty one).
    NoPieces,
}

/// Where a stream's pieces wait until they are joined: `<…>.ddm.pieces` where DDM keeps a
/// download's unfinished files (`mdm_engine::naming::pieces_path`: one already there, beside the
/// file before 2.2, goes on there).
pub fn folder(path: &Path) -> PathBuf {
    mdm_engine::naming::pieces_path(path)
}

/// The pieces' folder under its former name, `<file>.mdm.pieces` (Dannex up to 0.6.5): it takes
/// today's name when the stream goes on, its whole pieces kept.
fn legacy_folder(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".mdm.pieces");
    PathBuf::from(s)
}

/// A piece's file in the folder: `<index>` once whole.
fn piece_file(dir: &Path, i: usize) -> PathBuf {
    dir.join(format!("{i:06}"))
}

/// What the pieces show while they come: bytes in, the pieces whole, each connection.
#[derive(Default)]
pub struct Shared {
    downloaded: AtomicU64,
    /// Bytes of the pieces whole, and how many.
    whole_bytes: AtomicU64,
    whole: AtomicUsize,
    /// Each piece's progress: (bytes in, its length when the server said it).
    each: Mutex<Vec<(u64, Option<u64>)>>,
    conns: Mutex<Vec<ConnView>>,
    notes: Mutex<Vec<String>>,
    /// The network is down for the pieces now (they wait for it).
    waiting: AtomicBool,
    /// How long the pieces left out are, in milliseconds (0: not known), once it is done.
    missing: Mutex<Option<u64>>,
}

impl Shared {
    fn note(&self, s: String) {
        self.notes.lock().unwrap().push(s);
    }

    /// The log lines since the last call.
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *self.notes.lock().unwrap())
    }

    pub fn downloaded(&self) -> u64 {
        self.downloaded.load(Ordering::Relaxed)
    }

    /// How much of the stream is missing, its server not having it any more: in milliseconds, 0
    /// when its list says no times. None: nothing.
    pub fn missing(&self) -> Option<u64> {
        *self.missing.lock().unwrap()
    }

    /// The pieces wait for the network to come back.
    pub fn waiting(&self) -> bool {
        self.waiting.load(Ordering::Relaxed)
    }

    /// The stream's size as far as it can be told: what came, and what is still to come (a
    /// piece under way: the rest of its length, else of an average piece; a piece not begun: an
    /// average one, the pieces whole's, or before three of them `estimate`'s share). So it grows
    /// with an estimate that was too low, and is never reached while a piece is still to come:
    /// the progress never stands still at its end with bytes coming. All whole: their size.
    pub fn total(&self, pieces: usize, estimate: Option<u64>) -> Option<u64> {
        let whole = self.whole.load(Ordering::Relaxed);
        let bytes = self.whole_bytes.load(Ordering::Relaxed);
        let downloaded = self.downloaded();
        if whole == pieces && whole > 0 {
            return Some(bytes.max(downloaded));
        }
        let average = if whole >= 3 || (whole > 0 && estimate.is_none()) {
            bytes / whole as u64
        } else {
            estimate? / pieces.max(1) as u64
        }
        .max(1);
        let each = self.each.lock().unwrap();
        let begun: u64 = each
            .iter()
            .map(|(got, len)| len.unwrap_or(average).saturating_sub(*got))
            .sum();
        let unlisted = pieces.saturating_sub(each.len()) as u64 * average;
        Some(downloaded + begun + unlisted)
    }

    /// The pieces as segments of a stream `total` long, each an equal share of it.
    pub fn segments(&self, total: u64) -> Vec<SegmentView> {
        let each = self.each.lock().unwrap();
        let n = each.len().max(1) as u64;
        each.iter()
            .enumerate()
            .map(|(i, (got, len))| {
                let start = total * i as u64 / n;
                let end = total * (i as u64 + 1) / n;
                let frac = match len {
                    Some(l) if *l > 0 => (*got as f64 / *l as f64).min(1.0),
                    _ if *got > 0 => 0.5,
                    _ => 0.0,
                };
                SegmentView {
                    start,
                    cursor: start + ((end - start) as f64 * frac) as u64,
                    end,
                }
            })
            .collect()
    }

    pub fn connections(&self) -> Vec<ConnView> {
        self.conns.lock().unwrap().clone()
    }
}

/// How the pieces of a stream ended.
#[derive(Debug)]
pub enum Ended {
    /// Joined into the stream's file.
    Done(u64),
    Stopped,
    /// A server's error, the disk, the join: the English words.
    Failed(String),
    /// The network stayed down past [`PATIENCE`]: every piece is kept.
    Network(String),
    /// The pieces' addresses are dead and asking for new ones failed (its words): every piece is
    /// kept.
    Gone(String),
    /// Its key's server refused it, after the list was asked again: yt-dlp's to download.
    KeyRefused(String),
    /// Its server refused the pieces from the first on (401, 403), with new addresses and the
    /// way a browser connects too: yt-dlp's to download.
    Refused(String),
}

/// Asks again for the stream's pieces (a refused piece: their addresses expired).
pub type Relist = Arc<dyn Fn() -> Result<Vec<Piece>, String> + Send + Sync>;
