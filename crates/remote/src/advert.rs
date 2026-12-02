//! What DDM says of itself on the local network while its listener runs (mDNS / DNS-SD, through
//! crates/mdns): a `_ddm._tcp` service on each address it listens on, at its port, with TXT
//! records a phone or another DDM recognises it by, and the other DDMs it hears saying the same.
//!
//! - `ca`: the SHA-256 of DDM's certificate authority (lowercase hex of its DER, as the pairing
//!   QR code's `ca`): a paired phone or DDM knows its own DDM by it, whatever its name or address.
//! - `id`: this DDM's id (LAN Boost's, `computer` in a pairing's answer).
//! - `v`: its version; `name`: the computer's name.
//! - `api`: the remote control's page and API answer (`1`), or only LAN Boost's routes (`0`);
//!   `lan`: LAN Boost is on (`1`).
//!
//! Nothing is said while the listener is off, or listens on this computer only; a goodbye is
//! said when it stops, and the new addresses when they change.

use std::net::{IpAddr, SocketAddr};

/// The service type.
pub const SERVICE: &str = "_ddm._tcp.local.";

/// What this DDM is called on the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// Its id (LAN Boost's): None until set, then the authority's pin stands in.
    pub id: Option<String>,
    /// The computer's name as people know it: None, the system's.
    pub name: Option<String>,
}

/// Another DDM heard on the local network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nearby {
    pub id: String,
    /// Its authority's SHA-256 (lowercase hex).
    pub ca: String,
    pub name: String,
    pub version: String,
    /// Its remote control's page and API answer.
    pub api: bool,
    /// LAN Boost is on there.
    pub lan: bool,
    /// Its iroh NodeId, while it can be reached from anywhere.
    pub node: Option<String>,
    /// Where it is reached, the best first: an address on a network of this computer's, then
    /// a home network's before a cable's.
    pub addrs: Vec<SocketAddr>,
}

/// The computer's name as Windows shows it (COMPUTERNAME keeps its case), else the host name.
pub fn system_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .map(|n| crate::devices::clean_name(n.trim()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Dannex Download Manager".to_owned())
}

/// The service for this DDM: `id` and `name` (its instance), its authority's `pin`, `port`, and
/// what answers there.
pub(crate) fn service(
    id: &str,
    name: &str,
    pin: &str,
    port: u16,
    api: bool,
    lan: bool,
    node: Option<&str>,
) -> mdm_mdns::Service {
    let flag = |b: bool| if b { "1" } else { "0" }.to_owned();
    mdm_mdns::Service {
        ty: SERVICE.into(),
        instance: name.to_owned(),
        host: host_label(id),
        port,
        txt: vec![
            ("ca".into(), pin.to_owned()),
            ("id".into(), id.to_owned()),
            ("v".into(), env!("CARGO_PKG_VERSION").into()),
            ("name".into(), name.to_owned()),
            ("api".into(), flag(api)),
            ("lan".into(), flag(lan)),
        ]
        .into_iter()
        // Its iroh NodeId while reach from anywhere is on (crate::reach).
        .chain(node.map(|n| ("node".to_owned(), n.to_owned())))
        .collect(),
        addrs: Vec::new(),
    }
}

/// The host name's label: `ddm-` and the id's first 12 hex digits (unique, and nothing of the
/// computer's).
fn host_label(id: &str) -> String {
    let hex: String = id
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    format!("ddm-{hex}")
}

/// The other DDMs in `found` (not `own`), each with a 64-hex `ca` and an id; their addresses
/// ranked (`rank`).
pub(crate) fn nearby(found: Vec<mdm_mdns::Found>, own: &str) -> Vec<Nearby> {
    let mut out: Vec<Nearby> = Vec::new();
    for f in found {
        let (Some(id), Some(ca)) = (f.get("id"), f.get("ca")) else {
            continue;
        };
        let ca = ca.to_ascii_lowercase();
        if id.is_empty()
            || id.eq_ignore_ascii_case(own)
            || ca.len() != 64
            || !ca.bytes().all(|b| b.is_ascii_hexdigit())
            || f.port == 0
        {
            continue;
        }
        let mut addrs: Vec<SocketAddr> = f
            .addrs
            .iter()
            .filter(|a| crate::addrs::is_local_network(**a) || a.is_loopback())
            .map(|a| SocketAddr::new(*a, f.port))
            .collect();
        addrs.sort_by_key(|a| rank(a.ip(), f.from));
        if addrs.is_empty() {
            continue;
        }
        let name = crate::devices::clean_name(f.get("name").unwrap_or(&f.instance));
        // One DDM heard twice (an old name kept in a cache): the first one stays.
        if out.iter().any(|n| n.id.eq_ignore_ascii_case(id)) {
            continue;
        }
        out.push(Nearby {
            id: id.to_ascii_lowercase(),
            ca,
            name: if name.is_empty() { "?".into() } else { name },
            version: f.get("v").unwrap_or_default().chars().take(32).collect(),
            api: f.get("api") == Some("1"),
            lan: f.get("lan") == Some("1"),
            node: f
                .get("node")
                .filter(|n| n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase),
            addrs,
        });
    }
    out
}

/// An address's rank: the one the answer came from (that network reaches it) first, then as
/// [`crate::addrs::rank`] (a home network before IPv6, a cable after them).
fn rank(ip: IpAddr, from: Option<IpAddr>) -> (bool, u8) {
    (Some(ip) != from, crate::addrs::rank(ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str, ca: &str, addrs: &[&str]) -> mdm_mdns::Found {
        mdm_mdns::Found {
            instance: "WORK-PC".into(),
            host: "ddm-x.local.".into(),
            port: 8463,
            txt: vec![
                ("id".into(), id.into()),
                ("ca".into(), ca.into()),
                ("v".into(), "2.1.0".into()),
                ("name".into(), "WORK-PC".into()),
                ("api".into(), "0".into()),
                ("lan".into(), "1".into()),
            ],
            addrs: addrs.iter().map(|a| a.parse().unwrap()).collect(),
            from: Some("192.168.1.20".parse().unwrap()),
        }
    }

    #[test]
    fn other_ddms_are_read_from_their_records() {
        let ca = "AB".repeat(32);
        let list = nearby(
            vec![
                found(
                    "cafe",
                    &ca,
                    &["169.254.3.3", "81.2.3.4", "192.168.1.20", "fd12::20"],
                ),
                found("own", &ca, &["192.168.1.30"]),
                found("short", "abcd", &["192.168.1.40"]),
                found("cafe", &ca, &["192.168.1.21"]),
            ],
            "OWN",
        );
        assert_eq!(list.len(), 1, "{list:?}");
        let n = &list[0];
        assert_eq!(
            (n.id.as_str(), n.ca.as_str()),
            ("cafe", ca.to_ascii_lowercase().as_str())
        );
        assert!(n.lan && !n.api);
        let at = |s: &str| s.parse::<SocketAddr>().unwrap();
        assert_eq!(
            n.addrs,
            vec![
                at("192.168.1.20:8463"),
                at("[fd12::20]:8463"),
                at("169.254.3.3:8463")
            ],
            "the answering network first, a public address never"
        );
    }

    #[test]
    fn the_service_says_who_and_where() {
        let s = service(
            "0123456789ABCDEF0123",
            "LIVING-ROOM-PC",
            "ab",
            8463,
            true,
            false,
            Some("cd"),
        );
        assert_eq!(s.host, "ddm-0123456789ab");
        assert_eq!(s.instance, "LIVING-ROOM-PC");
        let get = |k: &str| s.txt.iter().find(|(x, _)| x == k).unwrap().1.clone();
        assert_eq!(get("id"), "0123456789ABCDEF0123");
        assert_eq!(get("v"), env!("CARGO_PKG_VERSION"));
        assert_eq!((get("api").as_str(), get("lan").as_str()), ("1", "0"));
        assert_eq!(get("node"), "cd");
        assert!(!system_name().is_empty());
    }
}
