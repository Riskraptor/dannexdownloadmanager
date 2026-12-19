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
//! piece hashes are known. A candidate that holds only parts of the file (a DDM still
//! downloading it) says which ([`Have`]): it is probed there and asked only for those, the new
//! ones as they come. A finder may name candidates later too ([`Finder::later`]: a DDM that
//! starts the same file after this one).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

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
    /// The main server's validators for it, when it sent them (`ETag`, `Last-Modified`): a
    /// finder whose sources know theirs (another DDM's download of it) matches them.
    pub etag: Option<String>,
    pub modified: Option<String>,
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
    /// An address the person gave for the same file ([`Given`]).
    Given,
}

impl Origin {
    /// Which candidates are looked at first when there are many: the file's own server's word
    /// first.
    pub(crate) fn rank(self) -> u8 {
        match self {
            Origin::Given | Origin::Metalink | Origin::Described | Origin::Duplicate => 0,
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
    /// How the progress window names it instead of its host (a peer's computer name).
    pub label: Option<String>,
    /// On the local network: asked directly, never through the proxy (which can't reach it).
    pub local: bool,
    /// The only certificate authorities (DER) its HTTPS certificate is trusted from, when there
    /// are some (another DDM's own): not the system's, for its connections carry its own token.
    pub roots: Vec<Vec<u8>>,
    /// What it holds when it has only parts of the file (None: all of it).
    pub have: Option<Arc<dyn Have>>,
    /// The hash its own copy has, when it says (another DDM's SHA-256 of its finished file):
    /// not an authority's, so it proves nothing by itself; the finished file is checked against
    /// it too, and on a mismatch what this server sent comes again from the main server.
    pub vouched: Option<Hash>,
}

impl Candidate {
    /// `url`, found by `origin`, with nothing else said of it.
    pub fn new(url: Url, origin: Origin) -> Candidate {
        Candidate {
            url,
            origin,
            priority: 0,
            country: None,
            headers: HeaderMap::new(),
            needs_hash: false,
            label: None,
            local: false,
            roots: Vec::new(),
            have: None,
            vouched: None,
        }
    }

    /// The ranges `[from, to)` it holds now, in order; None when it holds the whole file.
    pub fn holds(&self) -> Option<Vec<(u64, u64)>> {
        self.have.as_ref().and_then(|h| h.ranges())
    }
}

/// What a source that holds only parts of the file has now (another DDM still downloading it):
/// asked again and again while it is used, so new parts are taken as they arrive.
pub trait Have: Send + Sync + std::fmt::Debug {
    /// The ranges `[from, to)` it holds now, in order, merged; None once it holds the whole
    /// file.
    fn ranges(&self) -> Option<Vec<(u64, u64)>>;
    /// The ranges its own connections are fetching now (from its main server): this
    /// download's connections to other servers leave them to it, taking the far end of each
    /// instead, so that two computers on the same file share the internet's work.
    fn coming(&self) -> Vec<(u64, u64)> {
        Vec::new()
    }
    /// It no longer answers (gone from the network): left out.
    fn gone(&self) -> bool {
        false
    }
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
    /// Candidates that turn up while `file` downloads, after `find` (another DDM that starts
    /// the same file later): each is probed and proven as it comes. The stream ends, or is
    /// dropped with the download. None: this finder names none later.
    fn later(&self, file: &FileFacts) -> Option<Later> {
        let _ = file;
        None
    }
}

/// Candidates named while a download runs ([`Finder::later`]).
pub type Later = Pin<Box<dyn futures::Stream<Item = Candidate> + Send>>;

/// The same file's other addresses as the person gave them. Their word names the servers and
/// proves nothing: each is compared with the main server's file like every other one, so an
/// address of another version is left out and said.
#[derive(Clone, Debug)]
pub struct Given(pub Vec<Url>);

impl Finder for Given {
    fn name(&self) -> &str {
        "The addresses given for this file"
    }

    fn find<'a>(&'a self, _: &'a FileFacts) -> Pin<Box<dyn Future<Output = Found> + Send + 'a>> {
        let candidates = (0..).zip(&self.0).map(|(priority, url)| Candidate {
            priority,
            ..Candidate::new(url.clone(), Origin::Given)
        });
        let found = Found {
            candidates: candidates.collect(),
            ..Found::default()
        };
        Box::pin(std::future::ready(found))
    }
}
