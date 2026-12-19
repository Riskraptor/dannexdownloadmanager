//! This copy among those Windows lists as installed: the same person may have DDM twice, once for
//! themselves and once for everyone on the computer (a second setup answered the other way). An
//! update replaces the copy that asked for it, never the other, and the list names the version
//! that runs.

use std::path::{Path, PathBuf};

/// An entry of DDM's in Windows' list of installed apps (made there only).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Installed for everyone who uses this computer.
    pub everyone: bool,
    pub dir: PathBuf,
    pub version: String,
}

/// The same folder as Windows compares them: in any case, either slash, with or without the last.
fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let p = p.to_string_lossy().replace('/', "\\").to_lowercase();
        p.trim_end_matches('\\').to_owned()
    };
    norm(a) == norm(b)
}

/// The setup's switch for the copy in `dir`: for this user, or for everyone, as its entry has it.
/// Without an entry (its key removed by a cleaner), by whether this user can change the folder.
pub fn setup_mode(dir: &Path, entries: &[Entry], writable: impl FnOnce() -> bool) -> &'static str {
    let mine = match entries.iter().find(|e| same_dir(&e.dir, dir)) {
        Some(e) => !e.everyone,
        None => writable(),
    };
    if mine { "/CURRENTUSER" } else { "/ALLUSERS" }
}

/// Whether the list names another version than `running` for the copy in `dir`, in an entry of
/// this user's (everyone's is the administrator's to write): the setup that put this version in
/// was ended before its last steps (the power gone, the computer switched off).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn outdated(dir: &Path, entries: &[Entry], running: &str) -> bool {
    entries
        .iter()
        .any(|e| !e.everyone && same_dir(&e.dir, dir) && e.version != running)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(everyone: bool, dir: &str, version: &str) -> Entry {
        Entry {
            everyone,
            dir: dir.into(),
            version: version.into(),
        }
    }

    const MINE: &str = r"C:\Users\Zoë K\AppData\Local\Programs\Dannex Download Manager";
    const EVERYONES: &str = r"C:\Program Files\Dannex Download Manager";

    /// With DDM installed twice, the setup is told which copy asked for the update.
    #[test]
    fn an_update_goes_to_the_copy_that_asked() {
        let both = [
            entry(false, &format!(r"{MINE}\"), "0.6.5"),
            entry(true, &format!(r"{EVERYONES}\"), "2.4.5"),
        ];
        let never = || -> bool { panic!("the entry says it") };
        assert_eq!(setup_mode(Path::new(MINE), &both, never), "/CURRENTUSER");
        assert_eq!(setup_mode(Path::new(EVERYONES), &both, never), "/ALLUSERS");
        // As another program spelled it.
        let spelled = MINE.to_lowercase().replace('\\', "/");
        assert_eq!(
            setup_mode(Path::new(&spelled), &both, never),
            "/CURRENTUSER"
        );
        // No entry of this copy's: by who can change its folder.
        let moved = Path::new(r"D:\Apps\DDM");
        assert_eq!(setup_mode(moved, &both, || true), "/CURRENTUSER");
        assert_eq!(setup_mode(moved, &[], || false), "/ALLUSERS");
    }

    /// The list is put right for this user's own copy only, and only when it is wrong.
    #[test]
    fn the_list_names_the_version_that_runs() {
        let mine = Path::new(MINE);
        assert!(outdated(mine, &[entry(false, MINE, "0.6.5")], "2.5.0"));
        assert!(outdated(mine, &[entry(false, MINE, "")], "2.5.0"));
        assert!(!outdated(mine, &[entry(false, MINE, "2.5.0")], "2.5.0"));
        // Another copy's entry, and everyone's, are not this copy's to write.
        assert!(!outdated(
            mine,
            &[entry(false, r"D:\DDM", "2.4.0")],
            "2.5.0"
        ));
        let everyones = [entry(true, EVERYONES, "2.4.0")];
        assert!(!outdated(Path::new(EVERYONES), &everyones, "2.5.0"));
        assert!(!outdated(mine, &[], "2.5.0"));
    }
}
