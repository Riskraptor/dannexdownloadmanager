//! A torrent's files deleted from the disk with it (Delete with its files), by what DDM keeps of
//! it: a finished one has left the session, and no session may be running.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::parking::{self, PARTS};
use crate::{TorrentError, files_from_bytes};

/// Tries at a file another part of DDM, or a virus scanner, still has open for a moment.
const TRIES: u32 = 8;
const BETWEEN: Duration = Duration::from_millis(150);

/// Deletes the files of the torrent `torrent` (its .torrent) from `folder` (`Meta::folder_in`):
/// the chosen ones (`files`; None: all), and of the others those DDM made (an earlier choice's
/// download), never a file of that name somebody else put there. The folders inside left empty go
/// too, and the torrent's own (several files); one file's folder is the person's and stays.
/// `state_dir`: `Config::state_dir`. Returns the files that couldn't go, and why. Blocks; the
/// torrent must be out of the session.
pub fn delete_files(
    state_dir: &Path,
    torrent: &[u8],
    folder: &Path,
    files: Option<&[usize]>,
) -> Result<Vec<(PathBuf, std::io::Error)>, TorrentError> {
    let all = files_from_bytes(torrent)?;
    let hash = librqbit::torrent_from_bytes(torrent)
        .map_err(|_| TorrentError::NotATorrent)?
        .info_hash
        .as_string();
    let made = parking::read_made(&state_dir.join(PARTS).join(&hash));
    let chosen: Option<std::collections::HashSet<usize>> =
        files.map(|f| f.iter().copied().collect());
    let mut left = Vec::new();
    for (i, f) in all.iter().enumerate() {
        let ours = chosen.as_ref().is_none_or(|c| c.contains(&i)) || made.contains(&i);
        // Only ever inside its folder.
        let inside = f
            .path
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if f.padding || !ours || !inside {
            continue;
        }
        let path = folder.join(&f.path);
        match remove(&path) {
            Ok(()) => parking::remove_empty_parents(&path, folder),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                parking::remove_empty_parents(&path, folder);
            }
            Err(e) => left.push((path, e)),
        }
    }
    if all.iter().filter(|f| !f.padding).count() > 1 {
        // Only while it is empty: what somebody else put there keeps it.
        let _ = std::fs::remove_dir(folder);
    }
    Ok(left)
}

fn remove(path: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < TRIES => {
                tries += 1;
                std::thread::sleep(BETWEEN);
            }
            res => return res,
        }
    }
}
