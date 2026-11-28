//! Watch now (Add torrent's button): a torrent watched without saving it. It downloads into a
//! hidden temporary folder beside the usual one (`<Torrents folder>/.ddm-watch/<hash>`: the same
//! drive, so keeping it is only a rename), plays at once, and goes with its files when the player
//! closes, unless the person chose Keep it (the progress window's button, or K in the player):
//! then it becomes a normal download in the usual folder.
//!
//! The torrents being watched are written down (`player/watching.json`), so a DDM closed or
//! crashed meanwhile cleans up at its next start: what wasn't kept goes, what was is moved.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The hidden folder's name inside the usual one.
pub const FOLDER: &str = ".ddm-watch";

/// A torrent watched without saving.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watched {
    pub hash: String,
    /// Its temporary folder (`<usual>/.ddm-watch/<hash>`): its files are inside.
    pub folder: PathBuf,
    /// Where it goes when kept: the usual folder.
    pub usual: PathBuf,
    /// Keep it was chosen.
    #[serde(default)]
    pub kept: bool,
}

/// The list as last read or written (None: not read yet).
static LIST: Mutex<Option<Vec<Watched>>> = Mutex::new(None);

/// The temporary folder for torrent `hash` beside `usual`.
pub fn folder_for(usual: &Path, hash: &str) -> PathBuf {
    usual.join(FOLDER).join(hash.to_ascii_lowercase())
}

fn file() -> Option<PathBuf> {
    super::memory::folder().map(|d| d.join("watching.json"))
}

fn with<T>(change: impl FnOnce(&mut Vec<Watched>) -> T) -> T {
    let mut list = LIST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let list = list.get_or_insert_with(|| {
        file()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    });
    let before = list.clone();
    let out = change(list);
    if *list != before
        && let Some(f) = file()
    {
        let written = f
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                let json = serde_json::to_vec_pretty(&*list).map_err(std::io::Error::other)?;
                craft_atomic::atomic_write(&f, &json)
            });
        if let Err(e) = written {
            tracing::warn!("player: the torrents watched couldn't be written down: {e}");
        }
    }
    out
}

/// Torrent `hash` is watched now, in `folder`; kept, it goes to `usual`.
pub fn add(hash: &str, folder: PathBuf, usual: PathBuf) {
    let hash = hash.to_ascii_lowercase();
    with(|l| {
        l.retain(|w| w.hash != hash);
        l.push(Watched {
            hash,
            folder,
            usual,
            kept: false,
        });
    });
}

/// Keep it was chosen for `hash`: false when it isn't watched (or was kept already).
pub fn keep(hash: &str) -> bool {
    let hash = hash.to_ascii_lowercase();
    with(|l| match l.iter_mut().find(|w| w.hash == hash) {
        Some(w) if !w.kept => {
            w.kept = true;
            true
        }
        _ => false,
    })
}

/// `hash` is done with (removed, or moved to its usual folder).
pub fn forget(hash: &str) {
    let hash = hash.to_ascii_lowercase();
    with(|l| l.retain(|w| w.hash != hash));
}

/// `hash`'s entry, if it is watched.
pub fn get(hash: &str) -> Option<Watched> {
    let hash = hash.to_ascii_lowercase();
    with(|l| l.iter().find(|w| w.hash == hash).cloned())
}

/// Whether `hash` is watched without saving (Keep it not chosen yet): the progress window
/// offers Keep it.
pub fn unsaved(hash: &str) -> bool {
    get(hash).is_some_and(|w| !w.kept)
}

/// Every torrent written down (DDM's start cleans them up).
pub fn all() -> Vec<Watched> {
    with(|l| l.clone())
}

/// Where a kept torrent's file or folder `entry` (its name inside the temporary folder) goes in
/// `usual`: its own name, or the next free numbered one ("Movie (1).mkv"). Reads the disk.
pub fn kept_place(usual: &Path, entry: &str) -> PathBuf {
    let at = usual.join(entry);
    if !at.exists() {
        return at;
    }
    let (stem, ext) = match entry.rfind('.') {
        Some(i) if i > 0 && !usual.join(entry).is_dir() => (&entry[..i], &entry[i..]),
        _ => (entry, ""),
    };
    (1..)
        .map(|n| usual.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(at)
}

/// Remove a watched torrent's temporary folder and, once empty, the hidden folder holding it. A
/// file still held (the player closing) is tried again for a few seconds. For a thread other than
/// the window's.
pub fn remove_folder(folder: &Path) {
    for _ in 0..30 {
        match std::fs::remove_dir_all(folder) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    if let Some(parent) = folder.parent()
        && parent.file_name().is_some_and(|n| n == FOLDER)
    {
        // Only when empty: another torrent may be watched from it.
        let _ = std::fs::remove_dir(parent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_temporary_folder_is_hidden_beside_the_usual_one() {
        let usual = Path::new("D:/Downloads/Torrents");
        assert_eq!(
            folder_for(usual, "ABCDEF"),
            usual.join(".ddm-watch").join("abcdef")
        );
    }

    #[test]
    fn a_kept_torrent_takes_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            kept_place(dir.path(), "Movie.mkv"),
            dir.path().join("Movie.mkv")
        );
        std::fs::write(dir.path().join("Movie.mkv"), b"x").unwrap();
        assert_eq!(
            kept_place(dir.path(), "Movie.mkv"),
            dir.path().join("Movie (1).mkv")
        );
        std::fs::create_dir(dir.path().join("Show.S01")).unwrap();
        assert_eq!(
            kept_place(dir.path(), "Show.S01"),
            dir.path().join("Show.S01 (1)")
        );
    }

    #[test]
    fn the_folder_goes_and_the_hidden_one_once_empty() {
        let dir = tempfile::tempdir().unwrap();
        let a = folder_for(dir.path(), "aa");
        let b = folder_for(dir.path(), "bb");
        for f in [&a, &b] {
            std::fs::create_dir_all(f.join("Show")).unwrap();
            std::fs::write(f.join("Show").join("e1.mkv"), b"x").unwrap();
        }
        remove_folder(&a);
        assert!(!a.exists());
        assert!(dir.path().join(FOLDER).exists(), "b is still watched");
        remove_folder(&b);
        assert!(!dir.path().join(FOLDER).exists());
        remove_folder(&b);
    }
}
