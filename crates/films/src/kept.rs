//! Answers and pictures kept on this computer, so a film's page opens at once and TMDB is asked
//! little. TMDB allows six months at most: nothing is given out, or left on the disk, past five.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

const DAY: u64 = 24 * 60 * 60;

/// An answer younger than this isn't asked again; an older one is shown while it is.
pub const FRESH: Duration = Duration::from_secs(7 * DAY);

/// Past this it is gone.
const MOST: Duration = Duration::from_secs(150 * DAY);

/// The folder they are in.
#[derive(Clone, Debug)]
pub struct Kept {
    folder: PathBuf,
}

impl Kept {
    pub fn at(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
        }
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

    /// Keeps `bytes` as `name` (whole or not at all).
    pub fn put(&self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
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

    /// Everything goes (Options: forget what was looked up).
    pub fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_dir_all(&self.folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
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
        k.clear().unwrap();
        k.clear().unwrap();
        assert!(k.get("c").is_none());
    }
}
