//! Two endpoints on this computer, without relays or lookup: the phone's tunnel forwards a TCP
//! connection to the "desktop", which hands each `ddm/remote/1` stream to a local TCP server, as
//! DDM's remote control will.

use std::time::Duration;

use iroh::endpoint::{Connection, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::Endpoint;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;

/// The desktop's side: each stream goes to `target` on 127.0.0.1.
#[derive(Debug, Clone)]
struct ToTcp(u16);

impl ProtocolHandler for ToTcp {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let port = self.0;
            tokio::spawn(async move {
                let tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let (mut r, mut w) = tcp.into_split();
                let up = async {
                    tokio::io::copy(&mut recv, &mut w).await.ok();
                    w.shutdown().await.ok();
                };
                let down = async {
                    tokio::io::copy(&mut r, &mut send).await.ok();
                    send.finish().ok();
                };
                tokio::join!(up, down);
            });
        }
        Ok(())
    }
}

async fn local_endpoint() -> Endpoint {
    Endpoint::builder(presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await
        .unwrap()
}

/// A TCP server that answers each line with it upper-cased.
async fn shouting_server() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    let up: Vec<u8> = buf[..n].iter().map(u8::to_ascii_uppercase).collect();
                    s.write_all(&up).await.unwrap();
                }
            });
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tcp_connection_reaches_the_desktop_and_back() {
    let target = shouting_server().await;
    let desktop = local_endpoint().await;
    let router = Router::builder(desktop.clone()).accept(ALPN, ToTcp(target)).spawn();
    // No relay and no lookup here: the desktop's address is its socket on this computer
    // (`online()` would wait for a relay forever).
    let addr = iroh::EndpointAddr::new(desktop.id()).with_addrs(
        desktop
            .bound_sockets()
            .into_iter()
            .filter(|s| s.is_ipv4())
            .map(|s| iroh::TransportAddr::Ip(std::net::SocketAddr::from(([127, 0, 0, 1], s.port())))),
    );

    let tunnel = Tunnel::with(local_endpoint().await);
    let port = tunnel.forward(addr.clone()).await.unwrap();
    // The same computer asked again: the same port.
    assert_eq!(port, tunnel.forward(addr.clone()).await.unwrap());

    // Two connections at once, each its own stream on one QUIC connection.
    for round in 0..2 {
        let mut a = TcpStream::connect(local(port)).await.unwrap();
        let mut b = TcpStream::connect(local(port)).await.unwrap();
        a.write_all(format!("hello {round}").as_bytes()).await.unwrap();
        b.write_all(b"second").await.unwrap();
        let mut got = vec![0u8; 7];
        tokio::time::timeout(Duration::from_secs(10), a.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(got, format!("HELLO {round}").as_bytes());
        let mut got = vec![0u8; 6];
        tokio::time::timeout(Duration::from_secs(10), b.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(&got, b"SECOND");
    }
    assert_eq!(tunnel.path(addr.id), Path::Direct);

    // A megabyte through, unchanged but for the case.
    let mut c = TcpStream::connect(local(port)).await.unwrap();
    let data: Vec<u8> = (0..1_000_000u32).map(|i| b'a' + (i % 26) as u8).collect();
    let (mut r, mut w) = c.split();
    let send = async {
        w.write_all(&data).await.unwrap();
    };
    let recv = async {
        let mut out = vec![0u8; data.len()];
        r.read_exact(&mut out).await.unwrap();
        out
    };
    let (_, out) = tokio::join!(send, recv);
    assert!(out.iter().zip(&data).all(|(o, d)| *o == d.to_ascii_uppercase()));

    tunnel.close(port);
    tunnel.shutdown().await;
    router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_there_is_no_path() {
    let tunnel = Tunnel::with(local_endpoint().await);
    let ghost = iroh::SecretKey::generate().public();
    assert_eq!(tunnel.path(ghost), Path::None);
    tunnel.shutdown().await;
}
