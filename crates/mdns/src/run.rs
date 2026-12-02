//! The responder and browser at work (one task): what it hears, what it answers, and when it
//! speaks. A service is probed for (does another host have its name?), announced twice a second
//! apart, answered on each network with that network's addresses, and said goodbye to when it
//! goes or moves. Browsing asks at once, then less and less often (up to once a minute), and
//! again when asked to (`Cmd::Query`: woken up, a network change).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::message::{Message, Name, Question, TYPE_PTR};
use crate::net::{self, Iface};
use crate::records::{self, Service};
use crate::{Shared, Status, Transport};

pub(crate) enum Cmd {
    /// The addresses DDM listens on: the networks to work on.
    Addresses(Vec<IpAddr>),
    Advertise(Option<Service>),
    Browse(String),
    /// Ask the network again now.
    Query,
    /// Say goodbye, then end (the sender is told).
    Stop(std::sync::mpsc::Sender<()>),
}

/// A probe's questions go this often, this many times, before the name is taken as free.
const PROBE_EVERY: Duration = Duration::from_millis(250);
const PROBES: u32 = 2;
/// The announcements after it: two, a second apart.
const ANNOUNCE_GAP: Duration = Duration::from_secs(1);
/// Browsing asks again after 1 s, then twice as long each time, up to this.
const QUERY_MOST: Duration = Duration::from_secs(60);
/// The largest packet read or sent.
const PACKET_MOST: usize = 9000;

enum Socks {
    Multicast {
        v4: Option<UdpSocket>,
        v6: Option<UdpSocket>,
        /// The interfaces worked on: an IPv4 address of each, and their indexes.
        on_v4: Vec<Ipv4Addr>,
        on_v6: Vec<u32>,
    },
    Unicast {
        sock: UdpSocket,
        peers: Vec<SocketAddr>,
    },
}

struct Here {
    shared: Arc<Shared>,
    socks: Socks,
    ifaces: Vec<Iface>,
    addrs: Vec<IpAddr>,
    /// The service as asked for, and as it is advertised (its instance renamed after a
    /// conflict).
    asked: Option<Service>,
    service: Option<Service>,
    /// Probes left to send, then the announcements' times.
    probes: u32,
    next_probe: Option<Instant>,
    announce: Vec<Instant>,
    types: Vec<Name>,
    next_query: Option<Instant>,
    query_every: Duration,
}

pub(crate) async fn run(
    shared: Arc<Shared>,
    transport: Transport,
    unicast: Option<UdpSocket>,
    mut rx: UnboundedReceiver<Cmd>,
) {
    let socks = match (transport, unicast) {
        (Transport::Unicast { peers, .. }, Some(sock)) => Socks::Unicast { sock, peers },
        _ => Socks::Multicast {
            v4: None,
            v6: None,
            on_v4: Vec::new(),
            on_v6: Vec::new(),
        },
    };
    let mut here = Here {
        shared,
        socks,
        ifaces: Vec::new(),
        addrs: Vec::new(),
        asked: None,
        service: None,
        probes: 0,
        next_probe: None,
        announce: Vec::new(),
        types: Vec::new(),
        next_query: None,
        query_every: Duration::from_secs(1),
    };
    let mut b4 = vec![0u8; PACKET_MOST];
    let mut b6 = vec![0u8; PACKET_MOST];
    loop {
        let deadline = here.deadline();
        let got = {
            let (s4, s6) = here.sockets();
            tokio::select! {
                cmd = rx.recv() => Got::Cmd(cmd),
                r = recv(s4, &mut b4) => Got::Packet(r.map(|(n, f)| (b4[..n].to_vec(), f))),
                r = recv(s6, &mut b6) => Got::Packet(r.map(|(n, f)| (b6[..n].to_vec(), f))),
                () = sleep_until(deadline) => Got::Time,
            }
        };
        match got {
            Got::Cmd(None) => return,
            Got::Cmd(Some(Cmd::Stop(done))) => {
                here.goodbye().await;
                // The sockets let go before the caller hears it stopped (it may take the same
                // port again at once).
                drop(here);
                let _ = done.send(());
                return;
            }
            Got::Cmd(Some(cmd)) => here.command(cmd).await,
            // Windows reports an earlier packet's ICMP "port unreachable" on the next read.
            Got::Packet(Err(_)) => {}
            Got::Packet(Ok((bytes, from))) => here.heard(&bytes, from).await,
            Got::Time => here.timers().await,
        }
    }
}

enum Got {
    Cmd(Option<Cmd>),
    Packet(std::io::Result<(Vec<u8>, SocketAddr)>),
    Time,
}

async fn recv(s: Option<&UdpSocket>, buf: &mut [u8]) -> std::io::Result<(usize, SocketAddr)> {
    match s {
        Some(s) => s.recv_from(buf).await,
        None => std::future::pending().await,
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(t) => tokio::time::sleep_until(t.into()).await,
        None => std::future::pending().await,
    }
}

impl Here {
    fn sockets(&self) -> (Option<&UdpSocket>, Option<&UdpSocket>) {
        match &self.socks {
            Socks::Multicast { v4, v6, .. } => (v4.as_ref(), v6.as_ref()),
            Socks::Unicast { sock, .. } => (Some(sock), None),
        }
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.next_probe,
            self.announce.first().copied(),
            self.next_query,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    async fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Addresses(addrs) => self.set_addresses(addrs).await,
            Cmd::Advertise(s) => self.advertise(s).await,
            Cmd::Browse(ty) => {
                let ty = Name::parse(&ty);
                if !self.types.contains(&ty) {
                    self.types.push(ty);
                }
                self.query_soon();
            }
            Cmd::Query => self.query_soon(),
            Cmd::Stop(_) => {}
        }
    }

    fn query_soon(&mut self) {
        if !self.types.is_empty() {
            self.query_every = Duration::from_secs(1);
            self.next_query = Some(Instant::now());
        }
    }

    /// Work on the networks of `addrs`: the multicast sockets made again when those networks
    /// changed; the addresses that went said goodbye to, the service announced again.
    async fn set_addresses(&mut self, addrs: Vec<IpAddr>) {
        let ifaces = match self.socks {
            Socks::Multicast { .. } => tokio::task::spawn_blocking(net::interfaces)
                .await
                .unwrap_or_default(),
            Socks::Unicast { .. } => Vec::new(),
        };
        let gone: Vec<IpAddr> = self
            .addrs
            .iter()
            .filter(|a| !addrs.contains(a))
            .copied()
            .collect();
        if let Some(s) = self.service.clone()
            && !gone.is_empty()
        {
            self.send_each(|a| {
                let gone: Vec<IpAddr> = gone.iter().filter(|g| a.contains(g)).copied().collect();
                (!gone.is_empty()).then(|| s.addresses_gone(&gone))
            })
            .await;
        }
        self.addrs = addrs;
        self.ifaces = ifaces;
        if let Socks::Multicast {
            v4,
            v6,
            on_v4,
            on_v6,
        } = &mut self.socks
        {
            let used: Vec<&Iface> = self
                .ifaces
                .iter()
                .filter(|i| self.addrs.iter().any(|a| i.holds(*a)))
                .collect();
            let want_v4: Vec<Ipv4Addr> = used
                .iter()
                .filter_map(|i| i.v4.first())
                .map(|a| a.0)
                .collect();
            let want_v6: Vec<u32> = used.iter().map(|i| i.index).collect();
            let mut status = Status::NoNetwork;
            if want_v4 != *on_v4 || want_v6 != *on_v6 || (v4.is_none() && v6.is_none()) {
                *v4 = None;
                *v6 = None;
                let mut taken = false;
                if !want_v4.is_empty() {
                    match net::multicast_v4(&want_v4).and_then(UdpSocket::from_std) {
                        Ok(s) => *v4 = Some(s),
                        Err(e) => {
                            taken |= e.kind() == std::io::ErrorKind::AddrInUse
                                || e.kind() == std::io::ErrorKind::PermissionDenied;
                            tracing::warn!("mDNS: no IPv4 socket ({e})");
                        }
                    }
                }
                if !want_v6.is_empty() {
                    match net::multicast_v6(&want_v6).and_then(UdpSocket::from_std) {
                        Ok(s) => *v6 = Some(s),
                        Err(e) => tracing::debug!("mDNS: no IPv6 socket ({e})"),
                    }
                }
                *on_v4 = want_v4;
                *on_v6 = want_v6;
                if taken && v4.is_none() {
                    status = Status::PortTaken;
                }
            }
            if v4.is_some() || v6.is_some() {
                status = Status::Running;
            }
            *self.shared.status.lock().unwrap() = status;
        }
        if self.service.is_some() {
            self.announce_twice();
        }
        self.query_soon();
    }

    /// Advertise `s` (None: say goodbye to the one advertised).
    async fn advertise(&mut self, s: Option<Service>) {
        let Some(mut s) = s else {
            self.goodbye().await;
            self.asked = None;
            self.service = None;
            *self.shared.instance.lock().unwrap() = None;
            return;
        };
        // The same instance asked again keeps the name it was renamed to.
        let renamed = self
            .asked
            .as_ref()
            .zip(self.service.as_ref())
            .filter(|(a, _)| a.instance == s.instance)
            .map(|(_, now)| now.instance.clone());
        self.asked = Some(s.clone());
        if let Some(name) = renamed {
            s.instance = name;
        }
        let same_names = self
            .service
            .as_ref()
            .is_some_and(|o| o.instance == s.instance && o.host == s.host);
        if !same_names {
            self.goodbye().await;
        }
        let changed = self.service.as_ref() != Some(&s);
        *self.shared.instance.lock().unwrap() = Some(s.instance.clone());
        self.service = Some(s);
        if !same_names {
            self.probes = PROBES;
            self.next_probe = Some(Instant::now() + jitter());
            self.announce.clear();
        } else if changed {
            self.announce_twice();
        }
    }

    fn announce_twice(&mut self) {
        if self.probes > 0 {
            return;
        }
        let now = Instant::now();
        self.announce = vec![now, now + ANNOUNCE_GAP];
    }

    async fn goodbye(&mut self) {
        if let Some(s) = self.service.clone() {
            self.send_each(|a| Some(s.announcement(a, true))).await;
        }
        self.announce.clear();
        self.probes = 0;
        self.next_probe = None;
    }

    async fn timers(&mut self) {
        let now = Instant::now();
        if self.next_probe.is_some_and(|t| t <= now) {
            if self.probes > 0 {
                self.probes -= 1;
                if let Some(s) = &self.service {
                    let probe = records::probe(&s.instance_name());
                    self.send_each(|_| Some(probe.clone())).await;
                }
                self.next_probe = Some(now + PROBE_EVERY);
            } else {
                // No one said it has the name: it is this computer's.
                self.next_probe = None;
                self.announce = vec![now, now + ANNOUNCE_GAP];
            }
        }
        if self.announce.first().is_some_and(|t| *t <= now) {
            self.announce.remove(0);
            if let Some(s) = self.service.clone() {
                self.send_each(|a| Some(s.announcement(a, false))).await;
            }
        }
        if self.next_query.is_some_and(|t| t <= now) {
            let mut questions: Vec<Question> = self
                .types
                .iter()
                .map(|t| Question {
                    name: t.clone(),
                    qtype: TYPE_PTR,
                    unicast: false,
                })
                .collect();
            {
                let mut cache = self.shared.cache.lock().unwrap();
                for t in &self.types {
                    questions.extend(cache.missing(t, now));
                }
            }
            let q = Message::query(questions);
            self.send_each(|_| Some(q.clone())).await;
            self.next_query = Some(now + self.query_every);
            self.query_every = (self.query_every * 2).min(QUERY_MOST);
        }
    }

    /// Sends what `say` makes of each network's addresses (the service's on it), on each.
    async fn send_each(&self, say: impl Fn(&[IpAddr]) -> Option<Message>) {
        match &self.socks {
            Socks::Unicast { sock, peers } => {
                if let Some(m) = say(&self.addrs) {
                    for p in peers {
                        let _ = sock.send_to(&m.to_bytes(), p).await;
                    }
                }
            }
            Socks::Multicast { v4, v6, .. } => {
                for i in &self.ifaces {
                    let mine: Vec<IpAddr> = self
                        .addrs
                        .iter()
                        .filter(|a| i.holds(**a))
                        .copied()
                        .collect();
                    if mine.is_empty() {
                        continue;
                    }
                    let Some(m) = say(&mine) else { continue };
                    let bytes = m.to_bytes();
                    if let (Some(s), Some((ip, _))) = (v4, i.v4.first()) {
                        let r = socket2::SockRef::from(s).set_multicast_if_v4(ip);
                        if r.is_ok() {
                            let _ = s.send_to(&bytes, (net::GROUP_V4, net::PORT)).await;
                        }
                    }
                    if let Some(s) = v6
                        && socket2::SockRef::from(s)
                            .set_multicast_if_v6(i.index)
                            .is_ok()
                    {
                        let to = std::net::SocketAddrV6::new(net::GROUP_V6, net::PORT, 0, i.index);
                        let _ = s.send_to(&bytes, to).await;
                    }
                }
            }
        }
    }

    /// The addresses to give a question from `from`: those of the network it came in on; all of
    /// them when that can't be told (this computer asking, an unusual network).
    fn addresses_for(&self, from: SocketAddr) -> Vec<IpAddr> {
        if let Some(i) = net::arrived_on(&self.ifaces, from) {
            let mine: Vec<IpAddr> = self
                .addrs
                .iter()
                .filter(|a| i.holds(**a))
                .copied()
                .collect();
            if !mine.is_empty() {
                return mine;
            }
        }
        self.addrs.clone()
    }

    async fn heard(&mut self, bytes: &[u8], from: SocketAddr) {
        let Some(m) = Message::parse(bytes) else {
            return;
        };
        let multicast = matches!(self.socks, Socks::Multicast { .. });
        if m.response {
            // Multicast DNS answers come from its port (RFC 6762 §11); anything else isn't one.
            if multicast && from.port() != net::PORT {
                return;
            }
            // Another host announces this instance's name: the one whose host name sorts
            // first keeps it, the other takes the next (both renaming would never end).
            if let Some(s) = self.service.clone()
                && m.records().any(|r| s.conflicts(r) && loses(&s, r))
            {
                self.rename().await;
            }
            if !self.types.is_empty() {
                self.shared
                    .cache
                    .lock()
                    .unwrap()
                    .take(&m, from.ip(), Instant::now());
            }
            return;
        }
        let Some(s) = &self.service else { return };
        // While its name is being probed for, it isn't answered for yet.
        if self.probes > 0 || self.next_probe.is_some() {
            return;
        }
        let legacy = multicast && from.port() != net::PORT;
        let addrs = self.addresses_for(from);
        let Some(answer) = s.answer(&m, &addrs, legacy) else {
            return;
        };
        let bytes = answer.to_bytes();
        let unicast = legacy || !multicast || m.questions.iter().any(|q| q.unicast);
        match (&self.socks, from) {
            (Socks::Unicast { sock, .. }, _) => {
                let _ = sock.send_to(&bytes, from).await;
            }
            (Socks::Multicast { v4: Some(s), .. }, SocketAddr::V4(_)) if unicast => {
                let _ = s.send_to(&bytes, from).await;
            }
            (Socks::Multicast { v6: Some(s), .. }, SocketAddr::V6(_)) if unicast => {
                let _ = s.send_to(&bytes, from).await;
            }
            (Socks::Multicast { v4: Some(s), .. }, SocketAddr::V4(_)) => {
                // On the network it came from.
                if let Some(i) = net::arrived_on(&self.ifaces, from)
                    && let Some((ip, _)) = i.v4.first()
                {
                    let _ = socket2::SockRef::from(s).set_multicast_if_v4(ip);
                }
                let _ = s.send_to(&bytes, (net::GROUP_V4, net::PORT)).await;
            }
            (Socks::Multicast { v6: Some(s), .. }, SocketAddr::V6(_)) => {
                let index = net::arrived_on(&self.ifaces, from).map_or(0, |i| i.index);
                let _ = socket2::SockRef::from(s).set_multicast_if_v6(index);
                let to = std::net::SocketAddrV6::new(net::GROUP_V6, net::PORT, 0, index);
                let _ = s.send_to(&bytes, to).await;
            }
            _ => {}
        }
    }

    /// Another host has this instance's name: the next one is probed for (RFC 6762 §9).
    async fn rename(&mut self) {
        let Some(mut s) = self.service.clone() else {
            return;
        };
        // What the others cached of the name it leaves (the PTR is the keeper's too).
        let gone = s.names_gone();
        self.send_each(|_| Some(gone.clone())).await;
        s.instance = records::renamed(&s.instance);
        tracing::info!("mDNS: another computer has this name; now {:?}", s.instance);
        *self.shared.instance.lock().unwrap() = Some(s.instance.clone());
        self.service = Some(s);
        self.probes = PROBES;
        self.next_probe = Some(Instant::now() + jitter());
        self.announce.clear();
    }
}

/// Whether `s` gives its name up to the host `r` names (a conflict): the host name that sorts
/// last does.
fn loses(s: &Service, r: &crate::message::Record) -> bool {
    match &r.data {
        crate::message::Data::Srv { target, .. } => {
            target.to_string().to_ascii_lowercase() < s.host_name().to_string().to_ascii_lowercase()
        }
        _ => false,
    }
}

/// A random wait of up to 250 ms before probing (RFC 6762 §8.1): two hosts starting together
/// don't probe in step.
fn jitter() -> Duration {
    use std::hash::BuildHasher;
    let r = std::collections::hash_map::RandomState::new().hash_one(Instant::now());
    Duration::from_millis(r % 250)
}
