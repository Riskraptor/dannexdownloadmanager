//! Where the helpers run: a folder of DDM's own, where they can write. They used to start where
//! DDM was started from, its program's folder or the system's, and a look-up that tries a format
//! with a small file of its own was refused there ("Permission denied").

use super::*;

/// Whether a file can be made in `dir`: tried, as a folder's permissions say little (a protected
/// folder, a full or read-only drive).
fn writable(dir: &Path) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let probe = dir.join(format!(".ddm-try-{}-{n}", std::process::id()));
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if made {
        let _ = std::fs::remove_file(&probe);
    }
    made
}

/// The helpers' folder: `helpers` in DDM's own temporary folder (`own`, when it has one), else the
/// system's temporary folder. None: neither can be written (they then run where DDM does).
pub(super) fn folder_in(own: Option<&Path>, system: &Path) -> Option<PathBuf> {
    let mine = own.map(|d| d.join("helpers"));
    if let Some(dir) = mine
        && std::fs::create_dir_all(&dir).is_ok()
        && writable(&dir)
    {
        return Some(dir);
    }
    writable(system).then(|| system.to_owned())
}

/// [`folder_in`], looked for once for each place DDM's own folder was.
pub(super) fn folder() -> Option<PathBuf> {
    type Found = (Option<PathBuf>, PathBuf);
    static FOUND: Mutex<Option<Found>> = Mutex::new(None);
    let own = mdm_engine::naming::places().own;
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((for_own, dir)) = found.as_ref()
        && *for_own == own
        && dir.is_dir()
    {
        return Some(dir.clone());
    }
    let dir = folder_in(own.as_deref(), &std::env::temp_dir())?;
    *found = Some((own, dir.clone()));
    Some(dir)
}

/// `path` as a full one, against DDM's working folder: a helper runs in another folder, where a
/// relative one would name another file.
pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

/// `cmd` to run in the helpers' folder, unless it was given one, or its program is named by a
/// relative path (which would be looked for there).
pub(super) fn in_its_folder(cmd: &mut Command) {
    let program = Path::new(cmd.get_program());
    let named = program.is_absolute() || program.components().count() == 1;
    if cmd.get_current_dir().is_none()
        && named
        && let Some(dir) = folder()
    {
        cmd.current_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helpers_folder_is_ddm_s_own_when_it_can_be() {
        let dir = tempfile::tempdir().unwrap();
        let (own, system) = (dir.path().join("temp"), dir.path().join("system"));
        std::fs::create_dir(&system).unwrap();
        assert_eq!(
            folder_in(Some(&own), &system),
            Some(own.join("helpers")),
            "made"
        );
        // A file where its folder should be: the system's.
        let taken = dir.path().join("taken");
        std::fs::write(&taken, b"x").unwrap();
        assert_eq!(folder_in(Some(&taken), &system), Some(system.clone()));
        assert_eq!(folder_in(None, &system), Some(system.clone()));
        assert_eq!(folder_in(None, &dir.path().join("none")), None);
        // Nothing is left of the trying.
        assert_eq!(std::fs::read_dir(&system).unwrap().count(), 0);
    }

    #[test]
    fn a_given_folder_and_a_relative_program_stay() {
        let dir = std::env::temp_dir();
        let mut given = Command::new("helper");
        given.current_dir(&dir);
        in_its_folder(&mut given);
        assert_eq!(given.get_current_dir(), Some(dir.as_path()));
        let mut relative = Command::new(Path::new("tools").join("helper"));
        in_its_folder(&mut relative);
        assert_eq!(relative.get_current_dir(), None);
        let mut found = Command::new("helper");
        in_its_folder(&mut found);
        assert!(found.get_current_dir().is_some());
    }
}
