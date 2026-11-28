//! Discovery's socket: what it sends and when, what it does with what it hears (see the
//! module).

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedReceiver;

use super::packet::{self, Packet};
use super::{Say, Targets};
use crate::{Found, Inner};

/// A hello again this often, besides when asked.
const HELLO_EVERY: Duration = Duration::from_secs(300);

/// The computer's addresses are looked at this often (a changed one: a hello).
const ADDRESSES_EVERY: Duration = Duration::from_secs(10);

/// The nonces of the last hellos sent: their echo (a broadcast comes back) is this DDM's own.
const OWN_KEPT: usize = 16;

/// The private IPv4 addresses of this computer.
fn local_v4() -> Vec<Ipv4Addr> {
    let mut v: Vec<Ipv4Addr> = mdm_engine::net::adapters()
        .iter()
        .flat_map(|a| a.v4.iter().copied())
        .filter(|ip| ip.is_private())
        .collect();
    v.sort();
    v.dedup();
    v
}

impl Targets {
    fn addresses(&self) -> Vec<SocketAddr> {
        match self {
            Targets::Fixed(to) => to.clone(),
            Targets::Broadcast => {
                let mut out = vec![SocketAddr::from(([255, 255, 255, 255], packet::PORT))];
                for ip in local_v4() {
                    let [a, b, c, _] = ip.octets();
                    out.push(SocketAddr::from(([a, b, c, 255], packet::PORT)));
                }
                out
            }
        }
    }
}

struct Here {
    sock: UdpSocket,
    targets: Targets,
    own: VecDeque<[u8; 8]>,
    /// The hellos taken lately: one played back isn't taken again.
    seen: packet::Seen,
}

impl Here {
    async fn send(&self, bytes: &[u8], to: SocketAddr) {
        let _ = self.sock.send_to(bytes, to).await;
    }

    /// A hello to every target, tagged for every paired DDM. False when there is nothing to
    /// say yet (no listener, nothing paired).
    async fn hello(&mut self, inner: &Inner) -> bool {
        let Some(port) = inner.port() else {
            return false;
        };
        let keys: Vec<Vec<u8>> = inner
            .peers
            .lock()
            .unwrap()
            .list()
            .iter()
            .map(|p| p.key())
            .collect();
        if keys.is_empty() {
            return true;
        }
        let nonce: [u8; 8] = crate::keys::random(8).try_into().unwrap_or([0; 8]);
        self.own.push_back(nonce);
        while self.own.len() > OWN_KEPT {
            self.own.pop_front();
        }
        let bytes = packet::hello(false, port, inner.minute_now(), nonce, &keys);
        for to in self.targets.addresses() {
            self.send(&bytes, to).await;
        }
        true
    }

    async fn pair(&self, inner: &Inner) {
        let Some(port) = inner.port() else { return };
        if !inner.pairing.lock().unwrap().is_open() {
            return;
        }
        let bytes = packet::pair(port, &inner.me.id, &inner.name());
        for to in self.targets.addresses() {
            self.send(&bytes, to).await;
        }
    }

    /// What was heard from `from`.
    async fn heard(&mut self, inner: &Arc<Inner>, bytes: &[u8], from: SocketAddr) {
        let ip = from.ip();
        if !(mdm_remote::addrs::is_local_network(ip) || ip.is_loopback()) {
            return;
        }
        match packet::parse(bytes) {
            Some(Packet::Hello {
                reply,
                port,
                minute,
                nonce,
                tags,
            }) => {
                if self.own.contains(&nonce) {
                    return;
                }
                // The pairs whose key is at hand only (`Peers::list`).
                let peers = inner.peers.lock().unwrap().list();
                let keys: Vec<Vec<u8>> = peers.iter().map(|p| p.key()).collect();
                let now = inner.minute_now();
                let tagged = match packet::judge(
                    &mut self.seen,
                    (&nonce, port, minute),
                    &tags,
                    &keys,
                    now,
                ) {
                    packet::Verdict::Ignored => return,
                    packet::Verdict::OffTime(tagged) => {
                        // Its clock is off, or this was played back: that DDM is asked its time.
                        for i in tagged {
                            inner.off_time(&peers[i].id, SocketAddr::new(ip, port));
                        }
                        return;
                    }
                    packet::Verdict::Taken(tagged) => tagged,
                };
                // Believed once that DDM answered there (`Inner::announced`).
                for &i in &tagged {
                    inner.on_time(&peers[i].id);
                    inner.announced(&peers[i].id, SocketAddr::new(ip, port));
                }
                // Answered for those it is tagged for, them only.
                if !reply
                    && !tagged.is_empty()
                    && let Some(own_port) = inner.port()
                {
                    let mine: Vec<Vec<u8>> = tagged.iter().map(|&i| keys[i].clone()).collect();
                    let n: [u8; 8] = crate::keys::random(8).try_into().unwrap_or([0; 8]);
                    self.own.push_back(n);
                    let reply = packet::hello(true, own_port, inner.minute_now(), n, &mine);
                    self.send(&reply, from).await;
                }
            }
            Some(Packet::Pair { port, id, name }) if id != inner.me.id => {
                inner.pairing.lock().unwrap().heard(Found {
                    id,
                    name,
                    addr: SocketAddr::new(ip, port),
                });
            }
            _ => {}
        }
    }
}

/// Discovery until it is stopped (or LAN Boost is gone).
pub(super) async fn run(
    inner: Weak<Inner>,
    sock: UdpSocket,
    targets: Targets,
    mut rx: UnboundedReceiver<Say>,
) {
    let mut here = Here {
        sock,
        targets,
        own: VecDeque::new(),
        seen: packet::Seen::default(),
    };
    let mut buf = vec![0u8; packet::MOST_BYTES + 1];
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    // A hello is owed until one could be sent (the listener may start a moment later).
    let mut owed = true;
    let mut last_hello = Instant::now();
    let mut addrs: Vec<IpAddr> = Vec::new();
    let mut addrs_at = Instant::now() - ADDRESSES_EVERY;
    loop {
        tokio::select! {
            r = here.sock.recv_from(&mut buf) => {
                let Ok((n, from)) = r else { continue };
                let Some(inner) = inner.upgrade() else { return };
                let bytes = buf[..n].to_vec();
                here.heard(&inner, &bytes, from).await;
            }
            say = rx.recv() => {
                let Some(say) = say else { return };
                let Some(inner) = inner.upgrade() else { return };
                match say {
                    Say::Hello => owed = true,
                    Say::Pair => here.pair(&inner).await,
                }
            }
            _ = tick.tick() => {
                let Some(inner) = inner.upgrade() else { return };
                here.pair(&inner).await;
                if matches!(here.targets, Targets::Broadcast) && addrs_at.elapsed() >= ADDRESSES_EVERY {
                    addrs_at = Instant::now();
                    let now: Vec<IpAddr> = tokio::task::spawn_blocking(local_v4)
                        .await
                        .unwrap_or_default()
                        .into_iter()
                        .map(IpAddr::V4)
                        .collect();
                    if now != addrs {
                        addrs = now;
                        owed = true;
                    }
                }
                if last_hello.elapsed() >= HELLO_EVERY {
                    owed = true;
                }
            }
        }
        if owed
            && let Some(inner) = inner.upgrade()
            && here.hello(&inner).await
        {
            owed = false;
            last_hello = Instant::now();
        }
    }
}
