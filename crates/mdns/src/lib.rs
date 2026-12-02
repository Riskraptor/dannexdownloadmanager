//! Dannex Download Manager's own Multicast DNS and DNS-SD (RFC 6762, RFC 6763): while DDM listens
//! on the local network (its remote control, LAN Boost), it says so as a `_ddm._tcp` service, so
//! that DDM's phone app and the other DDMs find it at its address of the moment, and it finds
//! the other DDMs the same way. No system service is needed (Windows has no Bonjour of its own
//! for programs), and none is in the way: port 5353 is shared with whatever else uses it.
//!
//! * [`message`]: DNS messages, read from anything the network sends, every length checked.
//! * [`records`]: a service's records, and what answers which question; each network is given
//!   its own addresses only (a phone on the Wi-Fi is never told a cable's address).
//! * [`cache`]: what a browser heard, each record for its TTL, put together as services.
//! * [`net`]: the interfaces with their networks, the multicast sockets.
//! * `run`: the task that probes, announces, answers, browses, and says goodbye.
//!
//! Tests use [`Transport::Unicast`]: everything on 127.0.0.1, sent to the addresses given, so no
//! socket is ever opened on the network (and no firewall asks about the test program).

pub mod cache;
pub mod message;
pub mod net;
pub mod records;
mod run;

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use cache::Found;
pub use records::Service;

/// How a DDM speaks Multicast DNS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transport {
    /// Port 5353 and its groups, on the networks of the addresses given
    /// ([`Mdns::set_addresses`]).
    Multicast,
    /// Tests: a socket at `bind` (127.0.0.1), everything said sent to `peers`, every question
    /// answered to whoever asked.
    Unicast {
        bind: SocketAddr,
        peers: Vec<SocketAddr>,
    },
}

/// What the responder is doing (Options shows why DDM may not be found).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No network to work on yet.
    NoNetwork,
    Running,
    /// Port 5353 is held by a program that doesn't share it: DDM can't be found by its name,
    /// only at the address shown.
    PortTaken,
}

pub(crate) struct Shared {
    pub(crate) cache: Mutex<cache::Cache>,
    pub(crate) status: Mutex<Status>,
    /// The instance's name as advertised (after a rename).
    pub(crate) instance: Mutex<Option<String>>,
}

/// A responder and browser: one per program, cheap to share. Dropped, it stops at once (without
/// its goodbye: [`Mdns::stop`] says it).
pub struct Mdns {
    shared: Arc<Shared>,
    tx: tokio::sync::mpsc::UnboundedSender<run::Cmd>,
    task: tokio::task::JoinHandle<()>,
    local: Option<SocketAddr>,
}

impl Mdns {
    /// Starts on `rt`, speaking as `transport` says. In multicast, nothing is opened before
    /// [`Mdns::set_addresses`] names the networks.
    pub fn start(rt: &tokio::runtime::Handle, transport: Transport) -> std::io::Result<Mdns> {
        let unicast = match &transport {
            Transport::Unicast { bind, .. } => {
                let s = std::net::UdpSocket::bind(bind)?;
                s.set_nonblocking(true)?;
                Some(s)
            }
            Transport::Multicast => None,
        };
        let local = unicast.as_ref().and_then(|s| s.local_addr().ok());
        let _enter = rt.enter();
        let unicast = unicast.map(tokio::net::UdpSocket::from_std).transpose()?;
        let shared = Arc::new(Shared {
            cache: Mutex::default(),
            status: Mutex::new(if unicast.is_some() {
                Status::Running
            } else {
                Status::NoNetwork
            }),
            instance: Mutex::default(),
        });
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let task = rt.spawn(run::run(shared.clone(), transport, unicast, rx));
        Ok(Mdns {
            shared,
            tx,
            task,
            local,
        })
    }

    /// The addresses DDM listens on: their networks are worked on, and they are the service's.
    pub fn set_addresses(&self, addrs: Vec<IpAddr>) {
        let _ = self.tx.send(run::Cmd::Addresses(addrs));
    }

    /// Advertise `service` (its `addrs` are ignored: [`Mdns::set_addresses`]'s are), or stop
    /// advertising (None: a goodbye).
    pub fn advertise(&self, service: Option<Service>) {
        let _ = self.tx.send(run::Cmd::Advertise(service));
    }

    /// Look for services of type `ty` (`_ddm._tcp.local.`), from now on.
    pub fn browse(&self, ty: &str) {
        let _ = self.tx.send(run::Cmd::Browse(ty.to_owned()));
    }

    /// Ask the network again now (woken up, a network changed).
    pub fn query_now(&self) {
        let _ = self.tx.send(run::Cmd::Query);
    }

    /// The services of type `ty` found, as known now.
    pub fn found(&self, ty: &str) -> Vec<Found> {
        self.shared
            .cache
            .lock()
            .unwrap()
            .found(&message::Name::parse(ty), Instant::now())
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    /// The instance's name as advertised now (another computer may have had the one asked for).
    pub fn instance(&self) -> Option<String> {
        self.shared.instance.lock().unwrap().clone()
    }

    /// Where a unicast transport listens (tests).
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.local
    }

    /// Say goodbye on every network (waits for it, half a second at most), then stop.
    pub fn stop(&self) {
        let (tx, rx) = std::sync::mpsc::channel();
        if self.tx.send(run::Cmd::Stop(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_millis(500));
        }
        self.task.abort();
    }
}

impl Drop for Mdns {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests;
