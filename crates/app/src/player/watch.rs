//! Watch now (Add torrent's button): a torrent watched without saving it. It downloads into a
//! hidden temporary folder beside the usual one (`<Torrents folder>/.ddm-watch/<hash>`: the same
//! drive, so saving it is only a rename) and plays at once. When the player closes it waits there
//! for the next time, and clears itself away ([`super::cache`]), unless the person chose Save (in
//! the player, its row's menu, the progress window): then it becomes a normal download in the
//! usual folder.
//!
//! These torrents are written down (`player/watching.json`), so a DDM closed or crashed
//! meanwhile finds them at its next start.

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
    /// Save was chosen.
    #[serde(default)]
    pub kept: bool,
    /// Its name in the list.
    #[serde(default)]
    pub title: String,
    /// The film of the Movies page it is (TMDB's number), when it was watched from there.
    #[serde(default)]
    pub film: Option<u64>,
    /// When its player closed last (Unix seconds); 0: it plays, or DDM closed while it did.
    #[serde(default)]
    pub left: i64,
    /// What it took on the disk then.
    #[serde(default)]
    pub size: u64,
    #[serde(flatten)]
    pub how: Left,
}

/// How a torrent was left when its player closed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    /// All of it was watched.
    #[serde(default)]
    pub seen: bool,
    /// The file it goes on with (None: nothing of it was really watched).
    #[serde(default)]
    pub on: Option<String>,
    /// How much of that file was watched.
    #[serde(default)]
    pub percent: u8,
}

impl Left {
    /// Something of it was watched.
    pub fn begun(&self) -> bool {
        self.seen || self.on.is_some()
    }
}

/// The list as last read or written (None: not read yet).
static LIST: Mutex<Option<Vec<Watched>>> = Mutex::new(None);

/// The temporary folder for torrent `hash` beside `usual`.
pub fn folder_for(usual: &Path, hash: &str) -> PathBuf {
    usual.join(FOLDER).join(hash.to_ascii_lowercase())
}

/// Whether `folder` is one of [`folder_for`]'s: a hash inside the hidden folder, named whole.
fn ours(folder: &Path) -> bool {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let plain = |c| {
        !matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    };
    folder.is_absolute()
        && folder.components().all(plain)
        && name(folder).is_some_and(|n| n.len() == 40 && n.bytes().all(|b| b.is_ascii_hexdigit()))
        && folder.parent().and_then(name).is_some_and(|n| n == FOLDER)
}

fn file() -> Option<PathBuf> {
    super::memory::folder().map(|d| d.join("watching.json"))
}

fn read() -> Vec<Watched> {
    file()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Looks at the list, changing nothing (asked for every row of the window's list).
fn look<T>(at: impl FnOnce(&[Watched]) -> T) -> T {
    let mut list = LIST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    at(list.get_or_insert_with(read))
}

fn with<T>(change: impl FnOnce(&mut Vec<Watched>) -> T) -> T {
    let mut list = LIST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let list = list.get_or_insert_with(read);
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

/// `w` is watched now.
pub fn add(mut w: Watched) {
    w.hash = w.hash.to_ascii_lowercase();
    with(|l| {
        l.retain(|x| x.hash != w.hash);
        l.push(w);
    });
}

/// `hash`'s player closed `now`, `size` bytes of it being on the disk.
pub fn left(hash: &str, how: Left, size: u64, now: i64) {
    let hash = hash.to_ascii_lowercase();
    with(|l| {
        if let Some(w) = l.iter_mut().find(|w| w.hash == hash) {
            (w.how, w.size, w.left) = (how, size, now);
        }
    });
}

/// `hash` plays (again): it isn't left any more.
pub fn plays(hash: &str) {
    let of = |w: &Watched| w.left != 0 && w.hash.eq_ignore_ascii_case(hash);
    if look(|l| l.iter().any(of)) {
        with(|l| l.iter_mut().filter(|w| of(w)).for_each(|w| w.left = 0));
    }
}

/// Save was chosen for `hash`, in `folder` (None: the usual one): false when it isn't watched
/// (or was kept already).
pub fn keep(hash: &str, folder: Option<PathBuf>) -> bool {
    let hash = hash.to_ascii_lowercase();
    with(|l| match l.iter_mut().find(|w| w.hash == hash) {
        Some(w) if !w.kept => {
            w.kept = true;
            if let Some(f) = folder {
                w.usual = f;
            }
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
    look(|l| l.iter().find(|w| w.hash == hash).cloned())
}

/// Whether `hash` is watched without saving (Save not chosen yet): its windows offer Save.
pub fn unsaved(hash: &str) -> bool {
    look(|l| {
        l.iter()
            .any(|w| !w.kept && w.hash.eq_ignore_ascii_case(hash))
    })
}

/// Every torrent written down.
pub fn all() -> Vec<Watched> {
    look(<[Watched]>::to_vec)
}

/// The list's word for one that isn't saved, in its Status column (None: it is saved, or was
/// never watched). `plays`: its player is open.
pub fn status(hash: &str, plays: bool) -> Option<String> {
    let (seen, percent) = look(|l| {
        l.iter()
            .find(|w| !w.kept && w.hash.eq_ignore_ascii_case(hash))
            .map(|w| (w.how.seen, w.how.percent))
    })?;
    Some(if plays {
        // i18n: a download's status: a torrent watched without saving plays in the Dannex Player now
        crate::i18n::t("Watching").to_owned()
    } else if seen {
        // i18n: a download's status: a torrent watched without saving was watched to its end
        crate::i18n::t("Watched").to_owned()
    } else if percent > 0 {
        let percent = crate::i18n::percent(f64::from(percent) / 100.0, 0);
        crate::i18n::fmt(
            // i18n: a download's status: how much of a film watched without saving was seen; {percent} is e.g. "42%"
            crate::i18n::t("Watched {percent}"),
            &[("percent", &percent)],
        )
    } else {
        // i18n: a download's status: a torrent opened with Watch now, and not saved
        crate::i18n::t("Not saved").to_owned()
    })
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

/// Move a kept torrent's file or folder `from` to `to` (nothing is there yet): renamed on one
/// drive, copied to another and then removed. What was copied goes again when it can't all be
/// (a full drive), and `from` stays whole. Waits: never on the window's thread.
pub fn move_to(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // A file still held a moment (the player closing).
    let mut renamed = std::fs::rename(from, to);
    for _ in 0..20 {
        match &renamed {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => break,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(150)),
        }
        renamed = std::fs::rename(from, to);
    }
    match renamed {
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {}
        other => return other,
    }
    if let Err(e) = copy_all(from, to) {
        let _ = if to.is_dir() {
            std::fs::remove_dir_all(to)
        } else {
            std::fs::remove_file(to)
        };
        return Err(e);
    }
    // All of it is there: one that can't be removed goes with the temporary folder.
    let _ = if from.is_dir() {
        std::fs::remove_dir_all(from)
    } else {
        std::fs::remove_file(from)
    };
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        copy_all(&e.path(), &to.join(e.file_name()))?;
    }
    Ok(())
}

/// Remove a watched torrent's temporary folder and, once empty, the hidden folder holding it. A
/// file still held (the player closing) is tried again for a few seconds. For a thread other than
/// the window's.
///
/// Only a folder Watch now made ([`folder_for`]) goes: the list naming it is a file on the disk,
/// and whatever it came to say, nothing else is ever removed.
pub fn remove_folder(folder: &Path) {
    if !ours(folder) {
        tracing::warn!(
            "player: {} isn't Watch now's folder: left alone",
            folder.display()
        );
        return;
    }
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
    fn only_watch_nows_own_folders_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let hash = "08ada5a7a6183aae1e09d831df6748d566095a10";
        let mine = folder_for(dir.path(), hash);
        let film = dir.path().join("My film").join("film.mkv");
        for f in [&mine.join("film.mkv"), &film] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b"x").unwrap();
        }
        // Whatever the list on the disk came to say.
        for wrong in [
            dir.path().to_owned(),
            dir.path().join("My film"),
            dir.path().join(FOLDER),
            mine.join("..").join("..").join("My film"),
            PathBuf::new(),
            PathBuf::from(FOLDER).join(hash),
        ] {
            remove_folder(&wrong);
        }
        assert!(film.is_file() && mine.join("film.mkv").is_file());
        remove_folder(&mine);
        assert!(film.is_file() && !mine.exists() && !dir.path().join(FOLDER).exists());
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
    fn a_kept_torrent_moves_whole() {
        let dir = tempfile::tempdir().unwrap();
        let from = folder_for(dir.path(), "aa").join("Show");
        std::fs::create_dir_all(from.join("Subs")).unwrap();
        std::fs::write(from.join("e1.mkv"), b"film").unwrap();
        std::fs::write(from.join("Subs").join("e1.srt"), b"words").unwrap();
        // As to another drive.
        let copied = dir.path().join("Other").join("Show");
        std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
        copy_all(&from, &copied).unwrap();
        assert_eq!(
            std::fs::read(copied.join("Subs").join("e1.srt")).unwrap(),
            b"words"
        );
        // A folder chosen that isn't there yet is made.
        let to = dir.path().join("Films").join("New").join("Show");
        move_to(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(std::fs::read(to.join("e1.mkv")).unwrap(), b"film");
    }

    #[test]
    fn the_folder_goes_and_the_hidden_one_once_empty() {
        let dir = tempfile::tempdir().unwrap();
        let a = folder_for(dir.path(), "08ada5a7a6183aae1e09d831df6748d566095a10");
        let b = folder_for(dir.path(), "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c");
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
