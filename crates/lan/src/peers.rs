//! This DDM's own id and the DDMs paired with it (`lan/me.json`, `lan/peers.json` in the data
//! folder, readable by the user only). Each pair has a key of its own that both keep (the
//! requests' tokens and the announcements' tags come from it) and each side keeps the other's
//! certificate authority, the only one its connections to that DDM trust.

use std::net::SocketAddr;
use std::path::PathBuf;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::keys;

/// This DDM: its id among DDMs, and the secret its files' ids are made with (they never say
/// where a file is).
#[derive(Clone, Serialize, Deserialize)]
pub struct Me {
    pub id: String,
    secret: String,
}

impl Me {
    /// The one kept in `path`, or a new one (kept there when it can be).
    pub fn load(path: Option<PathBuf>) -> Me {
        if let Some(me) = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Me>(&b).ok())
            .filter(|m| m.id.len() == 32 && m.secret.len() == 64)
        {
            return me;
        }
        let me = Me {
            id: hex::encode(keys::random(16)),
            secret: hex::encode(keys::random(32)),
        };
        if let (Some(p), Ok(bytes)) = (path, serde_json::to_vec(&me)) {
            let _ = mdm_ipc::private_write(&p, &bytes);
        }
        me
    }

    /// The id another DDM asks a file of this one's by: the same for the same file while it is
    /// in the list, and nothing of its path.
    pub fn file_id(&self, path: &std::path::Path) -> String {
        let key = hex::decode(&self.secret).unwrap_or_default();
        hex::encode(
            &keys::mac(
                &key,
                &[b"ddm-lan file v1", path.to_string_lossy().as_bytes()],
            )[..16],
        )
    }
}

/// A DDM paired with this one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    /// Its computer's name, as it gave it.
    pub name: String,
    /// The pair's key, hex.
    key: String,
    /// Its certificate authority (DER, base64).
    ca: String,
    /// When it paired and was last heard from, Unix seconds.
    pub added: i64,
    pub seen: i64,
    /// Where it was last reached.
    #[serde(default)]
    pub addr: Option<SocketAddr>,
}

impl Peer {
    pub fn new(id: &str, name: &str, key: &[u8], ca: &[u8]) -> Peer {
        let now = mdm_remote::devices::now();
        Peer {
            id: id.to_owned(),
            name: mdm_remote::devices::clean_name(name),
            key: hex::encode(key),
            ca: base64::engine::general_purpose::STANDARD.encode(ca),
            added: now,
            seen: now,
            addr: None,
        }
    }

    pub fn key(&self) -> Vec<u8> {
        hex::decode(&self.key).unwrap_or_default()
    }

    pub fn ca(&self) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(&self.ca)
            .unwrap_or_default()
    }
}

/// The paired DDMs.
pub struct Peers {
    path: Option<PathBuf>,
    list: Vec<Peer>,
    /// When the last-seen times and addresses were last written (they change often).
    saved: i64,
}

impl Peers {
    /// The list kept at `path` (None: in memory only, tests).
    pub fn load(path: Option<PathBuf>) -> Peers {
        let list = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Peers {
            path,
            list,
            saved: mdm_remote::devices::now(),
        }
    }

    fn save(&mut self) {
        self.saved = mdm_remote::devices::now();
        if let (Some(p), Ok(bytes)) = (&self.path, serde_json::to_vec_pretty(&self.list)) {
            let _ = mdm_ipc::private_write(p, &bytes);
        }
    }

    pub fn list(&self) -> Vec<Peer> {
        self.list.clone()
    }

    pub fn get(&self, id: &str) -> Option<&Peer> {
        self.list.iter().find(|p| p.id == id)
    }

    /// `peer` paired (again: the one with its id is replaced).
    pub fn add(&mut self, peer: Peer) {
        self.list.retain(|p| p.id != peer.id);
        self.list.push(peer);
        self.save();
    }

    /// Unpaired: refused from its next request on.
    pub fn remove(&mut self, id: &str) {
        self.list.retain(|p| p.id != id);
        self.save();
    }

    /// Peer `id` was heard from at `addr` (an announcement, a request): kept, written now and
    /// then.
    pub fn heard(&mut self, id: &str, addr: Option<SocketAddr>) {
        let now = mdm_remote::devices::now();
        let Some(p) = self.list.iter_mut().find(|p| p.id == id) else {
            return;
        };
        let moved = addr.is_some() && p.addr != addr;
        p.seen = now;
        if let Some(a) = addr {
            p.addr = Some(a);
        }
        if moved || now - self.saved > 300 {
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let me = Me::load(Some(dir.path().join("me.json")));
        assert_eq!(me.id, Me::load(Some(dir.path().join("me.json"))).id);
        let f = me.file_id(std::path::Path::new("C:/Downloads/a.iso"));
        assert_eq!(f.len(), 32);
        assert_eq!(f, me.file_id(std::path::Path::new("C:/Downloads/a.iso")));
        assert_ne!(f, me.file_id(std::path::Path::new("C:/Downloads/b.iso")));
        let path = dir.path().join("peers.json");
        let mut peers = Peers::load(Some(path.clone()));
        peers.add(Peer::new("ab", "LIVING-ROOM\u{7}-PC", &[1; 32], b"ca"));
        let back = Peers::load(Some(path.clone()));
        let p = back.get("ab").unwrap();
        assert_eq!(p.name, "LIVING-ROOM-PC", "no control characters");
        assert_eq!(p.key(), vec![1; 32]);
        assert_eq!(p.ca(), b"ca");
        let addr: SocketAddr = "192.168.1.5:8463".parse().unwrap();
        peers.heard("ab", Some(addr));
        assert_eq!(
            Peers::load(Some(path.clone())).get("ab").unwrap().addr,
            Some(addr)
        );
        peers.remove("ab");
        assert!(Peers::load(Some(path)).get("ab").is_none());
    }
}
