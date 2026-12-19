//! The pieces a finished torrent had, kept when it leaves the session (beside what is kept of its
//! unticked files, `parking`): ticking one more of its files, or sharing it again, then goes on
//! from them instead of reading and checking all of it once more. They count only while its
//! files are as they were: each one's length and time written are kept with them.

use super::*;

/// The file they are kept in, in the torrent's folder of kept parts.
const PIECES: &str = "pieces";

/// A file as it was: its length, and when it was last written (None: it wasn't there).
type Stamp = Option<(u64, u64, u32)>;

/// A torrent's files, its piece length, and the pieces it has (one bit each, the first in the
/// highest place, as librqbit writes them).
pub(crate) struct Had {
    pub(crate) files: Vec<FileEntry>,
    piece: u64,
    map: Vec<u8>,
}

impl Had {
    pub(crate) fn of(torrent: &[u8], map: Vec<u8>) -> Option<Had> {
        let files = files_from_bytes(torrent).ok()?;
        let piece = librqbit::torrent_from_bytes(torrent)
            .ok()
            .map(|t| u64::from(t.info.data.piece_length))
            .filter(|p| *p > 0)?;
        Some(Had { files, piece, map })
    }

    fn has(&self, piece: u64) -> bool {
        self.map
            .get((piece / 8) as usize)
            .is_some_and(|b| b & (0x80 >> (piece % 8)) != 0)
    }

    /// How much of each file is there.
    pub(crate) fn bytes(&self) -> Vec<u64> {
        let mut at = 0;
        self.files
            .iter()
            .map(|f| {
                let (from, to) = (at, at + f.size);
                at = to;
                if f.size == 0 {
                    return 0;
                }
                (from / self.piece..=(to - 1) / self.piece)
                    .filter(|p| self.has(*p))
                    .map(|p| to.min((p + 1) * self.piece) - from.max(p * self.piece))
                    .sum()
            })
            .collect()
    }
}

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let written = m.modified().ok()?;
    let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((m.len(), since.as_secs(), since.subsec_nanos()))
}

fn stamps(files: &[FileEntry], folder: &Path) -> Vec<Stamp> {
    files.iter().map(|f| stamp(&folder.join(&f.path))).collect()
}

/// Keep in `dir` the pieces (`map`) of the torrent whose files are in `folder`.
pub(crate) fn keep(dir: &Path, torrent: &[u8], folder: &Path, map: &[u8]) -> std::io::Result<()> {
    let files = files_from_bytes(torrent).map_err(std::io::Error::other)?;
    let mut out = serde_json::to_vec(&stamps(&files, folder))?;
    out.push(b'\n');
    out.extend_from_slice(map);
    std::fs::create_dir_all(dir)?;
    super::saved::replace_file(&dir.join(PIECES), &dir.join("pieces.ddm-tmp"), &out)
}

/// The pieces kept in `dir`, and each file as it was then.
fn read(dir: &Path) -> Option<(Vec<Stamp>, Vec<u8>)> {
    let kept = std::fs::read(dir.join(PIECES)).ok()?;
    let end = kept.iter().position(|b| *b == b'\n')?;
    let stamps = serde_json::from_slice(&kept[..end]).ok()?;
    Some((stamps, kept[end + 1..].to_vec()))
}

/// Forget the pieces kept in `dir`.
pub(crate) fn forget(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(PIECES));
}

/// The pieces kept in `dir`, if every file that holds one is in `folder` as it was. Not kept any
/// longer either way: the session has them from now on, or looks for itself.
pub(crate) fn take(dir: &Path, torrent: &[u8], folder: &Path) -> Option<Vec<u8>> {
    let (was, map) = read(dir)?;
    forget(dir);
    let had = Had::of(torrent, map)?;
    let now = stamps(&had.files, folder);
    let same = had.files.len() == was.len()
        && had
            .bytes()
            .iter()
            .zip(was.iter().zip(&now))
            .all(|(bytes, (was, now))| *bytes == 0 || was == now);
    same.then_some(had.map)
}

/// How much of each of a torrent's files is there, by the pieces saved for it in the session's
/// data (`state`: `Config::state_dir`): for one that isn't in a running session. A file's length
/// on disk doesn't say it: its whole place is made before its data comes. None: nothing is saved.
pub fn file_progress(state: &Path, hash: &str, torrent: &[u8]) -> Option<Vec<u64>> {
    let hash = hash.to_ascii_lowercase();
    let map = std::fs::read(state.join("session").join(format!("{hash}.bitv")))
        .ok()
        .or_else(|| Some(read(&state.join(parking::PARTS).join(&hash))?.1))?;
    Some(Had::of(torrent, map)?.bytes())
}
