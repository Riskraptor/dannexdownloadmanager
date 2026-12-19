//! Linux and macOS counterpart of `win32::adapters`: the computer's networks as several internet
//! connections at once need them (`crate::networks`). Read only.
//!
//! Linux: what each one is from /sys/class/net, gateways from the kernel's route table, DNS
//! servers from systemd-resolved, metered and "does it reach the internet" from NetworkManager
//! (both over the system bus; without them DDM can't tell, and asks nobody). macOS: the system's
//! own tools (networksetup, netstat, scutil); it has no word on metered connections for a
//! program without Apple's frameworks.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use crate::networks::{Adapter, Kind};

/// The networks that are up, the computer's own loopback left out.
pub fn network_adapters() -> Vec<Adapter> {
    let all = mdm_engine::net::adapters();
    let main = main_address();
    let mut out: Vec<Adapter> = Vec::new();
    let facts = facts(&all);
    // One without any address is not connected.
    let up = |a: &mdm_engine::net::Adapter| {
        !(a.v4.is_empty() && a.v6.is_empty() && a.local_only.is_empty())
    };
    for a in all.into_iter().filter(up) {
        let seen = facts.get(&a.name).cloned().unwrap_or_default();
        let len = |ip: Ipv4Addr| {
            let near = seen.nets.iter().find(|(net, len)| holds(*net, *len, ip));
            near.map_or(24, |(_, len)| *len)
        };
        let has = |ip: IpAddr| match ip {
            IpAddr::V4(v4) => a.v4.contains(&v4),
            IpAddr::V6(v6) => a.v6.contains(&v6),
        };
        out.push(Adapter {
            id: seen.id.unwrap_or_else(|| a.name.clone()),
            system: seen.system.unwrap_or_else(|| a.name.clone()),
            what: seen.what,
            kind: seen.kind,
            index: a.index,
            v4: a.v4.iter().map(|ip| (*ip, len(*ip))).collect(),
            gateways: seen.gateways,
            dns: seen.dns,
            metered: seen.metered,
            internet: seen.internet,
            main: main.is_some_and(has),
            loopback: false,
            v6: a.v6,
            device: a.name,
        });
    }
    out
}

/// What is known of an adapter beside its name and addresses.
#[derive(Clone, Debug, Default)]
struct Facts {
    id: Option<String>,
    system: Option<String>,
    what: String,
    kind: Kind,
    gateways: Vec<IpAddr>,
    /// The networks it is on.
    nets: Vec<(Ipv4Addr, u8)>,
    dns: Vec<IpAddr>,
    metered: Option<bool>,
    internet: Option<bool>,
}

fn holds(net: Ipv4Addr, len: u8, ip: Ipv4Addr) -> bool {
    let mask = match len {
        0 => 0,
        n => u32::MAX << (32 - u32::from(n.min(32))),
    };
    u32::from(net) & mask == u32::from(ip) & mask
}

/// The address the computer itself would leave from: the main connection's, whatever decides it
/// (metrics, a VPN's own rules). A datagram socket "connected" to an address nobody has sends
/// nothing.
fn main_address() -> Option<IpAddr> {
    let from = |here: &str, there: &str| {
        let s = UdpSocket::bind(here).ok()?;
        s.connect(there.parse::<SocketAddr>().ok()?).ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
    };
    from("0.0.0.0:0", "192.0.2.1:9").or_else(|| from("[::]:0", "[2001:db8::1]:9"))
}

// ---- Linux -------------------------------------------------------------------------------------

#[cfg(target_os = "linux")]
fn facts(all: &[mdm_engine::net::Adapter]) -> HashMap<String, Facts> {
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let routes6 = std::fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
    let mut out = HashMap::new();
    for a in all {
        let mut f = device(&a.name);
        (f.gateways, f.nets) = routes_of(&routes, &a.name);
        f.gateways.extend(gateways6_of(&routes6, &a.name));
        f.dns = bus::dns(a.index);
        (f.metered, f.internet) = bus::metered(&a.name);
        out.insert(a.name.clone(), f);
    }
    out
}

/// What the kernel says the device is.
#[cfg(target_os = "linux")]
fn device(name: &str) -> Facts {
    let dir = std::path::Path::new("/sys/class/net").join(name);
    let read = |file: &str| {
        let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
        text.trim().to_owned()
    };
    let base = |p: std::path::PathBuf| {
        let end = std::fs::canonicalize(p).ok()?;
        Some(end.file_name()?.to_string_lossy().into_owned())
    };
    let look = Look {
        name,
        dev_type: &read("uevent"),
        arp_type: read("type").parse().unwrap_or(0),
        driver: &base(dir.join("device/driver")).unwrap_or_default(),
        hardware: dir.join("device").exists(),
        wireless: dir.join("wireless").exists() || dir.join("phy80211").exists(),
        tunnel: dir.join("tun_flags").exists(),
    };
    let kind = kind_of(&look);
    // The USB device its interface is part of says what it is called.
    let product = read("device/../product");
    let id = (kind == Kind::Phone).then(|| match read("device/../serial") {
        serial if !serial.is_empty() => format!("phone:{serial}"),
        _ => format!("phone:{}", product.to_lowercase()),
    });
    Facts {
        id,
        what: product,
        kind,
        ..Facts::default()
    }
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
struct Look<'a> {
    name: &'a str,
    /// Its uevent file, with its `DEVTYPE=`.
    dev_type: &'a str,
    /// ARPHRD_*: 1 Ethernet, 65534 none (a tunnel).
    arp_type: u32,
    driver: &'a str,
    hardware: bool,
    wireless: bool,
    tunnel: bool,
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn kind_of(l: &Look) -> Kind {
    let of = |t: &str| {
        l.dev_type
            .lines()
            .any(|x| x.trim() == format!("DEVTYPE={t}"))
    };
    if of("wwan") {
        Kind::Mobile
    } else if matches!(l.driver, "rndis_host" | "ipheth") || l.name.starts_with("bnep") {
        // Android's and the iPhone's shared internet over USB, a phone's over Bluetooth.
        Kind::Phone
    } else if l.tunnel || of("wireguard") || l.arp_type == 65534 || l.name.starts_with("ppp") {
        Kind::Vpn
    } else if l.wireless || of("wlan") {
        Kind::Wifi
    } else if l.hardware {
        Kind::Cable
    } else {
        Kind::Virtual
    }
}

/// Adapter `name`'s default gateways and networks in /proc/net/route (little-endian hex).
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn routes_of(table: &str, name: &str) -> (Vec<IpAddr>, Vec<(Ipv4Addr, u8)>) {
    let ip = |hex: &str| {
        let n = u32::from_str_radix(hex, 16).ok()?;
        Some(Ipv4Addr::from(n.to_le_bytes()))
    };
    let (mut gateways, mut nets) = (Vec::new(), Vec::new());
    for line in table.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [iface, dest, gateway, flags, _, _, _, mask, ..] = f[..] else {
            continue;
        };
        let up = u32::from_str_radix(flags, 16).is_ok_and(|f| f & 1 != 0);
        let (Some(dest), Some(gateway), Some(mask)) = (ip(dest), ip(gateway), ip(mask)) else {
            continue;
        };
        if iface != name || !up {
            continue;
        }
        if !gateway.is_unspecified() && mask.is_unspecified() {
            gateways.push(IpAddr::V4(gateway));
        } else if gateway.is_unspecified() && !mask.is_unspecified() {
            nets.push((dest, u32::from(mask).leading_ones() as u8));
        }
    }
    (gateways, nets)
}

/// Its IPv6 default gateways in /proc/net/ipv6_route.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn gateways6_of(table: &str, name: &str) -> Vec<IpAddr> {
    let one = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [dest, len, _, _, next, _, _, _, flags, iface] = f[..] else {
            return None;
        };
        let up = u32::from_str_radix(flags, 16).is_ok_and(|f| f & 1 != 0);
        let all = len == "00" && dest.bytes().all(|b| b == b'0');
        let next = u128::from_str_radix(next, 16).ok().filter(|n| *n != 0)?;
        (iface == name && up && all).then(|| IpAddr::V6(next.into()))
    };
    table.lines().filter_map(one).collect()
}

/// The system bus: systemd-resolved's DNS servers of each network, NetworkManager's word on
/// what it costs. One connection, kept.
#[cfg(target_os = "linux")]
mod bus {
    use std::net::IpAddr;
    use std::sync::OnceLock;

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::OwnedObjectPath;

    fn system() -> Option<&'static Connection> {
        static BUS: OnceLock<Option<Connection>> = OnceLock::new();
        BUS.get_or_init(|| Connection::system().ok()).as_ref()
    }

    pub fn dns(index: u32) -> Vec<IpAddr> {
        let ask = || -> zbus::Result<Vec<(i32, Vec<u8>)>> {
            let Some(bus) = system() else {
                return Ok(Vec::new());
            };
            let at = "org.freedesktop.resolve1";
            let resolved = Proxy::new(
                bus,
                at,
                "/org/freedesktop/resolve1",
                "org.freedesktop.resolve1.Manager",
            )?;
            let link: OwnedObjectPath = resolved.call("GetLink", &(index as i32,))?;
            Proxy::new(bus, at, link, "org.freedesktop.resolve1.Link")?.get_property("DNS")
        };
        let ip = |(_, bytes): (i32, Vec<u8>)| match bytes.len() {
            4 => Some(IpAddr::from(<[u8; 4]>::try_from(bytes).ok()?)),
            16 => Some(IpAddr::from(<[u8; 16]>::try_from(bytes).ok()?)),
            _ => None,
        };
        let found = ask().unwrap_or_default().into_iter().filter_map(ip);
        found.filter(|ip| crate::networks::asked(*ip)).collect()
    }

    /// Metered, and whether the internet is reached; None where it can't say.
    pub fn metered(name: &str) -> (Option<bool>, Option<bool>) {
        let ask = || -> zbus::Result<(u32, u32)> {
            let bus = system().ok_or(zbus::Error::InterfaceNotFound)?;
            let at = "org.freedesktop.NetworkManager";
            let nm = Proxy::new(bus, at, "/org/freedesktop/NetworkManager", at)?;
            let device: OwnedObjectPath = nm.call("GetDeviceByIpIface", &(name,))?;
            let device = Proxy::new(bus, at, device, "org.freedesktop.NetworkManager.Device")?;
            // NetworkManager before 1.16 says nothing of the second.
            let reach = device.get_property("Ip4Connectivity").unwrap_or(0);
            Ok((device.get_property("Metered")?, reach))
        };
        let Ok((cost, reach)) = ask() else {
            return (None, None);
        };
        let cost = match cost {
            1 | 3 => Some(true),
            2 | 4 => Some(false),
            _ => None,
        };
        let reach = match reach {
            1 | 2 => Some(false),
            3 | 4 => Some(true),
            _ => None,
        };
        (cost, reach)
    }
}

// ---- macOS -------------------------------------------------------------------------------------

/// Three of the system's tools are asked: at most every ten seconds while nothing changed.
#[cfg(target_os = "macos")]
fn facts(all: &[mdm_engine::net::Adapter]) -> HashMap<String, Facts> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Kept = (Vec<String>, Instant, HashMap<String, Facts>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let now: Vec<String> = all
        .iter()
        .map(|a| format!("{} {:?} {:?}", a.name, a.v4, a.v6))
        .collect();
    let mut kept = KEPT.lock().unwrap();
    if let Some((was, at, facts)) = &*kept
        && *was == now
        && at.elapsed() < Duration::from_secs(10)
    {
        return facts.clone();
    }
    let ask = |tool: &str, args: &[&str]| {
        let out = std::process::Command::new(tool)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let ports = ask("/usr/sbin/networksetup", &["-listallhardwareports"]);
    let routes = ask("/usr/sbin/netstat", &["-rn"]);
    let dns = ask("/usr/sbin/scutil", &["--dns"]);
    let facts: HashMap<String, Facts> = all
        .iter()
        .map(|a| (a.name.clone(), mac_facts(&a.name, &ports, &routes, &dns)))
        .collect();
    *kept = Some((now, Instant::now(), facts.clone()));
    facts
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn facts(_: &[mdm_engine::net::Adapter]) -> HashMap<String, Facts> {
    HashMap::new()
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn mac_facts(name: &str, ports: &str, routes: &str, dns: &str) -> Facts {
    let mut port = None;
    let mut last = "";
    for line in ports.lines() {
        if let Some(p) = line.strip_prefix("Hardware Port: ") {
            last = p.trim();
        } else if line.strip_prefix("Device: ").map(str::trim) == Some(name) {
            port = Some(last.to_owned());
        }
    }
    let said = port.as_deref().unwrap_or_default().to_lowercase();
    let kind = if said.contains("wi-fi") || said.contains("airport") {
        Kind::Wifi
    } else if ["iphone", "ipad", "android", "bluetooth pan"]
        .iter()
        .any(|w| said.contains(w))
    {
        Kind::Phone
    } else if ["utun", "ppp", "ipsec", "tun", "tap"]
        .iter()
        .any(|t| name.starts_with(t))
    {
        Kind::Vpn
    } else if port.is_some() {
        Kind::Cable
    } else {
        Kind::Virtual
    };
    // "default  192.168.1.1  UGScg  en0" and, for IPv6, "default  fe80::1%en0  UGcg  en0".
    let gateway = |line: &str| {
        let f: Vec<&str> = line.split_whitespace().collect();
        let [first, gateway, _, iface, ..] = f[..] else {
            return None;
        };
        let ours = first == "default" && iface == name;
        ours.then(|| gateway.split('%').next()?.parse().ok())?
    };
    // A resolver of its own for each network, under "DNS configuration (for scoped queries)".
    let mut servers: Vec<IpAddr> = Vec::new();
    let mut now: Vec<IpAddr> = Vec::new();
    let scoped = dns.split("for scoped queries").nth(1).unwrap_or_default();
    for line in scoped.lines().map(str::trim) {
        if line.starts_with("resolver #") {
            now.clear();
        } else if let Some((key, value)) = line.split_once(" : ") {
            if key.starts_with("nameserver[") {
                now.extend(value.trim().parse::<IpAddr>().ok());
            } else if key.trim() == "if_index" && value.contains(&format!("({name})")) {
                servers.append(&mut now);
            }
        }
    }
    servers.retain(|ip| crate::networks::asked(*ip));
    let id = match &port {
        Some(p) if kind == Kind::Phone => Some(format!("phone:{}", p.to_lowercase())),
        _ => None,
    };
    Facts {
        id,
        system: port,
        kind,
        gateways: routes.lines().filter_map(gateway).collect(),
        dns: servers,
        ..Facts::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_device_is() {
        let look = Look {
            name: "eth0",
            dev_type: "INTERFACE=eth0\nIFINDEX=2\n",
            arp_type: 1,
            driver: "e1000e",
            hardware: true,
            wireless: false,
            tunnel: false,
        };
        assert_eq!(kind_of(&look), Kind::Cable);
        let wifi = Look {
            name: "wlan0",
            dev_type: "DEVTYPE=wlan\nINTERFACE=wlan0\n",
            wireless: true,
            ..look
        };
        assert_eq!(kind_of(&wifi), Kind::Wifi);
        let phone = Look {
            name: "usb0",
            driver: "rndis_host",
            dev_type: "",
            wireless: false,
            ..wifi
        };
        assert_eq!(kind_of(&phone), Kind::Phone);
        let wireguard = Look {
            name: "wg0",
            dev_type: "DEVTYPE=wireguard\n",
            driver: "",
            hardware: false,
            arp_type: 65534,
            ..phone
        };
        assert_eq!(kind_of(&wireguard), Kind::Vpn);
        let bridge = Look {
            name: "docker0",
            dev_type: "DEVTYPE=bridge\n",
            arp_type: 1,
            ..wireguard
        };
        assert_eq!(kind_of(&bridge), Kind::Virtual);
    }

    #[test]
    fn the_kernels_routes() {
        let route = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n\
                     eth0\t00000000\t0100000A\t0003\t0\t0\t100\t00000000\n\
                     wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\n";
        let (gateways, nets) = routes_of(route, "wlan0");
        assert_eq!(gateways, ["192.168.1.1".parse::<IpAddr>().unwrap()]);
        assert_eq!(nets, [("192.168.1.0".parse().unwrap(), 24)]);
        assert!(holds(nets[0].0, nets[0].1, "192.168.1.77".parse().unwrap()));
        let six = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000258 00000001 00000000 00000003 wlan0\n\
                   fe800000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 wlan0\n";
        assert_eq!(
            gateways6_of(six, "wlan0"),
            ["fe80::1".parse::<IpAddr>().unwrap()]
        );
        assert!(gateways6_of(six, "eth0").is_empty());
    }

    #[test]
    fn what_macos_tools_say() {
        let ports = "\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: 00:00:5e:00:53:01\n\n\
                     Hardware Port: iPhone USB\nDevice: en7\nEthernet Address: N/A\n";
        let routes = "Routing tables\n\nInternet:\nDestination Gateway Flags Netif Expire\n\
                      default 192.168.1.1 UGScg en0\ndefault 172.20.10.1 UGScIg en7\n\
                      Internet6:\ndefault fe80::1%en0 UGcg en0\n";
        let dns = "DNS configuration\n\nresolver #1\n  nameserver[0] : 192.168.1.1\n\n\
                   DNS configuration (for scoped queries)\n\n\
                   resolver #1\n  nameserver[0] : 192.168.1.1\n  if_index : 4 (en0)\n\n\
                   resolver #2\n  nameserver[0] : 172.20.10.1\n  if_index : 9 (en7)\n";
        let wifi = mac_facts("en0", ports, routes, dns);
        assert_eq!(
            (wifi.kind, wifi.system.as_deref()),
            (Kind::Wifi, Some("Wi-Fi"))
        );
        assert_eq!(wifi.gateways.len(), 2);
        assert_eq!(wifi.dns, ["192.168.1.1".parse::<IpAddr>().unwrap()]);
        let phone = mac_facts("en7", ports, routes, dns);
        assert_eq!(phone.kind, Kind::Phone);
        assert_eq!(phone.id.as_deref(), Some("phone:iphone usb"));
        assert_eq!(phone.dns, ["172.20.10.1".parse::<IpAddr>().unwrap()]);
        assert_eq!(mac_facts("utun3", ports, routes, dns).kind, Kind::Vpn);
    }
}
