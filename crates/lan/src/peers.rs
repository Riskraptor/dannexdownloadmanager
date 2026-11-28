//! This DDM's own id and the DDMs paired with it (`lan/me.json`, `lan/peers.json` in the data
//! folder, readable by the user only). Each pair has a key of its own that both keep (the
//! requests' tokens and the announcements' tags come from it) and each side keeps the other's
//! certificate authority, the only one its connections to that DDM trust. The keys live in the
//! system's keychain (a [`KeyStore`] the app gives); only where there is none (a portable copy,
//! no keychain answering) are they in `peers.json`.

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

/// Where the pairs' keys are kept instead of `peers.json` (the system's keychain).
pub trait KeyStore: Send + Sync {
    /// The key kept for paired DDM `id`.
    fn get(&self, id: &str) -> Option<Vec<u8>>;
    /// Keep it; false when it couldn't be (it stays in `peers.json` then).
    fn put(&self, id: &str, key: &[u8]) -> bool;
    fn delete(&self, id: &str);
}

/// A DDM paired with this one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    /// Its computer's name, as it gave it.
    pub name: String,
    /// The pair's key, hex (in memory; written only where no key store kept it).
    #[serde(default)]
    key: String,
    /// The key is in the key store, not in the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    kept: bool,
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
            kept: false,
            ca: base64::engine::general_purpose::STANDARD.encode(ca),
            added: now,
            seen: now,
            addr: None,
        }
    }

    pub fn key(&self) -> Vec<u8> {
        hex::decode(&self.key).unwrap_or_default()
    }

    /// Its key is at hand (a pair's keys are 32 bytes).
    pub fn keyed(&self) -> bool {
        self.key().len() == 32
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
    keys: Option<std::sync::Arc<dyn KeyStore>>,
    /// When the last-seen times and addresses were last written (they change often).
    saved: i64,
}

impl Peers {
    /// The list kept at `path` (None: in memory only, tests), its keys in `keys`. A key still
    /// in the file moves into the key store; one the store can't give back now (a locked
    /// keyring) leaves its DDM unpaired until it can.
    pub fn load(path: Option<PathBuf>, keys: Option<std::sync::Arc<dyn KeyStore>>) -> Peers {
        let mut list: Vec<Peer> = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut moved = false;
        for p in &mut list {
            match (&keys, p.kept) {
                (Some(k), true) => p.key = k.get(&p.id).map(hex::encode).unwrap_or_default(),
                (Some(k), false) if !p.key.is_empty() => {
                    p.kept = k.put(&p.id, &p.key());
                    moved |= p.kept;
                }
                _ => {}
            }
        }
        let mut peers = Peers {
            path,
            list,
            keys,
            saved: mdm_remote::devices::now(),
        };
        if moved {
            peers.save();
        }
        peers
    }

    fn save(&mut self) {
        self.saved = mdm_remote::devices::now();
        let written: Vec<Peer> = self
            .list
            .iter()
            .map(|p| Peer {
                key: if p.kept { String::new() } else { p.key.clone() },
                ..p.clone()
            })
            .collect();
        if let (Some(p), Ok(bytes)) = (&self.path, serde_json::to_vec_pretty(&written)) {
            let _ = mdm_ipc::private_write(p, &bytes);
        }
    }

    /// The paired DDMs whose key is at hand: everything keyed (tokens, announcements' tags) uses
    /// these only. One whose key the keychain can't give now (locked) isn't among them: a tag
    /// under an empty key would be anyone's to make, and would tell that the pair exists.
    pub fn list(&self) -> Vec<Peer> {
        self.list.iter().filter(|p| p.keyed()).cloned().collect()
    }

    /// All the paired DDMs, as Options lists them (those without their key too).
    pub fn all(&self) -> Vec<Peer> {
        self.list.clone()
    }

    /// Paired DDM `id`, its key at hand.
    pub fn get(&self, id: &str) -> Option<&Peer> {
        self.list.iter().find(|p| p.id == id && p.keyed())
    }

    /// `peer` paired (again: the one with its id is replaced), its key into the key store.
    pub fn add(&mut self, mut peer: Peer) {
        self.list.retain(|p| p.id != peer.id);
        if let Some(k) = &self.keys {
            peer.kept = k.put(&peer.id, &peer.key());
        }
        self.list.push(peer);
        self.save();
    }

    /// Unpaired: refused from its next request on; its key deleted.
    pub fn remove(&mut self, id: &str) {
        self.list.retain(|p| p.id != id);
        if let Some(k) = &self.keys {
            k.delete(id);
        }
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
        // No key store (a portable copy): the key stays in the file.
        let mut peers = Peers::load(Some(path.clone()), None);
        peers.add(Peer::new("ab", "LIVING-ROOM\u{7}-PC", &[1; 32], b"ca"));
        let back = Peers::load(Some(path.clone()), None);
        let p = back.get("ab").unwrap();
        assert_eq!(p.name, "LIVING-ROOM-PC", "no control characters");
        assert_eq!(p.key(), vec![1; 32]);
        assert_eq!(p.ca(), b"ca");
        let addr: SocketAddr = "192.168.1.5:8463".parse().unwrap();
        peers.heard("ab", Some(addr));
        assert_eq!(
            Peers::load(Some(path.clone()), None)
                .get("ab")
                .unwrap()
                .addr,
            Some(addr)
        );
        peers.remove("ab");
        assert!(Peers::load(Some(path), None).get("ab").is_none());
    }

    /// A key store in memory.
    #[derive(Default)]
    struct Memory(std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>);

    impl KeyStore for Memory {
        fn get(&self, id: &str) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(id).cloned()
        }
        fn put(&self, id: &str, key: &[u8]) -> bool {
            self.0.lock().unwrap().insert(id.into(), key.to_vec());
            true
        }
        fn delete(&self, id: &str) {
            self.0.lock().unwrap().remove(id);
        }
    }

    /// With a key store, the pair's key is never in `peers.json`: one written there before moves
    /// into the store at the next start; removing the DDM deletes it from the store.
    #[test]
    fn keys_live_in_the_key_store_not_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let store = std::sync::Arc::new(Memory::default());
        let keys: std::sync::Arc<dyn KeyStore> = store.clone();
        let key = [0xabu8; 32];
        let mut peers = Peers::load(Some(path.clone()), Some(keys.clone()));
        peers.add(Peer::new("cd", "PC", &key, b"ca"));
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(!file.contains(&hex::encode(key)), "{file}");
        assert_eq!(store.get("cd"), Some(key.to_vec()));
        let back = Peers::load(Some(path.clone()), Some(keys.clone()));
        assert_eq!(back.get("cd").unwrap().key(), key.to_vec());
        // A key left in the file by an earlier version moves.
        std::fs::write(
            &path,
            serde_json::to_vec(&vec![Peer::new("ef", "PC2", &[7; 32], b"ca")]).unwrap(),
        )
        .unwrap();
        let moved = Peers::load(Some(path.clone()), Some(keys.clone()));
        assert_eq!(moved.get("ef").unwrap().key(), vec![7; 32]);
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains(&hex::encode([7u8; 32]))
        );
        let mut moved = moved;
        moved.remove("ef");
        assert_eq!(store.get("ef"), None);
    }

    /// Finding: a keychain that can't give a key now (locked) left the DDM with an empty key, and
    /// discovery tagged announcements under it (anyone could make those, and they told the pair
    /// exists). Such a DDM is still listed in Options, and used for nothing keyed.
    #[test]
    fn a_key_the_keychain_cant_give_is_never_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("peers.json");
        let store = std::sync::Arc::new(Memory::default());
        let mut peers = Peers::load(Some(path.clone()), Some(store.clone()));
        peers.add(Peer::new("cd", "PC", &[9; 32], b"ca"));
        peers.add(Peer::new("ef", "PC2", &[8; 32], b"ca"));
        // Locked: "cd"'s key isn't given at the next start.
        store.delete("cd");
        let back = Peers::load(Some(path), Some(store));
        let ids = |l: Vec<Peer>| l.into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(back.all()), vec!["cd", "ef"]);
        assert_eq!(ids(back.list()), vec!["ef"]);
        assert!(back.get("cd").is_none());
        // And a tag is never made or matched under an empty key.
        let keys = vec![Vec::new(), vec![8; 32]];
        let nonce = [1; 8];
        let empty = crate::discovery::packet::tag(&[], &nonce, 8463, 7);
        let found = crate::discovery::packet::tagged_for(&nonce, 8463, 7, &[empty], &keys);
        assert!(found.is_empty(), "{found:?}");
    }
}
