//! One connection with another client: the hellos, then the download role (DDM asking the client
//! for a file's parts) and the upload role (the client asking DDM), each while there is one.
//! Packets come from a reader task and leave through a writer task, whole: nothing a role does
//! leaves half a packet on the wire.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

use super::msg::{Hello, Msg};
use crate::client::Inner;
use crate::download::{Dl, Key};
use crate::opcodes::{MISC1, MISC2};
use crate::wire::{Packet, write_packet};

mod down;
mod up;

/// How often a connection looks at its waits.
const TICK: Duration = Duration::from_millis(250);

/// Where a connection's packets go: its writer task's queue.
#[derive(Clone)]
pub(super) struct Out {
    tx: mpsc::Sender<Packet>,
    /// The client takes the 64-bit messages.
    large: bool,
}

impl Out {
    /// Queued to be sent; false once the connection is gone.
    pub async fn send(&self, m: Msg) -> bool {
        self.tx.send(m.packet(self.large)).await.is_ok()
    }
}

/// Writes the packets queued for `wr` until every sender is gone; a write that fails says so on
/// `broken`.
fn writer(mut wr: OwnedWriteHalf, broken: CancellationToken) -> mpsc::Sender<Packet> {
    let (tx, mut rx) = mpsc::channel::<Packet>(8);
    tokio::spawn(async move {
        while let Some(p) = rx.recv().await {
            if write_packet(&mut wr, &p).await.is_err() {
                broken.cancel();
                return;
            }
        }
        let _ = wr.shutdown().await;
    });
    tx
}

pub(super) struct Conn {
    inner: Arc<Inner>,
    /// The peer's number in the downloads' views and block lists.
    id: u64,
    /// The address connected to or from.
    addr: SocketAddr,
    out: Out,
    broken: CancellationToken,
    /// The client's hello.
    hello: Option<Hello>,
    down: Option<down::Down>,
    up: Option<up::Up>,
    /// Kept open while the client talks (it came to DDM, or asked DDM for something); else it
    /// ends with its download role.
    keep: bool,
    last_packet: Instant,
}

/// DDM connected to a client: to one of a download's sources (`role`), or to one a server asked
/// it to call.
pub(super) async fn outgoing(
    inner: Arc<Inner>,
    stream: TcpStream,
    addr: SocketAddr,
    id: u64,
    role: Option<(Arc<Dl>, Key)>,
) {
    let (rd, wr) = stream.into_split();
    let mut rx = super::reader(rd);
    let mut c = Conn::new(inner, id, addr, wr, role.is_none());
    c.out.send(Msg::Hello(c.our_hello())).await;
    let Some(hello) = c.handshake(&mut rx, false).await else {
        if let Some((dl, key)) = role {
            let wait = c.inner.timings().retry_source;
            dl.peer_end(id);
            dl.source(&key, |s| s.failed(wait));
            dl.wake.notify_one();
        }
        return;
    };
    c.met(hello);
    match role {
        Some((dl, key)) => c.start_down(dl, Some(key)).await,
        None => c.claim().await,
    }
    c.run(rx).await;
    c.end().await;
}

/// A client connected to DDM.
pub(super) async fn incoming(inner: Arc<Inner>, stream: TcpStream, addr: SocketAddr, id: u64) {
    let (rd, wr) = stream.into_split();
    let mut rx = super::reader(rd);
    let mut c = Conn::new(inner, id, addr, wr, true);
    let Some(hello) = c.handshake(&mut rx, true).await else {
        return;
    };
    c.out.send(Msg::HelloAnswer(c.our_hello())).await;
    c.met(hello);
    // One of a download's sources calling back, or an uploader whose queue reached DDM.
    c.claim().await;
    c.run(rx).await;
    c.end().await;
}

impl Conn {
    fn new(inner: Arc<Inner>, id: u64, addr: SocketAddr, wr: OwnedWriteHalf, keep: bool) -> Conn {
        let broken = CancellationToken::new();
        let tx = writer(wr, broken.clone());
        Conn {
            inner,
            id,
            addr,
            out: Out { tx, large: false },
            broken,
            hello: None,
            down: None,
            up: None,
            keep,
            last_packet: Instant::now(),
        }
    }

    /// DDM's hello: its user hash, client ID, port, name, what it can do, its server.
    fn our_hello(&self) -> Hello {
        let cfg = self.inner.cfg();
        let ip = self.inner.server_ip.load(Ordering::Relaxed);
        Hello {
            user_hash: cfg.user_hash,
            client_id: self.inner.id.load(Ordering::Relaxed),
            port: self.inner.port.load(Ordering::Relaxed),
            name: cfg.name,
            misc1: MISC1,
            misc2: MISC2,
            server: SocketAddrV4::new(
                Ipv4Addr::from(ip.to_le_bytes()),
                self.inner.server_port.load(Ordering::Relaxed),
            ),
        }
    }

    /// The client's hello (`incoming`) or its answer to DDM's, within the answer time; None
    /// when it doesn't come, or is DDM's own (connected to itself).
    async fn handshake(
        &self,
        rx: &mut mpsc::Receiver<io::Result<Packet>>,
        incoming: bool,
    ) -> Option<Hello> {
        let wait = self.inner.timings().answer;
        let got = tokio::time::timeout(wait, async {
            loop {
                let p = rx.recv().await?.ok()?;
                match Msg::parse(&p).ok()? {
                    Msg::Hello(h) if incoming => return Some(h),
                    Msg::HelloAnswer(h) if !incoming => return Some(h),
                    Msg::EmuleInfo => {
                        self.out.send(Msg::EmuleInfo).await;
                    }
                    Msg::Other { .. } => {}
                    _ => return None,
                }
            }
        })
        .await;
        let own = self.inner.cfg().user_hash;
        got.ok().flatten().filter(|h| h.user_hash != own)
    }

    fn met(&mut self, hello: Hello) {
        self.out.large = hello.large_files();
        self.hello = Some(hello);
    }

    /// Where the client takes connections: its address with the port its hello gave.
    fn peer_addr(&self) -> SocketAddr {
        match (&self.hello, self.addr) {
            (Some(h), SocketAddr::V4(a)) if h.port != 0 => {
                SocketAddr::V4(SocketAddrV4::new(*a.ip(), h.port))
            }
            _ => self.addr,
        }
    }

    /// The client is one of a download's sources (by its user hash, address or low ID): the
    /// download role for it.
    async fn claim(&mut self) {
        let Some(h) = self.hello.clone() else {
            return;
        };
        let SocketAddr::V4(at) = self.peer_addr() else {
            return;
        };
        for dl in self.inner.all_downloads() {
            if let Some(key) = dl.claim(&h.user_hash, at, h.client_id) {
                self.start_down(dl, Some(key)).await;
                return;
            }
        }
    }

    /// Packets handled until the connection has nothing left to do, the client goes, or the
    /// client ends.
    async fn run(&mut self, mut rx: mpsc::Receiver<io::Result<Packet>>) {
        let stop = self.inner.stop.clone();
        let broken = self.broken.clone();
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let got = tokio::select! {
                p = rx.recv() => Some(p),
                _ = tick.tick() => None,
                () = stop.cancelled() => return,
                () = broken.cancelled() => return,
            };
            let go_on = match got {
                Some(Some(Ok(p))) => {
                    self.last_packet = Instant::now();
                    match Msg::parse(&p) {
                        Ok(m) => self.handle(m).await,
                        Err(e) => {
                            tracing::debug!("ed2k: {}: {e}", self.addr);
                            false
                        }
                    }
                }
                // Gone, or what it sent couldn't be read.
                Some(_) => false,
                None => self.check().await,
            };
            if !go_on {
                return;
            }
        }
    }

    async fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Hello(_) => {
                self.out.send(Msg::HelloAnswer(self.our_hello())).await;
            }
            Msg::EmuleInfo => {
                self.out.send(Msg::EmuleInfo).await;
            }
            Msg::HelloAnswer(_) | Msg::Other { .. } => {}
            Msg::RequestFileName(_)
            | Msg::SetReqFileId(_)
            | Msg::HashSetRequest(_)
            | Msg::StartUpload(_)
            | Msg::RequestParts { .. }
            | Msg::EndOfDownload => self.on_up(m).await,
            Msg::CancelTransfer if self.uploading() => self.on_up(m).await,
            m => self.on_down(m).await,
        }
        self.alive()
    }

    /// The waits looked at; false when the connection has nothing left to do.
    async fn check(&mut self) -> bool {
        self.check_down().await;
        self.check_up();
        self.alive()
    }

    fn alive(&self) -> bool {
        self.down.is_some()
            || self.uploading()
            || (self.keep && self.last_packet.elapsed() < self.inner.timings().answer)
    }

    /// The connection's end: its roles ended, their sources and slots left as they should be.
    async fn end(&mut self) {
        self.end_down().await;
        self.end_up();
    }
}
