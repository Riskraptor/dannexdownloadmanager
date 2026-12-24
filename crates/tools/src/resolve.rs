//! What a page holds, by `yt-dlp -J`: the title and the formats, turned into the few choices a
//! person picks from (one per resolution, plus audio only), as IDM's video panel offers them.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::proc::{self, ProcError};

mod audio;
mod captions;
mod info;
mod kinds;
mod lookup;
mod offer;
mod select;
mod shape;
mod subtitles;
#[cfg(test)]
mod tests;
mod types;

pub use self::audio::*;
pub use self::info::*;
pub use self::kinds::*;
pub use self::lookup::*;
pub use self::offer::*;
pub use self::select::*;
pub use self::shape::*;
pub use self::subtitles::*;
pub(crate) use self::types::mend;

#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub title: String,
    /// Seconds.
    pub duration: Option<f64>,
    pub formats: Vec<Format>,
    /// The uploader's subtitles, by name (#68).
    pub subtitles: Vec<Track>,
    /// The site's automatic captions (speech recognition, and their machine translations).
    pub automatic: Vec<Track>,
    /// The language the video is spoken in, when the site says (`en`, `pt-BR`).
    pub language: Option<String>,
    /// A plain file at this address, not a page or a stream (yt-dlp's `direct`). yt-dlp says
    /// nothing of its size then: the server is asked (`needs_size`, #320).
    pub direct: bool,
    /// Read by yt-dlp's generic page reader (no reader of its own for the site), or by DDM from
    /// a stream's address (`direct`): its title is the page's `<title>` or the address's name,
    /// not the video's or the song's, which the browser's player knows.
    pub generic: bool,
    /// How many chapters its page lists; none for fewer than two.
    pub chapters: usize,
    /// A live broadcast going on now (yt-dlp's `is_live`): recorded, from its start or from now
    /// (`video::Take::live`), not downloaded to an end it doesn't have yet.
    pub live: bool,
}

impl Video {
    /// A plain file whose size nobody has said yet.
    pub fn needs_size(&self) -> bool {
        self.direct && self.formats.iter().all(|f| f.size.is_none())
    }

    /// The size the file's server said.
    pub fn set_size(&mut self, size: u64) {
        for f in &mut self.formats {
            f.size = Some(size);
            f.exact = true;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Format {
    pub id: String,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video: bool,
    pub audio: bool,
    /// Bytes, exact or estimated.
    pub size: Option<u64>,
    /// `size` is the site's own count (yt-dlp's `filesize`, a server's length), not an estimate
    /// (`filesize_approx`, bitrate × duration).
    pub exact: bool,
    /// Kbit/s, when the site says (a stream's variants differ by it alone).
    pub tbr: Option<f64>,
    /// Comes as an HLS stream (yt-dlp's `protocol` `m3u8`, `m3u8_native`): its pieces make a
    /// proper file only once ffmpeg has put them into one (#569).
    pub hls: bool,
    /// The sound's channels when the site says (yt-dlp's `audio_channels`): 2 for stereo, 6 for
    /// YouTube's 5.1 tracks ([`stereo_first`]).
    pub channels: Option<u32>,
    /// What the picture and the sound are coded as, when the site says (`avc1.640028`,
    /// `mp4a.40.2`); none for what isn't there.
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    /// The picture has a high dynamic range (yt-dlp's `dynamic_range`: HDR10, HLG, DV...).
    pub hdr: bool,
    /// The language spoken in the sound, when the site says (a dubbed video's tracks).
    pub language: Option<String>,
}

/// One line of the choice list: what to show and what to ask yt-dlp for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    /// yt-dlp's `-f` selector.
    pub selector: String,
    /// The container of the result (for the file name).
    pub ext: String,
    /// Bytes: the size of the very formats yt-dlp downloads for `selector` ([`choices`]).
    pub size: Option<u64>,
    /// `size` is an estimate (a format's `filesize_approx`, a bitrate × the duration, a
    /// conversion's): shown as one ("~1.2 GB") until the download knows the real size.
    pub approx: bool,
}

impl Choice {
    /// What the choice is, whatever its label's language and its size: `v<height>` for a
    /// resolution (merged or not), `audio` for the sound as the site has it, `mp3-<kbps>` (`0`:
    /// its best variable bitrate), `opus`, `flac`; none for a format offered by its ID (a plain
    /// file, a stream's variant by bitrate). The browser's quality menu matches the list it reads
    /// from the page itself with DDM's by it, row for row.
    pub fn key(&self) -> Option<String> {
        let s = self.selector.as_str();
        let height = s
            .strip_prefix("bv*[height=")
            .or_else(|| s.strip_prefix("b[height="))
            .and_then(|rest| rest.split(']').next())
            .and_then(|h| h.parse::<u32>().ok())
            // (Not one that asks for more than its height: `kinds`.)
            .filter(|h| {
                s == format!("bv*[height={h}]+ba/b[height={h}]") || s == format!("b[height={h}]")
            });
        if let Some(h) = height {
            return Some(format!("v{h}"));
        }
        if s == "ba" {
            return Some("audio".into());
        }
        if let Some(kbps) = s.strip_prefix(MP3) {
            return mp3_quality(s).map(|_| format!("mp3-{kbps}"));
        }
        match s {
            OPUS => Some("opus".into()),
            FLAC => Some("flac".into()),
            _ => None,
        }
    }
}
