//! labserver: an HTTP Range server with a request log and fault injection.
//! Used in-process by Dannex Download Manager's tests and standalone for the behaviour lab (notes/BEHAVIOR-LAB.md).

mod catch;
pub mod content;
pub mod debrid;
pub mod debrid_torrents;
pub mod drive;
pub mod ed2k;
pub mod faults;
mod feeds;
mod films;
pub mod ftp;
pub mod lists;
mod media;
mod metalinks;
mod mirrors;
mod on_air;
mod paced;
mod pagedata;
mod pages;
mod players;
mod podcast;
mod server;
mod site;
mod stream_subs;
mod streams;
pub mod tube;
pub mod web;

pub use faults::Faults;
pub use server::{Client, Config, HELP, Held, LabServer, LogEntry, LogSink, SlotHold};
