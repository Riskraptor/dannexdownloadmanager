//! A stream the browser loaded, read and downloaded by DDM itself, with no yt-dlp at all: no
//! Python started, no second reading of the page. The browser's player loaded an HLS (`.m3u8`)
//! or DASH (`.mpd`) manifest; DDM reads it ([`read`]: HLS master and media playlists, DASH's
//! templates, timelines, lists and single files), offers its qualities at once, and downloads the
//! one picked through its engine and its own pieces' downloader ([`crate::pieces`]), with the
//! browser's cookies, Referer, Origin and User-Agent on every request ([`Asked`]). ffmpeg joins
//! the picture and the sound only where they come as two streams (the menu says so), or makes
//! the sound an MP3, Opus or FLAC when that is picked; a stream of one is the file it makes,
//! named for what it holds (MPEG-TS pieces make a `.ts`, fMP4's an `.mp4`). The subtitles the
//! manifest lists are offered and fetched too ([`captions`]).
//!
//! It is DDM's own reading and download, lenient (nothing has to match yt-dlp's list, which it
//! replaces): what it can't take (a live stream, DRM, several periods) is left to yt-dlp.
//!
//! What a download keeps to go on later ([`Saved`]): the streams it takes, with the manifest it
//! read them from, so that a resume goes on from the pieces on disk with the stream it had,
//! asking again only when the addresses are dead: the manifest first, then (when yt-dlp is there
//! and the page isn't the stream) the page; a page that is gone is said so, every piece kept.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use url::Url;

use crate::resolve::{Choice, Format, Video};

mod asked;
mod captions;
mod dash;
mod fetch;
mod finish;
mod given;
mod hls;
mod offer;
mod plan;
mod run;
#[cfg(test)]
mod tests;

pub use self::asked::*;
pub use self::captions::Caption;
pub use self::fetch::*;
pub use self::finish::*;
pub use self::given::*;
pub use self::offer::*;
pub use self::plan::*;
pub use self::run::*;

/// How long reading a stream may take (its manifest and one playlist).
pub const READ_BUDGET: Duration = Duration::from_secs(5);

/// A stream's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Hls,
    Dash,
}

/// A stream DDM read: where its manifest came from (after redirects), its formats.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub manifest: Url,
    pub kind: Kind,
    /// The manifest's address's last part, a title of last resort.
    pub title: String,
    /// Seconds.
    pub duration: Option<f64>,
    pub formats: Vec<DFormat>,
    /// The subtitles its manifest lists.
    pub captions: Vec<Caption>,
}

/// One format DDM read: a picture, a sound, or both, and where its bytes are.
#[derive(Clone, Debug, PartialEq)]
pub struct DFormat {
    /// Unique in its stream, the same at each reading of the same manifest.
    pub id: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    /// Kbit/s.
    pub tbr: Option<f64>,
    pub video: bool,
    pub audio: bool,
    /// The file type its bytes make (`ts`, `mp4`, `m4a`, `aac`, `webm`).
    pub ext: String,
    /// Bytes, estimated from its bitrate and the duration.
    pub size: Option<u64>,
    /// HLS: the sound's group it takes (a picture's), or belongs to (a sound's).
    pub group: Option<String>,
    /// A sound's language, and whether its playlist says it is the default one.
    pub language: Option<String>,
    pub default: bool,
    pub source: Source,
    /// An HLS playlist's pieces, when reading the stream read it already: its first run takes
    /// them instead of asking the playlist again (which may answer once).
    pub listed: Option<Vec<crate::pieces::Piece>>,
}

/// Where a format's bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// An HLS media playlist.
    Playlist(Url),
    /// DASH's pieces, the init section first.
    Pieces(Vec<crate::pieces::Piece>),
    /// One file (DASH's `BaseURL` with no pieces).
    File(Url),
}

/// What a text is: an HLS playlist, a DASH manifest, or neither.
pub fn kind_of(text: &str) -> Option<Kind> {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with("#EXTM3U") {
        return Some(Kind::Hls);
    }
    // An XML declaration and comments, then the MPD element.
    let mut rest = t;
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<?") {
            rest = r.split_once("?>").map_or("", |(_, r)| r);
        } else if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.split_once("-->").map_or("", |(_, r)| r);
        } else {
            break;
        }
    }
    let tag = rest.strip_prefix('<')?;
    let name = tag
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next()?;
    let local = name.rsplit(':').next()?;
    (local == "MPD").then_some(Kind::Dash)
}

/// Why a stream can't be DDM's to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Not a manifest (a page, a file), or one DDM doesn't read (several periods, no formats).
    NotOne,
    /// Still being recorded: yt-dlp's to download.
    Live,
    /// Copy-protected (DRM).
    Protected,
    /// It couldn't be fetched.
    Refused(Refused),
}

/// Read the stream at `url`, asked as the browser asked for it, through `opts` (Options' proxy,
/// DNS and network adapter), within [`READ_BUDGET`].
pub async fn read(url: &Url, asked: &Asked, opts: &mdm_engine::Options) -> Result<Read, Unread> {
    match tokio::time::timeout(READ_BUDGET, read_now(url, asked, opts)).await {
        Ok(r) => r,
        Err(_) => Err(Unread::Refused(Refused::Network(
            "no answer in time".into(),
        ))),
    }
}

async fn read_now(url: &Url, asked: &Asked, opts: &mdm_engine::Options) -> Result<Read, Unread> {
    let (at, text) = text(url, url, asked, opts).await.map_err(Unread::Refused)?;
    match kind_of(&text) {
        Some(Kind::Hls) => hls::read(&at, &text, url, asked, opts).await,
        Some(Kind::Dash) => dash::read(&at, &text),
        None => Err(Unread::NotOne),
    }
}

/// The title a stream known only by its address gets: its last part, without its extension.
pub(crate) fn title_of(url: &Url) -> String {
    let last = url
        .path()
        .trim_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    let stem = match last.rfind('.') {
        Some(dot) if dot > 0 => &last[..dot],
        _ => last,
    };
    let title = percent_encoding::percent_decode_str(stem)
        .decode_utf8_lossy()
        .trim()
        .to_owned();
    if title.is_empty() {
        url.host_str().unwrap_or("video").to_owned()
    } else {
        title
    }
}

/// A format id made of `parts`, safe in a file name.
pub(crate) fn id_of(parts: &str) -> String {
    let s: String = parts
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim_matches('-').to_owned();
    if s.is_empty() { "x".into() } else { s }
}

/// `ids` made unique: a second `720p` is `720p-2`.
pub(crate) fn unique(formats: &mut [DFormat]) {
    let mut seen: std::collections::HashMap<String, u32> = Default::default();
    for f in formats.iter_mut() {
        let n = seen.entry(f.id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            f.id = format!("{}-{n}", f.id);
        }
    }
}

/// The bytes `tbr` kbit/s make in `secs` seconds.
pub(crate) fn estimate(secs: Option<f64>, tbr: Option<f64>) -> Option<u64> {
    match (secs, tbr) {
        (Some(s), Some(t)) if s > 0.0 && t > 0.0 => Some((s * t * 125.0) as u64),
        _ => None,
    }
}
