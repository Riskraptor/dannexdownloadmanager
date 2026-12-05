//! Connections with other clients: to a download's sources, from clients (an uploader whose queue
//! reached DDM, a low-ID source calling back, a client after DDM's parts), and to a client a
//! server asked DDM to call. One connection can carry both ways at once: DDM downloading from the
//! client, and the client from DDM.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::net::tcp::OwnedReadHalf;
use tokio::sync::mpsc;

use crate::client::Inner;
use crate::download::{Dl, Key};
use crate::view::PeerState;
use crate::wire::{Packet, read_packet};

mod conn;
pub(crate) mod msg;

/// A TCP connection to `addr`, leaving from `bind` when given, within `wait`.
pub(crate) async fn connect(
    addr: SocketAddr,
    bind: Option<IpAddr>,
    wait: Duration,
) -> io::Result<TcpStream> {
    let go = async {
        let socket = match addr {
            SocketAddr::V4(_) => tokio::net::TcpSocket::new_v4()?,
            SocketAddr::V6(_) => tokio::net::TcpSocket::new_v6()?,
        };
        if let Some(ip) = bind.filter(|ip| ip.is_ipv4() == addr.is_ipv4()) {
            socket.bind(SocketAddr::new(ip, 0))?;
        }
        let stream = socket.connect(addr).await?;
        stream.set_nodelay(true)?;
        Ok(stream)
    };
    tokio::time::timeout(wait, go)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no answer"))?
}

/// The packets coming on `rd`, read on a task of their own (a read cut short by a `select!`
/// would lose its bytes); a few wait in the channel, then the reading pauses (TCP slows the
/// sender down).
pub(crate) fn reader(mut rd: OwnedReadHalf) -> mpsc::Receiver<io::Result<Packet>> {
    let (tx, rx) = mpsc::channel(16);
    tokio::spawn(async move {
        loop {
            let p = read_packet(&mut rd).await;
            let end = p.is_err();
            if tx.send(p).await.is_err() || end {
                return;
            }
        }
    });
    rx
}

/// Takes other clients' connections on the port (the setting's, else the next free ones, else
/// any), until the client ends.
pub(crate) async fn listen(inner: Arc<Inner>) {
    let cfg = inner.cfg();
    let ip = cfg.bind.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let mut listener = None;
    // Port 0 in the settings: any free one.
    let tries: Vec<u16> = if cfg.port == 0 {
        vec![0]
    } else {
        (0..10u16)
            .map(|i| cfg.port.wrapping_add(i))
            .filter(|p| *p != 0)
            .chain([0])
            .collect()
    };
    for port in tries {
        if let Ok(l) = tokio::net::TcpListener::bind(SocketAddr::new(ip, port)).await {
            listener = Some(l);
            break;
        }
    }
    let Some(listener) = listener else {
        tracing::warn!("ed2k: couldn't listen on any port");
        inner.listened.send_replace(true);
        return;
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(cfg.port);
    inner.port.store(port, Ordering::Relaxed);
    inner.listened.send_replace(true);
    tracing::info!("ed2k: listening on port {port}");
    loop {
        tokio::select! {
            () = inner.stop.cancelled() => return,
            got = listener.accept() => match got {
                Ok((stream, addr)) => {
                    let _ = stream.set_nodelay(true);
                    let id = inner.next_id();
                    tokio::spawn(conn::incoming(inner.clone(), stream, addr, id));
                }
                Err(e) => {
                    tracing::debug!("ed2k: accept: {e}");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            },
        }
    }
}

/// A server asked DDM (low ID) to connect to a client that wants it: connected, and served.
pub(crate) fn call(inner: Arc<Inner>, addr: SocketAddr) {
    tokio::spawn(async move {
        let cfg = inner.cfg();
        match connect(addr, cfg.bind, cfg.timings.connect).await {
            Ok(stream) => {
                let id = inner.next_id();
                conn::outgoing(inner, stream, addr, id, None).await;
            }
            Err(e) => tracing::debug!("ed2k: callback to {addr}: {e}"),
        }
    });
}

/// One of a download's sources, connected and asked for the file.
pub(crate) async fn to_source(inner: Arc<Inner>, dl: Arc<Dl>, key: Key, addr: SocketAddrV4) {
    let t = inner.timings();
    let bind = inner.cfg().bind;
    let id = inner.next_id();
    let at = SocketAddr::V4(addr);
    dl.peer_start(id, at, PeerState::Connecting);
    let connected = tokio::select! {
        c = connect(at, bind, t.connect) => c,
        () = dl.stop.cancelled() => Err(io::Error::other("stopped")),
    };
    match connected {
        Ok(stream) => conn::outgoing(inner, stream, at, id, Some((dl, key))).await,
        Err(e) => {
            tracing::debug!("ed2k: source {addr}: {e}");
            dl.peer_end(id);
            if dl.stopping() {
                dl.source(&key, |s| s.later(Duration::ZERO));
            } else {
                dl.source(&key, |s| s.failed(t.retry_source));
            }
            dl.wake.notify_one();
        }
    }
}
