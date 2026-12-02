//! How paired DDMs find each other on the local network, quietly: a `hello` broadcast when LAN
//! Boost is turned on, when the computer's addresses change and every few minutes, answered only
//! by the DDMs it is tagged for (`packet`: nobody else can read it); a Pair window's `pair`
//! announcement every second while it is open. Nothing is sent or listened for while LAN Boost
//! is off. IPv4 broadcast only (a home network has it; IPv6 has no broadcast): the limited
//! broadcast and each private address's /24 one, which home routers use, and a cable's
//! 169.254/16 (two computers wired straight together), and each paired DDM's last address
//! directly. Packets from anything but a private, link-local or loopback address are ignored.
//! Beside them (`nearby`): the DDMs heard by their name (mDNS: IPv6 too), the paired ones asked
//! directly at their last address, and everything again at once after sleep.

mod nearby;
pub mod packet;
mod socket;

use std::net::SocketAddr;
use std::sync::Arc;

use crate::{Discovery, Inner};

/// What the running discovery is asked to send now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Say {
    Hello,
    Pair,
}

/// Discovery while LAN Boost is on.
pub(crate) struct Running {
    task: tokio::task::JoinHandle<()>,
    tx: tokio::sync::mpsc::UnboundedSender<Say>,
    /// Where it listens.
    pub(crate) local: Option<SocketAddr>,
}

impl Running {
    pub(crate) fn say(&self, what: Say) {
        let _ = self.tx.send(what);
    }

    pub(crate) fn stop(self) {
        self.task.abort();
    }
}

/// Where announcements go.
#[derive(Clone, Debug)]
pub(crate) enum Targets {
    Broadcast,
    Fixed(Vec<SocketAddr>),
}

/// Starts discovery as `how` says (None: off, or its port is taken: paired DDMs are then found at
/// their last addresses).
pub(crate) fn start(inner: &Arc<Inner>, how: &Discovery) -> Option<Running> {
    let (bind, targets) = match how {
        Discovery::Off => return None,
        Discovery::Broadcast => (
            SocketAddr::from(([0, 0, 0, 0], packet::PORT)),
            Targets::Broadcast,
        ),
        Discovery::Fixed { bind, to } => (*bind, Targets::Fixed(to.clone())),
    };
    let mut tries = 0;
    let sock = loop {
        match std::net::UdpSocket::bind(bind) {
            Ok(s) => break s,
            // The discovery stopped just before (a setting changed) may hold the port a moment
            // longer: its task ends at its next turn.
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && tries < 25 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => {
                tracing::warn!(
                    "LAN Boost: discovery can't listen ({e}); paired DDMs at their last addresses"
                );
                return None;
            }
        }
    };
    let ok = sock.set_nonblocking(true).is_ok()
        && (matches!(targets, Targets::Fixed(_)) || sock.set_broadcast(true).is_ok());
    if !ok {
        return None;
    }
    let local = sock.local_addr().ok();
    let _rt = inner.rt.enter();
    let sock = tokio::net::UdpSocket::from_std(sock).ok()?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let task = inner
        .rt
        .spawn(socket::run(Arc::downgrade(inner), sock, targets, rx));
    Some(Running { task, tx, local })
}
