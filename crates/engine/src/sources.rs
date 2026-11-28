//! Other servers with the same file (multi-source): found while a download starts, proven the
//! same file, then used beside the main address, each connection asking whichever server brings
//! the most. The download itself never waits for any of it.
//!
//! - `links`: what a server's headers say (RFC 6249 duplicates, Metalinks, hashes)
//! - `networks`: known mirror networks and their public lists, published hash files
//! - `known`: the same file this DDM downloads from another address
//! - `probe`: a quick look at a candidate (latency, a small range, the same bytes?)
//! - `proof`: when another server's bytes may go into the file (pure rules)
//! - `schedule`: which server a free connection asks, when one is too slow (pure rules)
//! - `fetch`: the redirects walked again, small texts (lists, hash files) and the lists kept
//! - `discover`: the above run together, in the background, for one download
//! - `live`: what a running download's servers are doing, for its progress window
//!
//! More kinds of sources plug in as a [`Finder`] (`Options::finders`): another computer's DDM on
//! the home network that has the file, say. A finder only names candidates; they are probed and
//! proven like the others, and one marked `needs_hash` is used only when the file's hash or
//! piece hashes are known (a peer serves bytes, it doesn't vouch for them).

use std::future::Future;
use std::pin::Pin;

use reqwest::header::HeaderMap;
use url::Url;

use crate::verify::{Hash, Pieces};

pub(crate) mod discover;
pub(crate) mod fetch;
pub(crate) mod known;
pub mod links;
pub mod live;
pub(crate) mod networks;
pub(crate) mod probe;
pub(crate) mod proof;
pub(crate) mod schedule;

pub use self::live::Live;

/// What a download knows of its file when it looks for other servers.
#[derive(Clone, Debug)]
pub struct FileFacts {
    /// The address the user gave.
    pub url: Url,
    /// Where its bytes come from, its redirects followed.
    pub final_url: Url,
    /// The file's name.
    pub name: String,
    pub size: u64,
    /// Its whole-file hash, when known (the user's, the server's).
    pub hash: Option<Hash>,
    /// The user's country (ISO 3166 two letters, upper case), when known: servers there first.
    pub country: Option<String>,
}

/// Where a candidate came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// A Metalink document the user opened (`Options::mirrors`).
    Metalink,
    /// The server's own `Link: rel=duplicate` (RFC 6249, MirrorBrain, mirrorbits).
    Duplicate,
    /// A Metalink document beside the file (`rel=describedby`, `FILE.meta4`).
    Described,
    /// A mirror network's public list (`networks`).
    Network,
    /// The same file this DDM downloads from another address (`known`).
    Elsewhere,
    /// Another kind of source, from a plugged-in [`Finder`].
    Peer,
}

impl Origin {
    /// Which candidates are looked at first when there are many: the file's own server's word
    /// first.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Origin::Metalink | Origin::Described | Origin::Duplicate => 0,
            Origin::Peer => 1,
            Origin::Network => 2,
            Origin::Elsewhere => 3,
        }
    }
}

/// Another server that may have the same file.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub url: Url,
    pub origin: Origin,
    /// Lower first (a Link's `pri`, a Metalink's priority, a list's order).
    pub priority: u32,
    /// Its country (two letters, upper case), when said.
    pub country: Option<String>,
    /// Headers of its own (a peer's token): never the download's, whose cookies, logins and
    /// referrer stay with the main address.
    pub headers: HeaderMap,
    /// Used only when the file's hash or piece hashes are known.
    pub needs_hash: bool,
}

/// What a finder found: candidates, and what it learnt of the file (a Metalink beside it has
/// its hashes too). Hashes count only from an authority: see [`Finder::find`].
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub candidates: Vec<Candidate>,
    pub hash: Option<Hash>,
    pub pieces: Option<Pieces>,
}

/// Finds other servers with the same file. The built-in ones read the server's headers, a
/// Metalink beside the file, mirror networks' lists and this DDM's other downloads; more plug in
/// through `Options::finders`.
///
/// A finder may report a hash or piece hashes only when they come from the file's own
/// authority (its project's server, over https): they decide which bytes are kept. A finder
/// whose candidates only serve bytes marks them `needs_hash`.
pub trait Finder: Send + Sync + std::fmt::Debug {
    /// Its name, for the download's log.
    fn name(&self) -> &str;
    /// Candidates for `file`; it may take a few seconds (the download goes on meanwhile).
    fn find<'a>(&'a self, file: &'a FileFacts) -> Pin<Box<dyn Future<Output = Found> + Send + 'a>>;
}
