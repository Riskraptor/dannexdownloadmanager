//! The list a stream's pieces came from, kept in their folder (`list.json`) with the keys they
//! were locked with: a download that goes on later (a stop, DDM restarted, the network back)
//! continues from the pieces on disk with the very stream it had, asking neither the page nor the
//! playlist again, until the stream's addresses are dead. The request headers (cookies above
//! all) are never written: whoever goes on gives them again, as for the engine's resume state.

use super::*;

/// The list's file in the pieces' folder.
const LIST: &str = "list.json";
const VERSION: u32 = 1;

/// What `list.json` holds.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    pub version: u32,
    /// Where the list was read from (a media playlist), when it came from one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Url>,
    pub pieces: Vec<Piece>,
    /// The keys asked so far, by their address: hex.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<(Url, String)>,
}

impl Saved {
    /// The keys as the run keeps them.
    pub(super) fn keys(&self) -> HashMap<Url, Result<[u8; 16], String>> {
        self.keys
            .iter()
            .filter_map(|(u, k)| {
                let bytes = hex::decode(k).ok()?;
                let key: [u8; 16] = bytes.try_into().ok()?;
                Some((u.clone(), Ok(key)))
            })
            .collect()
    }
}

/// The list saved in `dir` (a stream's pieces' folder), if one is there and readable.
pub fn saved_in(dir: &Path) -> Option<Saved> {
    let text = std::fs::read(dir.join(LIST)).ok()?;
    let s: Saved = serde_json::from_slice(&text).ok()?;
    (s.version == VERSION && !s.pieces.is_empty()).then_some(s)
}

/// The list saved for the stream whose file is `path` ([`folder`]).
pub fn saved_for(path: &Path) -> Option<Saved> {
    saved_in(&folder(path))
}

/// Keeps `pieces` (from `source`) and the keys asked so far in `dir`, atomically. A failure is
/// only a list not kept: the pieces still come.
pub(super) fn save(
    dir: &Path,
    source: Option<&Url>,
    pieces: &[Piece],
    keys: &HashMap<Url, Result<[u8; 16], String>>,
) {
    let mut keys: Vec<(Url, String)> = keys
        .iter()
        .filter_map(|(u, k)| k.as_ref().ok().map(|k| (u.clone(), hex::encode(k))))
        .collect();
    keys.sort();
    let s = Saved {
        version: VERSION,
        source: source.cloned(),
        pieces: pieces.to_vec(),
        keys,
    };
    let Ok(text) = serde_json::to_vec(&s) else {
        return;
    };
    let _ = craft_atomic::atomic_write(&dir.join(LIST), &text);
}

/// Keeps `pieces` (from `source`) as a stream's list in `dir`, with no keys yet: the list a stream
/// read before it began (DASH's), taken by its first run as any kept one.
pub fn save_list(dir: &Path, source: Option<&Url>, pieces: &[Piece]) {
    save(dir, source, pieces, &HashMap::new());
}
