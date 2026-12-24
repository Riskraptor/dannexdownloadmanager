//! DDM for Android reaches a paired computer's DDM from anywhere: away from home, on mobile data,
//! behind any router. iroh (QUIC with hole punching, its relays when no direct path can be made,
//! end to end encrypted, the computer authenticated by its id) carries the remote control's own
//! HTTPS connections, unchanged inside: the phone still trusts the computer's DDM authority
//! alone, and still sends its token.
//!
//! For each computer the app opens a port on 127.0.0.1; each TCP connection made to it becomes
//! one bi-directional stream of an iroh connection to that computer, ALPN [`ALPN`]. The app's
//! HTTPS client uses that port when the computer's address on the local network doesn't answer.
//!
//! The computer's whole address (its relay and direct addresses, as its `GET /api/reach` says
//! them, kept by the app) is dialled as given: straight to it from the first packet when a
//! direct path is there, its relay at once otherwise, without n0's address lookup, whose record
//! (relay only) the computer may have failed to publish for hours on a lossy network.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use iroh::endpoint::{Connection, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex as AsyncMutex;
use tokio::task::JoinHandle;

mod jni_api;
pub mod shield;
mod shield_jni;

/// The remote control's protocol over iroh (the desktop's side accepts it).
pub const ALPN: &[u8] = b"ddm/remote/1";

/// How the computer is reached now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// No connection yet (or it closed).
    None = 0,
    /// Straight to the computer (hole punched, or the same network).
    Direct = 1,
    /// Through an iroh relay, still end to end encrypted.
    Relayed = 2,
}

struct Forward {
    task: JoinHandle<()>,
    remote: EndpointId,
    /// Where the computer is dialled: the newest address the app gave.
    addr: Arc<Mutex<EndpointAddr>>,
}

/// A computer's QUIC connection, once made (made again when it closed).
type Slot = Arc<AsyncMutex<Option<Connection>>>;

/// This phone's iroh endpoint and the ports it forwards.
pub struct Tunnel {
    endpoint: Endpoint,
    forwards: Mutex<HashMap<u16, Forward>>,
    /// One QUIC connection per computer, shared by all its TCP connections.
    connections: Arc<Mutex<HashMap<EndpointId, Slot>>>,
}

impl Tunnel {
    /// An endpoint with this phone's own key ([`SecretKey`] bytes, kept by the app so its id
    /// stays the same), found and finding others through n0's address lookup and relays.
    pub async fn bind(secret: [u8; 32]) -> Result<Tunnel> {
        let endpoint = Endpoint::builder(presets::N0)
            .secret_key(SecretKey::from_bytes(&secret))
            .bind()
            .await
            .context("bind the iroh endpoint")?;
        Ok(Tunnel::with(endpoint))
    }

    /// A tunnel over an endpoint made elsewhere (tests: one without relays or lookup).
    pub fn with(endpoint: Endpoint) -> Tunnel {
        Tunnel {
            endpoint,
            forwards: Mutex::new(HashMap::new()),
            connections: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn id(&self) -> EndpointId {
        self.endpoint.id()
    }

    /// A port on 127.0.0.1 whose connections go to [`ALPN`] on `remote` (its id, with any
    /// addresses known for it). The same computer asked again: the port it already has, its
    /// next connections dialled at the addresses given now (when any are).
    pub async fn forward(&self, remote: impl Into<EndpointAddr>) -> Result<u16> {
        let addr: EndpointAddr = remote.into();
        let id = addr.id;
        if let Some((port, f)) = self.forwards.lock().unwrap().iter().find(|(_, f)| f.remote == id) {
            if !addr.is_empty() {
                *f.addr.lock().unwrap() = addr;
            }
            return Ok(*port);
        }
        let known = Arc::new(Mutex::new(addr));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let slot = self
            .connections
            .lock()
            .unwrap()
            .entry(id)
            .or_insert_with(|| Arc::new(AsyncMutex::new(None)))
            .clone();
        let endpoint = self.endpoint.clone();
        let at = known.clone();
        let task = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let addr = at.lock().unwrap().clone();
                let (endpoint, slot) = (endpoint.clone(), slot.clone());
                tokio::spawn(async move {
                    if let Err(e) = carry(tcp, &endpoint, addr, &slot).await {
                        *LAST_ERROR.lock().unwrap() = Some(format!("{e:#}"));
                    }
                });
            }
        });
        self.forwards.lock().unwrap().insert(port, Forward { task, remote: id, addr: known });
        Ok(port)
    }

    /// Stop forwarding `port`.
    pub fn close(&self, port: u16) {
        if let Some(f) = self.forwards.lock().unwrap().remove(&port) {
            f.task.abort();
        }
    }

    /// How `remote` is reached now: directly, through a relay, or not at all.
    pub fn path(&self, remote: EndpointId) -> Path {
        let slot = self.connections.lock().unwrap().get(&remote).cloned();
        let Some(slot) = slot else { return Path::None };
        let Ok(guard) = slot.try_lock() else { return Path::None };
        let Some(conn) = guard.as_ref() else { return Path::None };
        if conn.close_reason().is_some() {
            return Path::None;
        }
        let paths = conn.paths();
        let selected = paths.iter().find(|p| p.is_selected());
        match selected {
            Some(p) if p.is_relay() => Path::Relayed,
            Some(_) => Path::Direct,
            None => Path::None,
        }
    }

    /// Close everything (the app stops).
    pub async fn shutdown(&self) {
        for (_, f) in self.forwards.lock().unwrap().drain() {
            f.task.abort();
        }
        self.endpoint.close().await;
    }
}

/// The computer's connection, made again when it closed.
async fn connection(
    endpoint: &Endpoint,
    addr: EndpointAddr,
    slot: &AsyncMutex<Option<Connection>>,
) -> Result<Connection> {
    let mut guard = slot.lock().await;
    if let Some(c) = guard.as_ref()
        && c.close_reason().is_none()
    {
        return Ok(c.clone());
    }
    let c = endpoint.connect(addr, ALPN).await.context("connect to the computer")?;
    *guard = Some(c.clone());
    Ok(c)
}

/// One TCP connection from the app, carried both ways over a stream of its own.
async fn carry(
    tcp: TcpStream,
    endpoint: &Endpoint,
    addr: EndpointAddr,
    slot: &AsyncMutex<Option<Connection>>,
) -> Result<()> {
    tcp.set_nodelay(true)?;
    let conn = connection(endpoint, addr.clone(), slot).await?;
    let (mut send, mut recv) = match conn.open_bi().await {
        Ok(s) => s,
        // It closed under us: once more, on a new connection.
        Err(_) => {
            *slot.lock().await = None;
            connection(endpoint, addr, slot).await?.open_bi().await?
        }
    };
    let (mut r, mut w) = tcp.into_split();
    let up = async {
        tokio::io::copy(&mut r, &mut send).await?;
        send.finish()?;
        anyhow::Ok(())
    };
    let down = async {
        tokio::io::copy(&mut recv, &mut w).await?;
        w.shutdown().await?;
        anyhow::Ok(())
    };
    let (a, b) = tokio::join!(up, down);
    a.and(b)
}

/// The computer's address as the app keeps it: its id, and each line of `known` a relay's
/// address (`https://…`) or a direct one (`ip:port`, `[ipv6]:port`); anything else is left out.
pub fn address(id: EndpointId, known: &str) -> EndpointAddr {
    let mut addr = EndpointAddr::new(id);
    for line in known.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Ok(ip) = line.parse::<SocketAddr>() {
            addr = addr.with_ip_addr(ip);
        } else if (line.starts_with("https://") || line.starts_with("http://"))
            && let Ok(url) = line.parse::<iroh::RelayUrl>()
        {
            addr = addr.with_relay_url(url);
        }
    }
    addr
}

/// Why the last forwarded connection failed (for the app's log), if one did.
pub static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// The local address a forwarded port is reached at.
pub fn local(port: u16) -> SocketAddr {
    (Ipv4Addr::LOCALHOST, port).into()
}

#[cfg(test)]
mod tests;
