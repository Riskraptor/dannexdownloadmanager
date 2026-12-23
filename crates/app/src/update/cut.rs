//! An update cut off half-way: the power went, or the computer was switched off, while the new
//! files were going in. The swap itself is all or nothing as long as DDM lives to undo it
//! (`mdm_tools::update::swap_in`); a note left in the folder while it runs lets the next start
//! undo it instead. The program goes in last, so until then the old one is what starts, and it
//! puts its own files back.

use std::io::Write;
use std::path::{Path, PathBuf};

use mdm_tools::update as tools;

/// The note, in the program's folder while the new files go in.
const NOTE: &str = ".ddm-update-swap.json";

/// More names than one file is ever set aside under.
const ASIDES: u32 = 100;

/// A swap as it begins.
#[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Note {
    /// The files going in, in order (the program last), each with whether the folder has it.
    files: Vec<(PathBuf, bool)>,
    /// Those an earlier update had set aside already: not this one's to put back.
    earlier: Vec<PathBuf>,
}

/// `file` set aside under its `n`th name (`mdm_tools::update::aside_name`).
fn aside(file: &Path, n: u32) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    file.with_file_name(match n {
        0 => format!("{name}.old"),
        n => format!("{name}.{n}.old"),
    })
}

/// The names `file` (inside `dir`) is set aside under now, inside `dir` too.
fn asides(dir: &Path, file: &Path) -> Vec<PathBuf> {
    (0..ASIDES)
        .map(|n| aside(file, n))
        .filter(|a| dir.join(a).symlink_metadata().is_ok())
        .collect()
}

/// Put folder `new`'s files into `dir`, all or nothing, the program `exe` last, `keep` left as it
/// is (`mdm_tools::update::swap_in`), so that a start after a power cut can undo it.
pub(super) fn swap(
    new: &Path,
    dir: &Path,
    keep: &[&str],
    exe: &str,
) -> Result<(), mdm_tools::Error> {
    let files = tools::plan(new, keep, &[exe])?;
    // A new file's bytes are on the disk before it takes an old one's place.
    for f in &files {
        flush(&new.join(f));
    }
    let note = Note {
        earlier: files.iter().flat_map(|f| asides(dir, f)).collect(),
        files: files
            .into_iter()
            .map(|f| {
                let there = dir.join(&f).symlink_metadata().is_ok();
                (f, there)
            })
            .collect(),
    };
    write(dir, &note)?;
    let swapped = tools::swap_in(new, dir, keep, &[exe]);
    // A folder left with old and new files (what was undone didn't all go back) is tried again
    // at the next start.
    if !matches!(swapped, Err(mdm_tools::Error::Broken(_))) {
        let _ = std::fs::remove_file(dir.join(NOTE));
    }
    swapped
}

fn write(dir: &Path, note: &Note) -> std::io::Result<()> {
    let json = serde_json::to_vec(note)?;
    let mut f = std::fs::File::create(dir.join(NOTE))?;
    f.write_all(&json)?;
    f.sync_all()
}

/// `file`'s bytes on the disk, as far as the system lets.
pub(super) fn flush(file: &Path) {
    let synced = std::fs::OpenOptions::new()
        .write(true)
        .open(file)
        .and_then(|f| f.sync_all());
    if let Err(e) = synced {
        tracing::debug!("update: {} not flushed: {e}", file.display());
    }
}

/// At start: an update of `dir` that was cut off half-way is undone, each old file back in its
/// place. Returns whether what updates set aside can go (false: an old file couldn't be put back
/// yet; the next start tries again).
pub(super) fn put_back(dir: &Path) -> bool {
    let at = dir.join(NOTE);
    let Ok(json) = std::fs::read(&at) else {
        return true;
    };
    // Unreadable: the power went as it was written, before any file moved.
    let note: Note = serde_json::from_slice(&json).unwrap_or_default();
    let ours = |f: &Path| {
        asides(dir, f)
            .into_iter()
            .find(|a| !note.earlier.contains(a))
    };
    let whole = match note.files.last() {
        // The program, last of all, is in: the update was done but for its tidying up.
        Some((exe, true)) => ours(exe).is_some() && dir.join(exe).is_file(),
        Some((exe, false)) => dir.join(exe).is_file(),
        None => true,
    };
    let mut held = None;
    if !whole {
        tracing::warn!("update: it was cut off half-way; the old files go back");
        for (file, there) in note.files.iter().rev() {
            let to = dir.join(file);
            let ok = match ours(file) {
                Some(old) => back(dir, &dir.join(old), &to),
                // Never set aside: still the old one, or one the old version hadn't.
                None => {
                    if !there {
                        let _ = std::fs::remove_file(&to);
                    }
                    Ok(())
                }
            };
            if let Err(e) = ok {
                tracing::warn!("update: {} can't go back yet: {e}", to.display());
                held = Some(to);
            }
        }
    }
    if held.is_none() {
        let _ = std::fs::remove_file(&at);
    }
    held.is_none()
}

/// `old` back as `to`, in `dir`. The new file there may run already (the browsers' helper): renamed aside,
/// which Windows allows, and removed with the rest at a later start.
fn back(dir: &Path, old: &Path, to: &Path) -> std::io::Result<()> {
    let there = to.symlink_metadata().is_ok();
    let moved = there.then(|| tools::set_aside(dir, to));
    if let Some(aside) = &moved {
        tools::retry_io(|| std::fs::rename(to, aside), tools::RETRY)?;
    }
    tools::retry_io(|| std::fs::rename(old, to), tools::RETRY).inspect_err(|_| {
        if let Some(aside) = &moved {
            let _ = std::fs::rename(aside, to);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "ddm.exe";

    /// A folder of DDM's as `version` has it, among them a file only the new one has.
    fn copy(dir: &Path, version: &str) {
        std::fs::create_dir_all(dir.join("extension")).unwrap();
        for f in ["extension/manifest.json", "helper.exe", EXE] {
            std::fs::write(dir.join(f), version).unwrap();
        }
        if version == "new" {
            std::fs::write(dir.join("extension/added.js"), version).unwrap();
        }
    }

    fn read(dir: &Path, f: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(f)).ok()
    }

    /// The state a power cut leaves: the note written, `steps` renames made (two a file: the old
    /// one aside, the new one in).
    fn cut_after(steps: usize, new: &Path, dir: &Path) {
        let files = tools::plan(new, &["data"], &[EXE]).unwrap();
        let note = Note {
            earlier: files.iter().flat_map(|f| asides(dir, f)).collect(),
            files: files
                .iter()
                .map(|f| (f.clone(), dir.join(f).exists()))
                .collect(),
        };
        write(dir, &note).unwrap();
        let mut moves = Vec::new();
        for f in &files {
            let to = dir.join(f);
            if to.exists() {
                moves.push((to.clone(), tools::set_aside(dir, &to)));
            }
            moves.push((new.join(f), to));
        }
        for (from, to) in moves.into_iter().take(steps) {
            std::fs::rename(from, to).unwrap();
        }
    }

    /// Wherever the power goes, the next start finds the old version whole or the new one whole,
    /// never some of each; an aside left by an earlier update is not taken for the old file.
    #[test]
    fn an_update_cut_off_anywhere_is_put_back() {
        // Four files, the three the old version has moved in two steps.
        const STEPS: usize = 7;
        for steps in 0..=STEPS {
            let root = tempfile::tempdir().unwrap();
            let (new, dir) = (root.path().join("new"), root.path().join("app é x"));
            copy(&new, "new");
            copy(&dir, "old");
            std::fs::create_dir_all(dir.join("data")).unwrap();
            std::fs::write(dir.join("data/downloads.json"), "mine").unwrap();
            let older = tools::set_aside(&dir, &dir.join("helper.exe"));
            std::fs::write(older, "older").unwrap();
            cut_after(steps, &new, &dir);
            if !dir.join(EXE).exists() {
                // Between the program's two renames nothing can start; the moment is not seen.
                assert_eq!(steps, STEPS - 1);
                continue;
            }
            assert!(put_back(&dir), "after {steps} steps");
            tools::remove_old(&dir);
            let want = if steps == STEPS { "new" } else { "old" };
            for f in ["extension/manifest.json", "helper.exe", EXE] {
                assert_eq!(read(&dir, f).as_deref(), Some(want), "{f} after {steps}");
            }
            let added = read(&dir, "extension/added.js");
            assert_eq!(added.is_some(), steps == STEPS, "after {steps} steps");
            assert_eq!(read(&dir, "data/downloads.json").as_deref(), Some("mine"));
            let left: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".old") || n == NOTE)
                .collect();
            assert!(left.is_empty(), "{left:?} after {steps} steps");
        }
    }

    /// A swap that ends leaves no note, whole or undone.
    #[test]
    fn a_swap_that_ends_leaves_no_note() {
        let root = tempfile::tempdir().unwrap();
        let (new, dir) = (root.path().join("new"), root.path().join("app"));
        copy(&new, "new");
        copy(&dir, "old");
        swap(&new, &dir, &[], EXE).unwrap();
        assert_eq!(read(&dir, EXE).as_deref(), Some("new"));
        assert!(!dir.join(NOTE).exists());
        assert!(put_back(&dir), "nothing to put back");
        assert_eq!(read(&dir, EXE).as_deref(), Some("new"));
        // A note the power cut short: nothing had moved yet.
        std::fs::write(dir.join(NOTE), "{\"files\":[[\"hel").unwrap();
        assert!(put_back(&dir));
        assert!(!dir.join(NOTE).exists());
        assert_eq!(read(&dir, "helper.exe").as_deref(), Some("new"));
    }
}
