//! eD2k links (`ed2k://|file|name|size|hash|/`) for Dannex Download Manager: the eDonkey2000
//! network's server and client protocols, written from the public protocol descriptions (no
//! other client's code).
//!
//! - [`link`]: the links (a file, a server, a server list), read and written.
//! - [`hash`]: eD2k's MD4 hash of 9,728,000-byte parts and the root hash of their hashes.
//! - [`servermet`]: `server.met` server lists.
//! - [`Client`]: one per program. It logs in to one server at a time with DDM's user hash, offers
//!   the files it downloads (and nothing else), asks the server for their sources, listens for
//!   other clients when allowed, and shares the parts it has checked within an upload limit.
//! - [`Download`]: one file. Its peers are asked for the file's parts (180 KB blocks, compressed
//!   or not, several peers at once); each part is checked against its hash as it completes, the
//!   whole file against the link's hash at the end; it resumes from DDM's own part file and resume
//!   state (`.ddm.part`, `.ddm.json`).
//!
//! Not done (docs/ed2k.md): Kad, protocol obfuscation, source exchange, web sources (`s=`).

pub mod hash;
pub mod link;
pub mod servermet;

mod client;
mod download;
mod opcodes;
mod parts;
mod peer;
mod server;
mod state;
mod tags;
mod view;
mod wire;

/// The fake eD2k network of the tests, and of mdm-labserver's `--ed2k` (the `lab` feature).
#[cfg(any(test, feature = "lab"))]
pub mod fake;
#[cfg(test)]
mod tests;

pub use client::{Client, Config, Timings};
pub use download::{Download, Options, move_unfinished, saved_progress};
pub use hash::Md4Hash;
pub use link::{FileLink, Link, LinkError, ServerAddr};
pub use servermet::{ServerInfo, parse_server_met};
pub use view::{Failure, PeerState, PeerView, Phase, ServerView, View};

/// An eD2k part: each is hashed on its own, and a file's hash is the hash of its parts' hashes.
pub const PART_SIZE: u64 = 9_728_000;

/// What a client asks of another at a time: 180 KB, a part's blocks the last one shorter.
pub const BLOCK_SIZE: u64 = 184_320;

/// The largest file eD2k describes (256 GiB, its 64-bit sizes).
pub const MAX_FILE_SIZE: u64 = 0x40_0000_0000;

/// The client's name other clients and servers see.
pub const CLIENT_NAME: &str = "Dannex Download Manager";

/// A new random user hash: DDM's identity on the network, kept in its settings so that servers and
/// other clients know it again (its place in their upload queues).
pub fn new_user_hash() -> Md4Hash {
    rand::random()
}

/// A user hash written as 32 hex digits (settings), read back; None for anything else.
pub fn user_hash_from_hex(s: &str) -> Option<Md4Hash> {
    let bytes = hex::decode(s.trim()).ok()?;
    bytes.try_into().ok()
}
