//! The port the session listens on, free for TCP and uTP (UDP) alike: librqbit binds TCP first and
//! goes on without uTP, silently, when UDP can't have the same number, and the peers that take
//! only uTP are then never reached.

use super::*;

/// How many ports [`port_for_both`] asks the system for before leaving the choice to librqbit.
const PORT_TRIES: usize = 20;

/// How long a session waits for the port it asks (Torrent settings', or the one saved) to be free
/// for TCP and UDP: the session before it, stopped, may still be letting its uTP socket go.
pub(crate) const PORT_WAIT: Duration = Duration::from_secs(2);

/// How many ports a session whose port DDM picked tries before it keeps TCP alone: between the
/// pick and librqbit's own binds (its TCP listener, then uTP's socket on the same number) another
/// program can take the port for UDP. Until the last try librqbit is told to fail then
/// (`require_utp`) instead of going on without uTP, silently for the session's whole run, and the
/// session starts again on another port; the last try may keep TCP alone.
pub(crate) const UTP_TRIES: usize = 3;

/// The address the session's listeners bind on: the listener's own, with every IPv4 address for
/// an IPv4-only session on every one.
fn listener_ip(l: &ListenerOptions) -> std::net::IpAddr {
    match l.listen_addr.ip() {
        std::net::IpAddr::V6(v6) if l.ipv4_only && v6.is_unspecified() => {
            std::net::IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        }
        ip => ip,
    }
}

/// `port` on the listener `l`'s address (0: one the system gives, read back), when it is free
/// for TCP and UDP alike, tried as librqbit binds them (`librqbit::listen`: the TCP listener,
/// then librqbit-utp's socket on the same number) and let go of at once for it. A system-given
/// port is asked of the TCP side, or of UDP's with `from_udp` ([`port_for_both`] takes turns): on
/// Windows each allocator can hand out numbers in a range the system has taken from the other
/// (Hyper-V's, WSL's: `netsh int ipv4 show excludedportrange`, and those move as they start and
/// stop), and a whole run of [`PORT_TRIES`] picks from one side alone could find nothing.
pub(crate) fn free_for_both(l: &ListenerOptions, port: u16, from_udp: bool) -> Option<u16> {
    use librqbit_dualstack_sockets::{BindOpts, UdpSocket};
    // Without the adapter's device: a port free without it is free with it.
    let ip = listener_ip(l);
    let dualstack = !l.ipv4_only;
    if port != 0 || from_udp {
        let udp = UdpSocket::bind_udp((ip, port).into(), BindOpts::default()).ok()?;
        let port = udp.bind_addr().port();
        tcp_free(ip, port, dualstack)?;
        return Some(port);
    }
    let port = tcp_free(ip, 0, dualstack)?;
    UdpSocket::bind_udp((ip, port).into(), BindOpts::default()).ok()?;
    Some(port)
}

/// The TCP port `port` (0: one the system gives) bound on `ip` as librqbit's listener binds it,
/// dual-stack on IPv6's every address unless `dualstack` is false (a plain IPv6 bind is IPv6
/// only on Windows, and a port another program has on IPv4 would probe free), and let go of at
/// once: the port, when it was free. Without the address reuse `librqbit-dualstack-sockets` sets
/// on every TCP socket, on Windows: there a bind with it takes a port another socket
/// that set it too is listening on (another of DDM's sessions), so a probe with it saw such a
/// port as free, and two sessions could pick the same one. Elsewhere the reuse only lets a bind
/// take a port whose last connections are still closing (as librqbit's own bind and Rust's
/// `TcpListener` do), never one something listens on: kept, or the port of the session just
/// stopped would probe taken for a minute.
fn tcp_free(ip: std::net::IpAddr, port: u16, dualstack: bool) -> Option<u16> {
    use socket2::{Domain, Socket, Type};
    let addr = SocketAddr::new(ip, port);
    let socket = Socket::new(Domain::for_address(addr), Type::STREAM, None).ok()?;
    #[cfg(not(windows))]
    socket.set_reuse_address(true).ok()?;
    if ip.is_ipv6() {
        socket
            .set_only_v6(!(dualstack && ip.is_unspecified()))
            .ok()?;
    }
    socket.bind(&addr.into()).ok()?;
    socket.listen(1).ok()?;
    Some(socket.local_addr().ok()?.as_socket()?.port())
}

/// A port the listener `l` can have for TCP and uTP (UDP) alike. librqbit binds TCP
/// first, on `l`'s port (0: any the system gives), then UDP on the same number; when that number
/// is taken for UDP (another program's socket: TCP and UDP ports are handed out apart; a range
/// Windows keeps for UDP only), it goes on without uTP for the whole session, saying so in its
/// log only, and the peers that take only uTP are never reached. `l`'s own port when that is free
/// for both; else (or with port 0) one the system gives for TCP, read back, that UDP has free
/// too. None when none was found.
pub(crate) fn port_for_both(l: &ListenerOptions) -> Option<u16> {
    let asked = l.listen_addr.port();
    if asked != 0
        && let Some(port) = free_for_both(l, asked, false)
    {
        return Some(port);
    }
    (0..PORT_TRIES).find_map(|i| free_for_both(l, 0, i % 2 == 1))
}

/// Tests only: what happens in the moment between the port's pick and librqbit's own binds
/// ([`Torrents::start`]), for the session whose state folder it is: another program taking the
/// port for UDP there.
#[cfg(test)]
pub(crate) mod gap {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    type Hook = Arc<dyn Fn(u16) + Send + Sync>;
    static HOOKS: Mutex<Vec<(PathBuf, Hook)>> = Mutex::new(Vec::new());

    /// Run `f` with the port each time the session of `state` is about to bind it.
    pub(crate) fn on(state: &Path, f: impl Fn(u16) + Send + Sync + 'static) {
        HOOKS.lock().unwrap().push((state.to_owned(), Arc::new(f)));
    }

    pub(crate) fn reached(state: &Path, port: u16) {
        let hooks: Vec<Hook> = HOOKS
            .lock()
            .unwrap()
            .iter()
            .filter(|(s, _)| s == state)
            .map(|(_, f)| f.clone())
            .collect();
        for f in hooks {
            f(port);
        }
    }
}
