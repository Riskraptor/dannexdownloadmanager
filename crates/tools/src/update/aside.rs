//! What an update set aside in the program's folder, by a list of its own: a portable copy's
//! folder holds its owner's files too, and an `.old` of theirs isn't DDM's to remove.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// The files [`super::swap_in`] set aside, a line each, as paths in the program's folder.
pub(super) const LIST: &str = ".ddm-set-aside";

/// The programs releases before this list had set aside beside themselves (2.4.5 and earlier):
/// removed once without it. Their other leftovers stay: nothing tells them from a person's.
const PROGRAMS: [&str; 4] = [
    "dannexdownloadmanager",
    "dannexdownloadmanager-nmhost",
    "dannexdownloadmanager-cli",
    "dannexdownloadmanager-mcp",
];

/// Note in `dir` that `file`, in it, is being set aside.
pub(super) fn note(dir: &Path, file: &Path) {
    let Ok(rel) = file.strip_prefix(dir) else {
        return;
    };
    let line = rel.to_string_lossy().replace('\\', "/");
    let noted = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(LIST))
        .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    if let Err(e) = noted {
        // It stays then: better than what isn't DDM's going.
        tracing::warn!("update: {line} won't be removed later: {e}");
    }
}

/// A line of the list as a file in `dir`: one inside it, with a name [`super::aside_name`] gives.
fn listed(dir: &Path, line: &str) -> Option<PathBuf> {
    let rel = Path::new(line.trim());
    let inside = rel.components().all(|c| matches!(c, Component::Normal(_)));
    (inside && rel.extension().is_some_and(|e| e == "old")).then(|| dir.join(rel))
}

/// Remove the files set aside in `dir`; those still held by a running program stay on the list
/// for the next time.
pub(super) fn remove(dir: &Path) {
    let list = dir.join(LIST);
    let Ok(lines) = std::fs::read_to_string(&list) else {
        for name in PROGRAMS {
            let _ = std::fs::remove_file(dir.join(format!("{name}.exe.old")));
            let _ = std::fs::remove_file(dir.join(format!("{name}.old")));
        }
        return;
    };
    let left: String = lines
        .lines()
        .filter(|line| {
            listed(dir, line).is_some_and(|file| {
                matches!(std::fs::remove_file(&file), Err(e) if e.kind() != std::io::ErrorKind::NotFound)
            })
        })
        .map(|line| format!("{line}\n"))
        .collect();
    let _ = if left.is_empty() {
        std::fs::remove_file(&list)
    } else {
        std::fs::write(&list, left)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_listed_is_removed() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("app");
        std::fs::create_dir_all(dir.join("extension")).unwrap();
        std::fs::create_dir_all(dir.join("backup.old")).unwrap();
        let mine = [
            "notes.txt.old",
            "extension/mine.old",
            "backup.old/letter.txt",
        ];
        for f in mine {
            std::fs::write(dir.join(f), "mine").unwrap();
        }
        std::fs::write(root.path().join("outside.old"), "mine").unwrap();
        let theirs = ["dannexdownloadmanager.exe.old", "extension/look.js.1.old"];
        for f in theirs {
            std::fs::write(dir.join(f), "old").unwrap();
            note(&dir, &dir.join(f));
        }
        // Lines no update writes.
        let list = dir.join(LIST);
        let more = std::fs::read_to_string(&list).unwrap() + "../outside.old\nnotes.txt\n\n";
        std::fs::write(&list, more).unwrap();
        std::fs::write(dir.join("notes.txt"), "mine").unwrap();
        remove(&dir);
        for f in theirs {
            assert!(!dir.join(f).exists(), "{f}");
        }
        for f in mine.iter().chain(&["notes.txt", "../outside.old"]) {
            assert!(dir.join(f).exists(), "{f}");
        }
        assert!(!list.exists());
        // Before there was a list: the programs' own, nothing else.
        std::fs::write(dir.join("dannexdownloadmanager-cli.exe.old"), "old").unwrap();
        remove(&dir);
        assert!(!dir.join("dannexdownloadmanager-cli.exe.old").exists());
        assert!(dir.join("notes.txt.old").exists());
    }
}
