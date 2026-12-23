//! Dannex Download Manager download engine. See notes/ENGINE.md.

pub mod agent;
mod browserlike;
pub mod carry;
pub mod cookies;
pub mod disk;
pub mod dns;
pub mod download;
pub mod family;
pub mod ftp;
pub mod hosts;
mod html;
pub mod limiter;
pub mod metalink;
pub mod naming;
pub mod net;
pub mod networks;
pub mod pac;
pub mod planner;
pub mod relocate;
pub mod remote;
pub mod server;
pub mod sharing;
pub mod sites;
pub mod sources;
pub mod sparse;
pub mod state;
pub mod tls;
pub mod unlock;
pub mod verify;

pub use browserlike::{BrowserAnswer, BrowserConnection, refuses_programs};
pub use dns::{Dns, DnsChoice, DnsError};
pub use download::{
    Begin, Destination, Doubt, Download, Error, Event, FileHook, KeptAnswer, NetKind, NetworkState,
    NetworkView, Networks, Options, Outcome, ProbeInfo, Proxy, Request, Snapshot, fetch,
    hop_client, http_client, probe, probe_kept, supported,
};
pub use net::{NetError, Route};
pub use server::Server;
pub use sites::Refusal;
pub use tls::fault::CertFault;
pub use unlock::{ServiceFault, Unlocked, Unlocker};
