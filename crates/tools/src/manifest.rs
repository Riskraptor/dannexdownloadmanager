//! An HLS stream's master playlist read the way yt-dlp's generic extractor reads it, for the
//! browser's quality menu (the app's `videolookup.rs`): the qualities, sizes and subtitles
//! `yt-dlp -J` lists for the stream, a second and more sooner (yt-dlp's start alone takes one).
//! Only an optimisation: it takes only what it reads exactly as yt-dlp does, a master playlist of
//! a whole video (VOD) whose every video variant says its resolution, without DRM, and anything
//! else, or any doubt, is None: yt-dlp looks the stream up as before. The parity is checked
//! against yt-dlp's own answers for the same playlists (`tests/fixtures/hls`, yt-dlp 2026.10.26).
//!
//! What yt-dlp does there (`_parse_m3u8_formats_and_subtitles`, then the generic extractor's
//! "Checking m3u8 live status"), mirrored here:
//! - each `#EXT-X-MEDIA` audio rendition with a playlist of its own (`URI`) is a format of sound
//!   alone, `<GROUP-ID>-<NAME>`, with no bitrate; a video rendition with its own (another camera)
//!   isn't mirrored (None);
//! - each variant (`#EXT-X-STREAM-INF` and the address under it) is a format: its bitrate
//!   AVERAGE-BANDWIDTH, else BANDWIDTH, / 1000; its RESOLUTION, FRAME-RATE and CODECS (none:
//!   picture and sound both unknown); a variant whose AUDIO group's first rendition has a
//!   playlist carries no sound (it is merged with one);
//! - `#EXT-X-I-FRAME-STREAM-INF` (trick play) is no format;
//! - each `SUBTITLES` rendition with a playlist is a subtitle language (its LANGUAGE, `und`
//!   without one), with no name;
//! - the duration is the whole seconds of the FIRST format's playlist (the first audio rendition
//!   when there is one, else the first variant), read only when it ends (`#EXT-X-ENDLIST`);
//! - the title is the address's last part without its extension (`master` for `master.m3u8`), of
//!   the address a redirect led to: yt-dlp looks that one up instead;
//! - every format is an `mp4`, listed worst first, as yt-dlp sorts them.
//!
//! Reading it takes two requests ([`fetch`]), the master playlist and that first playlist, with
//! the browser's context for the stream, within 5 s and 2 MB each. Neither a playlist nor its
//! address is ever logged or written anywhere.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::Duration;

use url::Url;

use crate::proc::FromBrowser;
use crate::resolve::{Format, Video};

mod addresses;
mod master;
mod order;
mod requests;
#[cfg(test)]
mod tests;
mod text;

pub use self::requests::*;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::addresses::*;
use self::order::*;
use self::text::*;

/// The most a playlist may hold, counted on the bytes as they come (not the size the server
/// announces).
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
/// Both requests together, redirects included.
pub const BUDGET: Duration = Duration::from_secs(5);
/// Redirects followed for each request.
const MAX_REDIRECTS: usize = 5;
/// The most lines a playlist, formats a master and attributes a line may have: a bigger one is
/// nothing the menu reads.
const MAX_LINES: usize = 100_000;
const MAX_FORMATS: usize = 200;
const MAX_ATTRIBUTES: usize = 64;
/// The longest tag line whose attributes are read: a real one is well under 2 KB, and a match
/// that fails is tried again from later on the line, so a long crafted one costs its square.
const MAX_ATTRIBUTE_LINE: usize = 16 * 1024;

/// A master playlist, read: its formats as yt-dlp lists them before it knows the duration, its
/// subtitle languages, and the playlist whose length is the video's ([`Master::first`]).
#[derive(Debug)]
pub struct Master {
    title: String,
    /// In the order yt-dlp makes them (renditions, then variants).
    formats: Vec<Fmt>,
    subtitles: Vec<String>,
}

/// One format as yt-dlp makes it of a rendition or a variant.
#[derive(Clone, Debug)]
struct Fmt {
    id: String,
    url: Url,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    /// yt-dlp's codecs: `none` (not there), a name, or unknown.
    vcodec: Option<String>,
    acodec: Option<String>,
    /// Kbit/s.
    tbr: Option<f64>,
}

impl Fmt {
    fn video(&self) -> bool {
        self.vcodec.as_deref() != Some("none")
    }

    fn audio(&self) -> bool {
        self.acodec.as_deref() != Some("none")
    }
}

/// Doubt: something yt-dlp may read otherwise than DDM would. The stream is left to yt-dlp.
struct Doubt;
