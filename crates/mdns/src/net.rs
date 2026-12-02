//! The network side: this computer's interfaces with their netmasks (which network an address is
//! on), and Multicast DNS's sockets: port 5353 on each family, shared with the system's own
//! responder and any other program (SO_REUSEADDR), its group joined on each interface DDM
//! listens on, and nowhere else.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Multicast DNS's groups and port (RFC 6762).
pub const GROUP_V4: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
pub const GROUP_V6: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 0xfb);
pub const PORT: u16 = 5353;

/// One of the computer's interfaces (the loopback left out).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Iface {
    /// As the system names it ("Wi-Fi", "Ethernet 2", "wlan0").
    pub name: String,
    pub index: u32,
    /// Its addresses and their prefix lengths.
    pub v4: Vec<(Ipv4Addr, u8)>,
    pub v6: Vec<(Ipv6Addr, u8)>,
}

fn prefix_len(mask: &[u8]) -> u8 {
    mask.iter().map(|b| b.count_ones() as u8).sum()
}

fn same_net(a: &[u8], b: &[u8], prefix: u8) -> bool {
    let mut left = u32::from(prefix);
    for (x, y) in a.iter().zip(b) {
        let bits = left.min(8);
        if bits == 0 {
            return true;
        }
        let mask = 0xffu8 << (8 - bits);
        if x & mask != y & mask {
            return false;
        }
        left -= bits;
    }
    true
}

impl Iface {
    /// Whether `ip` is one of its own addresses.
    pub fn holds(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v) => self.v4.iter().any(|(a, _)| *a == v),
            IpAddr::V6(v) => self.v6.iter().any(|(a, _)| *a == v),
        }
    }

    /// Whether `ip` is on its network (the same subnet as one of its addresses).
    pub fn on_link(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v) => self
                .v4
                .iter()
                .any(|(a, p)| same_net(&a.octets(), &v.octets(), *p)),
            IpAddr::V6(v) => self
                .v6
                .iter()
                .any(|(a, p)| same_net(&a.octets(), &v.octets(), *p)),
        }
    }
}

/// The computer's interfaces with an address, as the system lists them (an address without a
/// netmask is taken as IPv4's /24, a cable's 169.254 /16, or IPv6's /64).
pub fn interfaces() -> Vec<Iface> {
    use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig};
    let mut out: Vec<Iface> = Vec::new();
    for nic in NetworkInterface::show().unwrap_or_default() {
        if nic.internal {
            continue;
        }
        // Linux lists an interface once per address: gathered by name.
        let at = match out.iter().position(|a| a.name == nic.name) {
            Some(i) => i,
            None => {
                out.push(Iface {
                    name: nic.name.clone(),
                    index: nic.index,
                    v4: Vec::new(),
                    v6: Vec::new(),
                });
                out.len() - 1
            }
        };
        for addr in &nic.addr {
            match addr {
                Addr::V4(v) if !v.ip.is_loopback() && !v.ip.is_unspecified() => {
                    let p = match v.netmask {
                        Some(m) if !m.is_unspecified() => prefix_len(&m.octets()),
                        _ if v.ip.is_link_local() => 16,
                        _ => 24,
                    };
                    out[at].v4.push((v.ip, p));
                }
                Addr::V6(v) if !v.ip.is_loopback() && !v.ip.is_unspecified() => {
                    let p = match v.netmask {
                        Some(m) if !m.is_unspecified() => prefix_len(&m.octets()),
                        _ => 64,
                    };
                    out[at].v6.push((v.ip, p));
                }
                _ => {}
            }
        }
    }
    out.retain(|i| !i.v4.is_empty() || !i.v6.is_empty());
    out
}

/// The interface a packet from `from` came in on: an IPv6 link-local sender's zone, else the
/// one whose network holds it.
pub fn arrived_on(ifaces: &[Iface], from: SocketAddr) -> Option<&Iface> {
    if let SocketAddr::V6(v6) = from
        && v6.scope_id() != 0
        && let Some(i) = ifaces.iter().find(|i| i.index == v6.scope_id())
    {
        return Some(i);
    }
    let ip = match from.ip() {
        IpAddr::V6(v) => v.to_ipv4_mapped().map_or(IpAddr::V6(v), IpAddr::V4),
        ip => ip,
    };
    ifaces
        .iter()
        .find(|i| i.holds(ip))
        .or_else(|| ifaces.iter().find(|i| i.on_link(ip)))
}

/// The name of the adapter a computer at `ip` is reached over ("Wi-Fi", "Ethernet"), when one
/// of this computer's networks holds it.
pub fn adapter_for(ip: IpAddr) -> Option<String> {
    let ifaces = interfaces();
    ifaces
        .iter()
        .find(|i| i.on_link(ip))
        .map(|i| i.name.clone())
}

fn reuse(s: &socket2::Socket) -> io::Result<()> {
    s.set_reuse_address(true)?;
    // macOS and the BSDs share a UDP port between programs only with SO_REUSEPORT (the
    // system's own responder sets it); Linux takes either.
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    s.set_reuse_port(true)?;
    Ok(())
}

/// The IPv4 socket: 0.0.0.0:5353 (multicast arrives there on every system), its group joined
/// on each of `on` (an address of each interface). Fails when the port can't be shared, or no
/// interface could join.
pub fn multicast_v4(on: &[Ipv4Addr]) -> io::Result<std::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    reuse(&s)?;
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)).into())?;
    s.set_multicast_ttl_v4(255)?;
    s.set_multicast_loop_v4(true)?;
    let mut joined = 0;
    for ip in on {
        match s.join_multicast_v4(&GROUP_V4, ip) {
            Ok(()) => joined += 1,
            Err(e) => tracing::debug!("mDNS: {ip} can't join its group: {e}"),
        }
    }
    if joined == 0 {
        return Err(io::Error::other("no interface joined the IPv4 group"));
    }
    s.set_nonblocking(true)?;
    Ok(s.into())
}

/// The IPv6 socket: [::]:5353, its group joined on each of the interfaces `on` (indexes).
pub fn multicast_v6(on: &[u32]) -> io::Result<std::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_only_v6(true)?;
    reuse(&s)?;
    s.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, PORT)).into())?;
    s.set_multicast_hops_v6(255)?;
    s.set_multicast_loop_v6(true)?;
    let mut joined = 0;
    for index in on {
        match s.join_multicast_v6(&GROUP_V6, *index) {
            Ok(()) => joined += 1,
            Err(e) => tracing::debug!("mDNS: interface {index} can't join its group: {e}"),
        }
    }
    if joined == 0 {
        return Err(io::Error::other("no interface joined the IPv6 group"));
    }
    s.set_nonblocking(true)?;
    Ok(s.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface() -> Iface {
        Iface {
            name: "Wi-Fi".into(),
            index: 7,
            v4: vec![("192.168.1.20".parse().unwrap(), 24)],
            v6: vec![
                ("fd12:3456::20".parse().unwrap(), 64),
                ("fe80::20".parse().unwrap(), 64),
            ],
        }
    }

    #[test]
    fn networks_by_their_prefix() {
        let i = iface();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(i.on_link(ip("192.168.1.99")));
        assert!(!i.on_link(ip("192.168.2.99")));
        assert!(i.on_link(ip("fd12:3456::99")));
        assert!(!i.on_link(ip("fd12:3457::99")));
        assert!(i.holds(ip("192.168.1.20")) && !i.holds(ip("192.168.1.21")));
        assert_eq!(prefix_len(&[255, 255, 240, 0]), 20);
        assert!(same_net(&[10, 1, 15, 1], &[10, 1, 0, 9], 20));
        assert!(!same_net(&[10, 1, 16, 1], &[10, 1, 0, 9], 20));
        assert!(same_net(&[1, 2, 3, 4], &[9, 9, 9, 9], 0));
    }

    #[test]
    fn a_packet_comes_in_on_its_network() {
        let cable = Iface {
            name: "Ethernet".into(),
            index: 9,
            v4: vec![("169.254.10.1".parse().unwrap(), 16)],
            v6: Vec::new(),
        };
        let list = [iface(), cable];
        let on = |s: &str| arrived_on(&list, s.parse().unwrap()).map(|i| i.name.as_str());
        assert_eq!(on("192.168.1.77:5353"), Some("Wi-Fi"));
        assert_eq!(on("169.254.200.3:5353"), Some("Ethernet"));
        assert_eq!(on("[fe80::99%9]:5353"), Some("Ethernet"), "its zone");
        assert_eq!(on("[::ffff:192.168.1.77]:5353"), Some("Wi-Fi"));
        assert_eq!(on("10.9.9.9:5353"), None);
    }
}
