//! Torrent search for Dannex Download Manager: torrents found on the public BitTorrent DHT,
//! indexed on this computer, searched there. Off until the person turns it on; DDM hosts
//! nothing and shares no index, it reads what the DHT's nodes say they track.
//!
//! * [`dht`]: a read-only DHT client (BEP 5, 43) that asks nodes for samples of the torrents
//!   they track (BEP 51) and for a torrent's peers and swarm size (BEP 33).
//! * [`wire`]: a torrent's metadata from a peer (BEP 9, 10), its names only or the whole of it.
//! * [`info`] and [`kind`]: what the metadata says (name, files, sizes) and what it mostly is.
//! * [`index`]: SQLite's full-text search on this computer, ranked, filtered, kept to a size.
//! * [`crawler`]: the above together, within the connection's share the person gives it
//!   ([`budget`]).
//! * [`fetch`]: one torrent's metadata on demand (a magnet link or hash typed in the search).

pub mod bencode;
pub mod budget;
pub mod crawler;
pub mod dht;
pub mod fetch;
pub mod id;
pub mod index;
pub mod info;
pub mod kind;
pub mod krpc;
pub mod stats;
pub mod wire;

pub use budget::Budget;
pub use crawler::{Crawler, Settings};
pub use dht::Dht;
pub use id::Id;
pub use index::{Details, Filters, Hit, Index, Order, Results, Totals};
pub use info::{File, Torrent};
pub use kind::Kind;
pub use stats::{Counters, Snapshot};
pub use wire::Want;
