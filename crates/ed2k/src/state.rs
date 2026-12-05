//! A download's resume state, beside its part file in DDM's places for them (`.ddm.json`, as the
//! engine's): which bytes are there, which parts were checked, the parts' hashes once a peer gave
//! them. Written whole or not at all; a state of another file (another hash or size) is not taken.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Md4Hash;

const KIND: &str = "ed2k";
const VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub kind: String,
    pub version: u32,
    /// The file's eD2k hash, hex.
    pub hash: String,
    pub size: u64,
    /// Its part file.
    pub part: PathBuf,
    /// The byte ranges in the part file.
    pub done: Vec<(u64, u64)>,
    /// The parts whose hash was checked.
    pub verified: Vec<usize>,
    /// The parts' hashes, hex (empty until a peer or the link gave them).
    #[serde(default)]
    pub hashset: Vec<String>,
}

impl Saved {
    pub fn new(hash: &Md4Hash, size: u64, part: PathBuf) -> Saved {
        Saved {
            kind: KIND.into(),
            version: VERSION,
            hash: hex::encode_upper(hash),
            size,
            part,
            ..Default::default()
        }
    }

    /// The state at `path`, if it is this file's.
    pub fn load(path: &Path, hash: &Md4Hash, size: u64) -> Option<Saved> {
        let bytes = std::fs::read(path).ok()?;
        let s: Saved = serde_json::from_slice(&bytes).ok()?;
        let ours = s.kind == KIND
            && s.version == VERSION
            && s.size == size
            && s.hash.eq_ignore_ascii_case(&hex::encode(hash));
        ours.then_some(s)
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        craft_atomic::atomic_write(path, &json)
    }

    pub fn hashes(&self) -> Option<Vec<Md4Hash>> {
        if self.hashset.is_empty() {
            return None;
        }
        self.hashset
            .iter()
            .map(|h| hex::decode(h).ok()?.try_into().ok())
            .collect()
    }

    pub fn set_hashes(&mut self, hashes: &[Md4Hash]) {
        self.hashset = hashes.iter().map(hex::encode_upper).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_loaded_only_for_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ddm.json");
        let hash = [7u8; 16];
        let mut s = Saved::new(&hash, 1000, dir.path().join("a.ddm.part"));
        s.done = vec![(0, 10), (20, 30)];
        s.verified = vec![0];
        s.set_hashes(&[[1; 16], [2; 16]]);
        s.write(&path).unwrap();
        let back = Saved::load(&path, &hash, 1000).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.hashes().unwrap(), vec![[1; 16], [2; 16]]);
        assert!(Saved::load(&path, &[8; 16], 1000).is_none(), "another file");
        assert!(Saved::load(&path, &hash, 999).is_none(), "another size");
        std::fs::write(&path, b"{\"version\":3}").unwrap();
        assert!(
            Saved::load(&path, &hash, 1000).is_none(),
            "not an eD2k state"
        );
    }
}
