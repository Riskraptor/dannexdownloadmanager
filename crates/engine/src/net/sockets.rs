//! Sockets that wait for others, held to the chosen network adapter as [`super::tcp_connect`]
//! holds the connections DDM opens: a DHT node's UDP socket, the port other computers connect
//! to. Without this they would wait (and, for UDP, send) on every network of the computer.

use std::io;
use std::net::{IpAddr, SocketAddr};

use super::{Binding, NetError, Route};

/// Connections waiting to be accepted at most (tokio's own number).
const BACKLOG: i32 = 1024;

/// A UDP socket on `local` that only sends and receives through `route`. With an adapter chosen,
/// `local`'s address gives way to the adapter's own (Windows) or the socket is held to its
/// device (Linux, macOS); an address of this computer itself (127.0.0.1) stays as it is. Refused
/// while the adapter is down, or has no address of `local`'s family.
pub async fn udp_bind(route: &Route, local: SocketAddr) -> io::Result<tokio::net::UdpSocket> {
    let socket = waiting(route, local, socket2::Type::DGRAM, socket2::Protocol::UDP)?;
    tokio::net::UdpSocket::from_std(socket.into())
}

/// A TCP port on `local` that only accepts connections that come in through `route`, as
/// [`udp_bind`].
pub async fn tcp_listen(route: &Route, local: SocketAddr) -> io::Result<tokio::net::TcpListener> {
    let socket = waiting(route, local, socket2::Type::STREAM, socket2::Protocol::TCP)?;
    socket.listen(BACKLOG)?;
    tokio::net::TcpListener::from_std(socket.into())
}

fn waiting(
    route: &Route,
    local: SocketAddr,
    kind: socket2::Type,
    protocol: socket2::Protocol,
) -> io::Result<socket2::Socket> {
    let (held, local) = place(route, local)?;
    let socket = socket2::Socket::new(socket2::Domain::for_address(local), kind, Some(protocol))?;
    // As tokio does: a port let go a moment ago is taken again. Not on Windows, where it would
    // let another program share the port.
    #[cfg(not(windows))]
    if kind == socket2::Type::STREAM {
        socket.set_reuse_address(true)?;
    }
    // Windows: what it sends goes out through the adapter, and what comes in is for the adapter's
    // own address, bound just below.
    #[cfg(windows)]
    if let Some(b) = held {
        b.hold(&socket, local.is_ipv6())?;
    }
    #[cfg(not(windows))]
    if let Some(b) = held.filter(|b| !b.by_address()) {
        b.pin(&socket, local)?;
    }
    socket.bind(&local.into())?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

/// Where a socket meant for `local` waits: the adapter it is held to (None: not held), and its
/// address there.
fn place(route: &Route, local: SocketAddr) -> io::Result<(Option<&Binding>, SocketAddr)> {
    let refused = |e: NetError| io::Error::new(io::ErrorKind::NetworkUnreachable, e);
    let b = match route {
        Route::Any => return Ok((None, local)),
        Route::Down { label } => {
            return Err(refused(NetError::Down {
                label: label.clone(),
            }));
        }
        Route::Bound(b) if b.exempt(local.ip()) => return Ok((None, local)),
        Route::Bound(b) => b,
    };
    let own = match local {
        SocketAddr::V4(_) => b.v4.map(IpAddr::V4),
        SocketAddr::V6(_) => b.v6.map(IpAddr::V6),
    }
    .ok_or_else(|| {
        refused(NetError::Family {
            label: b.label.clone(),
            ip: local.ip(),
        })
    })?;
    let ip = if b.by_address() { own } else { local.ip() };
    Ok((Some(b), SocketAddr::new(ip, local.port())))
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::Arc;

    use super::*;

    /// A second address of this computer as the chosen adapter.
    fn adapter() -> Route {
        Route::Bound(Arc::new(Binding {
            label: "Lab adapter".into(),
            name: "lo".into(),
            v4: Some(Ipv4Addr::new(127, 0, 0, 2)),
            loopback_too: true,
            ..Default::default()
        }))
    }

    fn any_address() -> SocketAddr {
        (Ipv4Addr::UNSPECIFIED, 0).into()
    }

    #[tokio::test]
    async fn nothing_waits_while_the_adapter_is_down() {
        let down = Route::Down {
            label: "Lab adapter".into(),
        };
        for local in [any_address(), (Ipv4Addr::LOCALHOST, 0).into()] {
            for e in [
                udp_bind(&down, local).await.err(),
                tcp_listen(&down, local).await.err(),
            ] {
                assert_eq!(e.unwrap().kind(), io::ErrorKind::NetworkUnreachable);
            }
        }
    }

    #[tokio::test]
    async fn an_address_the_adapter_has_not_is_refused() {
        let v6 = SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0));
        assert!(udp_bind(&adapter(), v6).await.is_err());
        assert!(tcp_listen(&adapter(), v6).await.is_err());
    }

    /// A waiting socket's own packets (a DHT node's questions) leave through the adapter, as a
    /// connection's do, though the system's routes prefer another.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_waiting_socket_sends_through_the_adapter() {
        static HELD: std::sync::Mutex<Vec<(bool, u32)>> = std::sync::Mutex::new(Vec::new());
        crate::net::set_interface_pin(|_, v6, index| {
            HELD.lock().unwrap().push((v6, index));
            Ok(())
        });
        let held = |index| {
            let all = HELD.lock().unwrap();
            all.iter().filter(|h| **h == (false, index)).count()
        };
        let adapter = Route::Bound(Arc::new(Binding {
            label: "Lab adapter".into(),
            name: "lab".into(),
            index: 4242,
            v4: Some(Ipv4Addr::new(127, 0, 0, 2)),
            ..Default::default()
        }));
        let _udp = udp_bind(&adapter, any_address()).await.unwrap();
        assert_eq!(held(4242), 1);
        let _tcp = tcp_listen(&adapter, any_address()).await.unwrap();
        assert_eq!(held(4242), 2);
        // One for this computer itself isn't held.
        let here = (Ipv4Addr::LOCALHOST, 0).into();
        let _here = udp_bind(&adapter, here).await.unwrap();
        assert_eq!(held(4242), 2);
    }

    /// Windows holds a socket to the adapter by its address: never every address. (Linux holds
    /// it to the device instead; its address stays the one asked for.)
    #[cfg(windows)]
    #[tokio::test]
    async fn a_waiting_socket_is_on_the_adapters_address() {
        let udp = udp_bind(&adapter(), any_address()).await.unwrap();
        assert_eq!(udp.local_addr().unwrap().ip(), Ipv4Addr::new(127, 0, 0, 2));
        let tcp = tcp_listen(&adapter(), any_address()).await.unwrap();
        let at = tcp.local_addr().unwrap();
        assert_eq!(at.ip(), Ipv4Addr::new(127, 0, 0, 2));
        // Another address of this computer, same port: no one is there.
        assert!(
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, at.port()))
                .await
                .is_err()
        );
        assert!(tokio::net::TcpStream::connect(at).await.is_ok());
    }
}
