//! Answers and pictures kept on this computer, so a film's page opens at once and TMDB is asked
//! little. TMDB allows six months at most: nothing is given out, or left on the disk, past five.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

const DAY: u64 = 24 * 60 * 60;

/// An answer younger than this isn't asked again; an older one is shown while it is.
pub const FRESH: Duration = Duration::from_secs(7 * DAY);

/// Past this it is gone.
const MOST: Duration = Duration::from_secs(150 * DAY);

/// The folder they are in, as it was made new: what another handle kept before the last
/// [`Kept::forget`] isn't given out any more, not even while its files are still being removed.
#[derive(Clone, Debug)]
pub struct Kept {
    folder: PathBuf,
    times: Arc<Times>,
    time: u64,
}

/// How often all was forgotten, and how often the files went for it.
#[derive(Debug, Default)]
struct Times {
    forgotten: AtomicU64,
    removed: Mutex<u64>,
}

impl Kept {
    pub fn at(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            times: Arc::default(),
            time: 0,
        }
    }

    /// Whether `other` keeps its answers in the same folder.
    pub fn same_folder(&self, other: &Kept) -> bool {
        self.folder == other.folder
    }

    /// All that was kept is forgotten, at once and without touching the disk: the handle to go on
    /// with. The files go with [`Kept::settle`], or before the next answer is looked for or kept.
    #[must_use]
    pub fn forget(&self) -> Self {
        Self {
            time: self.times.forgotten.fetch_add(1, Ordering::AcqRel) + 1,
            ..self.clone()
        }
    }

    /// The files of what was forgotten are removed, if they weren't yet; nothing else is removed
    /// or written while the guard lives.
    fn settled(&self) -> std::io::Result<MutexGuard<'_, u64>> {
        let mut removed = self
            .times
            .removed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let forgotten = self.times.forgotten.load(Ordering::Acquire);
        if *removed < forgotten {
            match std::fs::remove_dir_all(&self.folder) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => *removed = forgotten,
            }
        }
        Ok(removed)
    }

    /// The files of what was forgotten are removed (Options: forget what was looked up).
    pub fn settle(&self) -> std::io::Result<()> {
        self.settled().map(drop)
    }

    /// Whether all was forgotten since this handle was given.
    fn stale(&self) -> bool {
        self.times.forgotten.load(Ordering::Acquire) != self.time
    }

    fn file(&self, name: &str) -> PathBuf {
        let mut hex = String::with_capacity(40);
        for b in &Sha256::digest(name.as_bytes())[..20] {
            hex.push_str(&format!("{b:02x}"));
        }
        self.folder.join(hex)
    }

    /// What was kept as `name`, and its age.
    pub fn get(&self, name: &str) -> Option<(Vec<u8>, Duration)> {
        if self.stale() {
            return None;
        }
        self.settle().ok()?;
        let file = self.file(name);
        let written = std::fs::metadata(&file).ok()?.modified().ok()?;
        // A clock set back since: as old as can be, not new for ever.
        let age = SystemTime::now().duration_since(written).unwrap_or(FRESH);
        if age > MOST {
            let _ = std::fs::remove_file(&file);
            return None;
        }
        Some((std::fs::read(&file).ok()?, age))
    }

    /// Keeps `bytes` as `name` (whole or not at all; not when all was forgotten since it was
    /// asked).
    pub fn put(&self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        let _alone = self.settled()?;
        if self.stale() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.folder)?;
        let file = self.file(name);
        let part = file.with_extension("part");
        std::fs::File::create(&part)?.write_all(bytes)?;
        std::fs::rename(&part, &file).inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
    }

    /// What is too old goes, then the oldest until `most` bytes are left.
    pub fn tidy(&self, most: u64) {
        let now = SystemTime::now();
        let mut all: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        for e in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() {
                continue;
            }
            let at = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let cut_off = e.path().extension().is_some_and(|x| x == "part");
            let age = now.duration_since(at).unwrap_or_default();
            if age > MOST || (cut_off && age > Duration::from_secs(DAY)) {
                let _ = std::fs::remove_file(e.path());
            } else {
                all.push((at, m.len(), e.path()));
            }
        }
        all.sort();
        let mut left: u64 = all.iter().map(|(_, n, _)| n).sum();
        for (_, n, path) in all {
            if left <= most {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                left -= n;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aged(kept: &Kept, name: &str, days: u64) {
        let f = std::fs::File::options()
            .write(true)
            .open(kept.file(name))
            .unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(days * DAY))
            .unwrap();
    }

    #[test]
    fn kept_for_five_months_and_no_longer() {
        let dir = tempfile::tempdir().unwrap();
        let k = Kept::at(&dir.path().join("films"));
        assert!(k.get("a").is_none());
        k.put("a", b"one").unwrap();
        k.put("a", b"two").unwrap();
        let (bytes, age) = k.get("a").unwrap();
        assert_eq!(bytes, b"two");
        assert!(age < FRESH);
        aged(&k, "a", 30);
        assert!(k.get("a").unwrap().1 > FRESH, "shown, and asked again");
        aged(&k, "a", 151);
        assert!(k.get("a").is_none());
        assert!(!k.file("a").exists(), "off the disk too");
    }

    #[test]
    fn tidied_by_age_then_by_size() {
        let dir = tempfile::tempdir().unwrap();
        let k = Kept::at(dir.path());
        for (name, days) in [("old", 200), ("a", 20), ("b", 10), ("c", 1)] {
            k.put(name, &[0; 100]).unwrap();
            aged(&k, name, days);
        }
        k.tidy(1000);
        assert!(!k.file("old").exists());
        assert!(k.file("a").exists());
        k.tidy(200);
        assert!(!k.file("a").exists(), "the oldest first");
        assert!(k.file("b").exists() && k.file("c").exists());
    }

    /// Forgotten is forgotten at once: the files' removal comes after, and an answer still on its
    /// way isn't kept.
    #[test]
    fn what_was_forgotten_is_never_given_again() {
        let dir = tempfile::tempdir().unwrap();
        let old = Kept::at(&dir.path().join("films"));
        old.put("a", b"one").unwrap();
        let new = old.forget();
        assert!(old.file("a").exists(), "the disk isn't touched yet");
        assert!(old.get("a").is_none());
        assert!(new.get("a").is_none());
        assert!(!new.file("a").exists());
        old.put("a", b"late").unwrap();
        assert!(!new.file("a").exists(), "an answer to an old question");
        new.put("a", b"two").unwrap();
        new.settle().unwrap();
        assert_eq!(new.get("a").unwrap().0, b"two", "only once");
        // With nothing kept, forgetting is no fault either.
        let newer = new.forget().forget();
        newer.settle().unwrap();
        newer.settle().unwrap();
        assert!(new.get("a").is_none() && newer.get("a").is_none());
        assert!(newer.same_folder(&old));
    }
}
