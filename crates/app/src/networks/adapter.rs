//! One network adapter as the system describes it, and what it is to a person.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use mdm_engine::net::Binding;
use serde::{Deserialize, Serialize};

/// What a network is. A phone is one plugged in with its internet shared (USB or Bluetooth).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wifi,
    #[default]
    Cable,
    Phone,
    /// The computer's own mobile data (a SIM card).
    Mobile,
    Vpn,
    /// A program's, not a device's (a virtual machine's switch).
    Virtual,
}

impl Kind {
    /// Used without being asked for: a device of the house. A phone's and mobile data cost, a
    /// VPN's and a program's lead who knows where.
    pub fn by_itself(self) -> bool {
        matches!(self, Kind::Wifi | Kind::Cable)
    }
}

/// An adapter that is up (`win32::network_adapters`, `unix::network_adapters`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adapter {
    /// The same every time it comes back.
    pub id: String,
    /// As the system calls it ("Ethernet 2").
    pub system: String,
    /// The device's name, for what a connection is held to (Linux, macOS: "wlan0", "en0").
    pub device: String,
    /// The maker's description, if the system has one.
    pub what: String,
    pub kind: Kind,
    pub index: u32,
    pub v4: Vec<(Ipv4Addr, u8)>,
    pub v6: Vec<Ipv6Addr>,
    pub gateways: Vec<IpAddr>,
    pub dns: Vec<IpAddr>,
    /// Its data is counted or paid for; None: the system can't say.
    pub metered: Option<bool>,
    /// The internet is reached through it; None: the system can't say.
    pub internet: Option<bool>,
    /// What the computer uses for everything else.
    pub main: bool,
    /// The tests' networks, on this computer's loopback (`MDM_TEST_NETWORKS`).
    pub loopback: bool,
}

impl Adapter {
    /// What holds a connection to it; None while it leads nowhere: without an address from a
    /// router (a cable into nothing gives itself 169.254.x.x), or without a way out.
    pub fn binding(&self) -> Option<Binding> {
        // A tunnel and a SIM card's link are the way out themselves: the system lists no
        // gateway for them.
        let direct = self.loopback || matches!(self.kind, Kind::Vpn | Kind::Mobile);
        let way = |v4: bool| direct || self.gateways.iter().any(|g| g.is_ipv4() == v4);
        let v4 = self.v4.iter().map(|(ip, _)| *ip);
        let v4 = v4.filter(|_| way(true)).find(|ip| !ip.is_link_local());
        // Global addresses only (2000::/3): others don't leave the house.
        let v6 = self.v6.iter().copied().filter(|_| way(false));
        let v6 = v6
            .into_iter()
            .find(|ip| ip.segments()[0] & 0xe000 == 0x2000);
        if v4.is_none() && v6.is_none() {
            return None;
        }
        Some(Binding {
            label: self.system.clone(),
            name: self.device.clone(),
            index: self.index,
            v4,
            v6,
            loopback_too: self.loopback,
        })
    }

    /// The DNS servers it was given, to ask through it. One of its own link (fe80::…) needs the
    /// adapter's number beside it and is left out: a router that gives one gives its IPv4 too.
    pub fn dns_servers(&self) -> Vec<SocketAddr> {
        let own_link = |ip: &IpAddr| match ip {
            IpAddr::V4(v4) => v4.is_link_local(),
            IpAddr::V6(v6) => matches!(v6.segments()[0] & 0xffc0, 0xfe80 | 0xfec0),
        };
        let all = self.dns.iter().copied();
        all.filter(|ip| !ip.is_unspecified() && !own_link(ip))
            .map(|ip| SocketAddr::new(ip, 53))
            .collect()
    }

    /// Both on the same part of the same network: one router, one line to the internet.
    pub fn same_line(&self, other: &Adapter) -> bool {
        let net = |ip: Ipv4Addr, len: u8| match len {
            0 => 0,
            n => u32::from(ip) & (u32::MAX << (32 - u32::from(n.min(32)))),
        };
        let shares = |a: &(Ipv4Addr, u8), b: &(Ipv4Addr, u8)| {
            // A /32 (a tunnel's) is no network to share.
            a.1 == b.1 && a.1 < 31 && net(a.0, a.1) == net(b.0, b.1)
        };
        let gateway = self
            .gateways
            .iter()
            .any(|g| g.is_ipv4() && other.gateways.contains(g));
        gateway
            && self
                .v4
                .iter()
                .any(|a| other.v4.iter().any(|b| shares(a, b)))
    }
}

/// What Windows says of an adapter that tells what it is.
#[cfg(any(windows, test))]
pub struct Look<'a> {
    /// Its interface type (IANA's numbers).
    pub if_type: u32,
    /// Its description.
    pub what: &'a str,
    /// It is a device, not a program's.
    pub hardware: bool,
}

/// What an adapter is, from what Windows says of it.
#[cfg(any(windows, test))]
pub fn kind_of(l: &Look) -> Kind {
    const WIFI: u32 = 71;
    const MOBILE: [u32; 2] = [243, 244];
    // A dial-up or VPN connection, a tunnel.
    const TUNNELS: [u32; 2] = [23, 131];
    // A phone's internet over USB (Android's is a "Remote NDIS" device) or Bluetooth.
    const PHONES: [&str; 5] = [
        "remote ndis",
        "rndis",
        "apple mobile device",
        "personal area network",
        "usb tether",
    ];
    const VPNS: [&str; 16] = [
        "vpn",
        "wireguard",
        "wintun",
        "tap-windows",
        "tap-win32",
        "tunnel",
        "tailscale",
        "zerotier",
        "nordlynx",
        "cloudflare warp",
        "anyconnect",
        "globalprotect",
        "fortinet",
        "hamachi",
        "ppp adapter",
        "wan miniport",
    ];
    let what = l.what.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| what.contains(w));
    if MOBILE.contains(&l.if_type) {
        Kind::Mobile
    } else if says(&PHONES) {
        Kind::Phone
    } else if TUNNELS.contains(&l.if_type) || says(&VPNS) {
        Kind::Vpn
    } else if !l.hardware || what.contains("virtual") {
        Kind::Virtual
    } else if l.if_type == WIFI {
        Kind::Wifi
    } else {
        Kind::Cable
    }
}

/// A phone's id: its USB adapter gets another number and address almost every time it is
/// plugged in, its description stays ("Remote NDIS based Internet Sharing Device #3").
#[cfg(any(windows, test))]
pub(super) fn phone_id(what: &str) -> String {
    let plain = match what.rsplit_once(" #") {
        Some((name, n)) if n.chars().all(|c| c.is_ascii_digit()) => name,
        _ => what,
    };
    format!("phone:{}", plain.to_lowercase())
}
