//! LAN Boost's side in the app (the service is crates/lan): started on the remote control's
//! listener, on or off as Options → Remote says, the download list handed over as what may be
//! offered (finished files and downloads under way, nothing else), and the finder each download's
//! search asks.

use crate::model::{Item, Status};
use crate::settings::Settings;

/// LAN Boost on `remote`'s listener, applied as `settings` say. None without a data folder or
/// a remote control.
pub fn start(
    rt: &tokio::runtime::Handle,
    remote: Option<&mdm_remote::Remote>,
    settings: &Settings,
) -> Option<mdm_lan::Lan> {
    let dir = mdm_ipc::data_dir()?.join("lan");
    let lan = mdm_lan::Lan::new(rt.clone(), dir, remote?.clone(), key_store());
    apply(&lan, settings);
    Some(lan)
}

/// LAN Boost on or off as `settings` say, after the listener's own changes
/// ([`crate::remote::LISTENERS`]).
pub fn apply(lan: &mdm_lan::Lan, settings: &Settings) {
    let (lan, config) = (lan.clone(), config(settings));
    crate::remote::LISTENERS.add(move || lan.apply(config));
}

/// The pairs' keys in the system's keychain, beside the app's sign-ins (crate::secrets): None
/// for a portable copy, or where no keychain answers now (the keys stay in `peers.json`, in the
/// owner-only data folder, as the sign-ins do then).
fn key_store() -> Option<std::sync::Arc<dyn mdm_lan::peers::KeyStore>> {
    use crate::secrets::Store;
    let (service, _) = crate::secrets::lan_entry("probe")?;
    crate::secrets::System.probe(&service).ok()?;
    Some(std::sync::Arc::new(Keychain))
}

/// LAN Boost's keys in the system's keychain.
struct Keychain;

impl mdm_lan::peers::KeyStore for Keychain {
    fn get(&self, id: &str) -> Option<Vec<u8>> {
        use crate::secrets::Store;
        let (service, account) = crate::secrets::lan_entry(id)?;
        let hexed = crate::secrets::System.read(&service, &account).ok()??;
        hex::decode(hexed).ok()
    }

    /// Written, then read back the same: only then is the file's copy dropped.
    fn put(&self, id: &str, key: &[u8]) -> bool {
        use crate::secrets::Store;
        let Some((service, account)) = crate::secrets::lan_entry(id) else {
            return false;
        };
        // The entry's label in the system's own keychain window (not translated: the
        // keychain keeps it).
        let label = "Dannex Download Manager: LAN Boost pairing";
        crate::secrets::System
            .write(&service, &account, label, &hex::encode(key))
            .is_ok()
            && self.get(id).as_deref() == Some(key)
    }

    fn delete(&self, id: &str) {
        use crate::secrets::Store;
        if let Some((service, account)) = crate::secrets::lan_entry(id) {
            let _ = crate::secrets::System.delete(&service, &account);
        }
    }
}

/// On or off, the name the other DDMs show, and how they are found: on the local network, or
/// not at all when the remote control listens on this computer only (Options → Remote → Listen
/// on), where nothing else can reach it either.
pub fn config(settings: &Settings) -> mdm_lan::Config {
    let listen = settings.remote_listen.trim();
    let loopback = listen
        .trim_matches(['[', ']'])
        .parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback());
    mdm_lan::Config {
        on: settings.lan_boost,
        name: computer_name(),
        discovery: match test_discovery() {
            Some(d) => d,
            None if loopback => mdm_lan::Discovery::Off,
            None => mdm_lan::Discovery::Broadcast,
        },
    }
}

/// Tests and screenshots: `MDM_LAN_DISCOVERY=127.0.0.1:41001>127.0.0.1:41002` has two copies
/// of DDM on this computer find each other there (from the first address, to the others).
fn test_discovery() -> Option<mdm_lan::Discovery> {
    let v = std::env::var("MDM_LAN_DISCOVERY").ok()?;
    let (bind, to) = v.split_once('>')?;
    let bind: std::net::SocketAddr = bind.trim().parse().ok()?;
    let to: Vec<std::net::SocketAddr> = to
        .split(',')
        .filter_map(|a| a.trim().parse().ok())
        .collect();
    (bind.ip().is_loopback() && to.iter().all(|a| a.ip().is_loopback()))
        .then_some(mdm_lan::Discovery::Fixed { bind, to })
}

/// The name of this computer's adapter a device at `ip` is reached over ("Wi-Fi", "Ethernet"),
/// the interfaces looked up at most every few seconds (Options draws it at every frame).
pub fn adapter_of(ip: std::net::IpAddr) -> Option<String> {
    use std::time::{Duration, Instant};
    type Seen = Option<(Instant, Vec<mdm_mdns::net::Iface>)>;
    static SEEN: std::sync::Mutex<Seen> = std::sync::Mutex::new(None);
    let mut seen = SEEN.lock().unwrap();
    if seen
        .as_ref()
        .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(5))
    {
        *seen = Some((Instant::now(), mdm_mdns::net::interfaces()));
    }
    let list = &seen.as_ref()?.1;
    list.iter()
        .find(|i| i.holds(ip) || i.on_link(ip))
        .map(|i| i.name.clone())
}

/// This computer's name as people know it (the other DDMs show it): Windows' computer name, the
/// host name elsewhere (`MDM_LAN_NAME` instead, for tests and screenshots).
pub fn computer_name() -> String {
    let name = std::env::var("MDM_LAN_NAME")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .unwrap_or_default();
    let name = mdm_remote::devices::clean_name(name.trim());
    if name.is_empty() {
        "Dannex Download Manager".to_owned()
    } else {
        name
    }
}

/// What the download list offers the paired DDMs: its finished files (still there, their
/// SHA-256 once read) and the downloads under way (their running download says which parts
/// they hold). Files only: not torrents, videos, galleries or a debrid service's folders.
pub fn catalog(items: &[Item]) -> Vec<mdm_lan::Entry> {
    items
        .iter()
        .filter(|i| {
            i.torrent.is_none() && i.video.is_none() && i.gallery.is_none() && i.remote.is_none()
        })
        .filter(|i| i.listed() && !i.missing)
        .filter_map(|i| {
            let size = i.size.filter(|s| *s > 0 && !i.size_approx)?;
            let complete = i.status == Status::Complete;
            if !complete && i.live.is_none() {
                return None;
            }
            let path = i
                .snap
                .as_ref()
                .and_then(|s| s.file.clone())
                .filter(|_| !complete)
                .unwrap_or_else(|| i.dest.clone());
            Some(mdm_lan::Entry {
                path,
                url: i.url.clone(),
                size,
                complete,
                sha256: i
                    .safety
                    .as_ref()
                    .and_then(|f| f.sha256.clone())
                    .filter(|_| complete),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listen_on_this_computer_only_finds_no_one() {
        let mut s = Settings {
            lan_boost: true,
            ..Settings::default()
        };
        assert_eq!(config(&s).discovery, mdm_lan::Discovery::Broadcast);
        assert!(config(&s).on);
        s.remote_listen = "127.0.0.1".into();
        assert_eq!(config(&s).discovery, mdm_lan::Discovery::Off);
        assert!(!computer_name().is_empty());
    }
}
