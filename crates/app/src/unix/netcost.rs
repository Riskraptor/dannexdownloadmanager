//! Linux and macOS counterparts of `win32::netcost`: what the connection costs (Linux:
//! NetworkManager's Metered property, over the system bus), and the gateways and DNS servers the
//! latency probe may ask when no download server is known.

use std::net::IpAddr;

/// NetworkManager's word on the primary connection (its `Metered`: 1 yes, 3 guessed yes; 2 and
/// 4 no; 0 unknown). None without NetworkManager, or when it doesn't know.
#[cfg(target_os = "linux")]
pub fn connection_cost() -> Option<crate::network::Cost> {
    let ask = || -> zbus::Result<u32> {
        let conn = zbus::blocking::Connection::system()?;
        let nm = zbus::blocking::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )?;
        nm.get_property::<u32>("Metered")
    };
    match ask() {
        Ok(0) => None,
        Ok(m) => Some(crate::network::Cost {
            metered: matches!(m, 1 | 3),
            ..Default::default()
        }),
        Err(e) => {
            tracing::debug!("connection cost: no answer from NetworkManager ({e})");
            None
        }
    }
}

/// The default gateways, then the DNS servers (systemd-resolved's own servers when the system's
/// file names only its local stub), each once, this computer's own left out.
pub fn probe_targets() -> Vec<IpAddr> {
    let mut out: Vec<IpAddr> = Vec::new();
    let mut add = |ip: IpAddr| {
        if !ip.is_loopback() && !ip.is_unspecified() && !out.contains(&ip) {
            out.push(ip);
        }
    };
    for g in gateways() {
        add(g);
    }
    for file in ["/run/systemd/resolve/resolv.conf", "/etc/resolv.conf"] {
        if let Ok(text) = std::fs::read_to_string(file) {
            for ip in nameservers(&text) {
                add(ip);
            }
        }
    }
    out
}

/// `nameserver` lines of a resolv.conf.
pub(crate) fn nameservers(text: &str) -> Vec<IpAddr> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("nameserver"))
        .filter_map(|rest| rest.trim().split('%').next()?.parse().ok())
        .collect()
}

/// Linux: the default routes' gateways from /proc/net/route (IPv4, little-endian hex).
#[cfg(target_os = "linux")]
fn gateways() -> Vec<IpAddr> {
    std::fs::read_to_string("/proc/net/route")
        .map(|t| route_gateways(&t))
        .unwrap_or_default()
}

/// macOS: `route -n get default`'s gateway line.
#[cfg(target_os = "macos")]
fn gateways() -> Vec<IpAddr> {
    let out = std::process::Command::new("route")
        .args(["-n", "get", "default"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let Ok(out) = out else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().strip_prefix("gateway:"))
        .filter_map(|g| g.trim().parse().ok())
        .collect()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn gateways() -> Vec<IpAddr> {
    Vec::new()
}

/// The gateways of /proc/net/route's default routes (destination 0, a gateway flag).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn route_gateways(table: &str) -> Vec<IpAddr> {
    table
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (dest, gw, flags) = (f.get(1)?, f.get(2)?, f.get(3)?);
            let flags = u32::from_str_radix(flags, 16).ok()?;
            // RTF_UP | RTF_GATEWAY, to everywhere.
            if *dest != "00000000" || flags & 0x3 != 0x3 {
                return None;
            }
            let g = u32::from_str_radix(gw, 16).ok()?;
            Some(IpAddr::V4(std::net::Ipv4Addr::from(g.to_le_bytes())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_systems_files() {
        let conf = "# generated\nnameserver 127.0.0.53\nnameserver 192.168.1.1\nnameserver fe80::1%wlan0\noptions edns0\n";
        let ns = nameservers(conf);
        assert_eq!(ns.len(), 3);
        assert_eq!(ns[1], "192.168.1.1".parse::<IpAddr>().unwrap());
        let route = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n\
                     wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\n";
        assert_eq!(
            route_gateways(route),
            vec!["192.168.1.1".parse::<IpAddr>().unwrap()]
        );
    }
}
