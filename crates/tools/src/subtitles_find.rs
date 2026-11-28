//! Find subtitles for a video: the providers asked in parallel, the best match in the person's
//! languages, and its text made safe to keep beside the video.
//!
//! - **Providers** ([`Provider`]): Gestdown (Addic7ed's and SuperSubtitles' series, a public API
//!   without a key: `gestdown`) by default; OpenSubtitles.com with the person's own API key, and
//!   their login for more downloads a day (`opensubtitles`: its API takes a key on every request,
//!   and an open-source program can't keep one of its own secret). Each is asked with a short
//!   time limit; one down never holds the others (`search`). A polite User-Agent naming DDM
//!   ([`crate::USER_AGENT`]), the providers' 429s and their `Retry-After` respected, searches kept
//!   for a while (`cache`).
//! - **Matching** (`rank`): by the file's OpenSubtitles hash first ([`moviehash`]: its size and
//!   its first and last 64 KiB, so a torrent with those pieces has one too), then by its name
//!   (`name`: the title, year, a series' season and episode, the release's group and source,
//!   for subtitles timed to that release). One clearly right is taken by itself ([`Found::clear`]).
//! - **What is kept** (`archive`, `text`): a zip's or a gzip's subtitle file picked, nothing else
//!   read out of it; the text converted to UTF-8 from whatever it was (`chardetng`, with the
//!   language's hint) and accepted only as SubRip, ASS/SSA or WebVTT, within a size limit;
//!   written beside the video as `<video name>.<lang>.srt` (`save`).
//!
//! Nothing here logs or shows anything: the app words the outcome ([`Problem`]).

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

mod archive;
mod cache;
mod gestdown;
mod hash;
mod http;
pub mod langs;
mod name;
mod opensubtitles;
mod rank;
mod save;
mod search;
#[cfg(test)]
mod tests;
mod text;

pub use archive::{MAX_DOWNLOAD, MAX_FILE};
pub use hash::{CHUNK, moviehash, moviehash_file, moviehash_reader};
pub use name::{Parsed, Source, parse};
pub use rank::{rank, release_match};
pub use save::{path_for, save};
pub use search::{fetch, search};
pub use text::{Format, decode, format_of};

/// Gestdown's API (a proxy of Addic7ed and SuperSubtitles, for series), asked without a key.
pub const GESTDOWN: &str = "https://api.gestdown.info";
/// OpenSubtitles.com's REST API: the person's own key on every request.
pub const OPENSUBTITLES: &str = "https://api.opensubtitles.com/api/v1";
/// Where a person gets their own OpenSubtitles API key (a free account's "API consumers").
pub const OPENSUBTITLES_KEYS: &str = "https://www.opensubtitles.com/en/consumers";

/// Who is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Provider {
    Gestdown,
    OpenSubtitles,
}

impl Provider {
    /// Its name, as people know it (not translated).
    pub fn name(self) -> &'static str {
        match self {
            Provider::Gestdown => "Gestdown",
            Provider::OpenSubtitles => "OpenSubtitles",
        }
    }
}

/// The person's own OpenSubtitles account: the API key (required) and, optionally, their login
/// (more downloads a day than without).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenSubtitles {
    /// The API's address ([`OPENSUBTITLES`]; a test's server).
    pub base: String,
    pub key: String,
    pub user: String,
    pub password: String,
}

/// What a search may ask and how.
#[derive(Clone, Debug)]
pub struct Config {
    /// DDM's own connection settings (Options' proxy, DNS and network adapter), as DDM itself.
    pub net: mdm_engine::Options,
    /// Gestdown's address ([`GESTDOWN`]); None: not asked.
    pub gestdown: Option<String>,
    /// OpenSubtitles with the person's key; None: not asked.
    pub opensubtitles: Option<OpenSubtitles>,
    /// Where searches are kept between runs (None: in memory only).
    pub cache: Option<PathBuf>,
    /// How long each provider is given (each request, and its whole search at most twice that).
    pub timeout: Duration,
}

impl Config {
    /// The keyless providers only, with DDM's connection `net`.
    pub fn new(net: mdm_engine::Options) -> Config {
        Config {
            net,
            gestdown: Some(GESTDOWN.to_owned()),
            opensubtitles: None,
            cache: None,
            timeout: Duration::from_secs(10),
        }
    }

    /// The providers asked.
    pub fn providers(&self) -> Vec<Provider> {
        let mut v = Vec::new();
        if self.gestdown.is_some() {
            v.push(Provider::Gestdown);
        }
        if self
            .opensubtitles
            .as_ref()
            .is_some_and(|o| !o.key.trim().is_empty())
        {
            v.push(Provider::OpenSubtitles);
        }
        v
    }
}

/// What is searched for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    /// The video's name read ([`parse`]).
    pub name: Parsed,
    /// Its size in bytes, when known.
    pub size: Option<u64>,
    /// Its OpenSubtitles hash ([`moviehash`]), when its first and last 64 KiB were there.
    pub hash: Option<String>,
    /// The languages wanted, the most wanted first ([`langs::wanted`]).
    pub langs: Vec<String>,
}

/// A subtitle a provider has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub provider: Provider,
    /// What the provider downloads it by (a file id, an address on it).
    pub id: String,
    /// Its language ([`langs`]' code: "en", "pt-br").
    pub lang: String,
    /// The release(s) it was made for ("Show.S01E02.1080p.WEB-DL-GRP"), or the provider's note.
    pub release: String,
    /// The film's or the episode's title, as the provider has it.
    pub title: String,
    pub year: Option<u32>,
    /// A series' season and episode.
    pub episode: Option<(u32, u32)>,
    pub downloads: Option<u64>,
    /// Its rating, 0 to 10.
    pub rating: Option<f32>,
    /// The provider found it by this file's hash: timed to this very file.
    pub hash_match: bool,
    pub hearing_impaired: bool,
    /// Only the foreign parts (signs, other languages' lines).
    pub forced: bool,
    /// Translated by a machine.
    pub machine: bool,
    /// Where the provider has it from ("Addic7ed"), shown beside it; empty: the provider itself.
    #[serde(default)]
    pub via: String,
    /// How well it fits ([`rank`]); higher is better.
    #[serde(default)]
    pub score: i32,
}

impl Candidate {
    /// The name shown for where it comes from.
    pub fn source(&self) -> &str {
        if self.via.is_empty() {
            self.provider.name()
        } else {
            &self.via
        }
    }
}

/// A search's outcome: the candidates best first, what went wrong where, and whether the first
/// is clearly the one (taken without asking).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub candidates: Vec<Candidate>,
    pub problems: Vec<(Provider, Problem)>,
    pub clear: bool,
}

impl Found {
    /// Every provider asked was out of reach: the computer is offline (or its connection is).
    pub fn offline(&self, asked: usize) -> bool {
        asked > 0
            && self.candidates.is_empty()
            && self.problems.len() == asked
            && self.problems.iter().all(|(_, p)| *p == Problem::Offline)
    }
}

/// Subtitle text ready to keep: UTF-8, in one of the formats a player reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    pub text: String,
    pub format: Format,
    pub lang: String,
}

/// What went wrong, for the app to word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Out of reach (no network, no name lookup, refused).
    Offline,
    /// It answered with a server error, or not in time.
    Unavailable,
    /// Too many requests: it asked to wait.
    RateLimited,
    /// The OpenSubtitles key (or login) isn't accepted.
    KeyRefused,
    /// The day's downloads are used up; when they come back (the provider's words), if said.
    Quota(Option<String>),
    /// What came isn't a subtitle file DDM keeps (another format, a web page, an archive of
    /// something else).
    NotSubtitle,
    /// Larger than any subtitle file ([`MAX_DOWNLOAD`], [`MAX_FILE`]).
    TooBig,
    /// It couldn't be written beside the video (the reason, as the system said it).
    Disk(String),
}
