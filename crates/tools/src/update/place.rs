//! Putting the new files in place: unpacked beside the old ones first ([`STAGE`], in the same
//! folder: the same disk, so each file goes in by a rename, which can't stop half-way), then
//! swapped in one by one ([`swap_in`]); what an update leaves behind removed at the next start.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::Error;

/// Unpack every file of `zip` into `dest`, keeping its folders (nothing can climb out of it).
pub fn unzip(zip: &Path, dest: &Path) -> Result<(), Error> {
    unzip_until(zip, dest, &|| false)
}

/// [`unzip`], given up between two files once `stop` says so (Update now cancelled while it
/// unpacks): the engine's `Cancelled`, what is unpacked left for the caller to remove.
pub fn unzip_until(zip: &Path, dest: &Path, stop: &dyn Fn() -> bool) -> Result<(), Error> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..archive.len() {
        if stop() {
            return Err(Error::Download(mdm_engine::Error::Cancelled));
        }
        let mut entry = archive
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let out = dest.join(path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::io::copy(&mut entry, &mut std::fs::File::create(&out)?)?;
    }
    Ok(())
}

/// The bytes `zip`'s files take once unpacked (its own count): the room an update needs.
pub fn unpacked_size(zip: &Path) -> Result<u64, Error> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        total = total.saturating_add(entry.size());
    }
    Ok(total)
}

/// The one folder an unpacked release holds (its files are inside it), or `dir` itself.
pub fn single_folder(dir: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    match entries.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => dir.to_owned(),
    }
}

// ---- Putting the new files in place --------------------------------------------------------
//
// A copy's new files are unpacked beside the old ones first ([`STAGE`], in its own folder: the
// same disk, so each file goes in by a rename, which can't stop half-way), then swapped in one by
// one ([`swap_in`]): each old file renamed aside (Windows allows that for a running program), the
// new one renamed into its place. Any step that fails puts back what the swap had done, in the
// reverse order: the folder is never left with some new files and some old ones.

/// The folder an update unpacks its new files into, inside the folder they go to.
pub const STAGE: &str = ".ddm-update-new";
/// The file that tells whether a folder can be changed ([`writable`]).
const PROBE: &str = ".ddm-update-probe";

/// How often, and how far apart, a file operation is tried again while another program holds
/// the file (an antivirus scanning it, a file manager's preview): 3 s in all.
#[derive(Clone, Copy, Debug)]
pub struct Retry {
    pub tries: u32,
    pub wait: Duration,
}

pub const RETRY: Retry = Retry {
    tries: 15,
    wait: Duration::from_millis(200),
};

/// Whether `e` says another program holds the file for now. Windows: shared or locked
/// (ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION), or refused while an antivirus scans it
/// (ERROR_ACCESS_DENIED, which a missing permission gives too: tried again all the same, a few
/// seconds). Linux and macOS: a program running from it (ETXTBSY).
pub fn held(e: &std::io::Error) -> bool {
    match e.raw_os_error() {
        Some(5 | 32 | 33) => cfg!(windows),
        Some(26) => cfg!(unix),
        _ => false,
    }
}

/// `op`, tried again while [`held`] says the file is another program's for now.
pub fn retry_io<T>(mut op: impl FnMut() -> std::io::Result<T>, retry: Retry) -> std::io::Result<T> {
    let mut tried = 1;
    loop {
        match op() {
            Err(e) if held(&e) && tried < retry.tries => {
                tried += 1;
                std::thread::sleep(retry.wait);
            }
            other => return other,
        }
    }
}

/// An error on `path` as an update words it: held by another program, a folder this user
/// may not change, else the disk's own.
pub(super) fn io_error(e: std::io::Error, path: &Path) -> Error {
    let folder = || path.parent().unwrap_or(path).to_owned();
    if e.raw_os_error() == Some(5) && cfg!(windows) {
        // Refused: a folder this user can't change, or (it can) a file another program holds.
        return if writable(&folder()) {
            Error::InUse(path.to_owned())
        } else {
            Error::NoAccess(folder())
        };
    }
    if held(&e) {
        Error::InUse(path.to_owned())
    } else if e.kind() == std::io::ErrorKind::PermissionDenied {
        Error::NoAccess(folder())
    } else {
        Error::Io(e)
    }
}

/// Whether this user can make and remove files in `dir`: a copy in a folder it can't change
/// (Program Files, /opt, a Mac's Applications for another user) is updated another way.
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(PROBE);
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
        .is_ok();
    made && std::fs::remove_file(&probe).is_ok()
}

/// The file operations a swap makes: the real disk's ([`RealDisk`]), or a test's that fails
/// where it is told to.
pub trait Disk {
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    fn remove_file(&self, path: &Path) -> std::io::Result<()>;
}

pub struct RealDisk;

impl Disk for RealDisk {
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::rename(from, to)
    }
    fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::copy(from, to).map(|_| ())
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }
}

/// The files of folder `new` a swap puts in place, as paths inside it: every file, in its
/// folders, except the top-level names in `keep` (a portable copy's `data`); in name order, the
/// top-level files named in `last` (the programs) at the end, so a swap that fails before them
/// never touched them.
pub fn plan(new: &Path, keep: &[&str], last: &[&str]) -> std::io::Result<Vec<PathBuf>> {
    fn walk(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let rel = rel.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &rel, out)?;
            } else {
                out.push(rel);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(new)? {
        let entry = entry?;
        let name = entry.file_name();
        if keep.iter().any(|k| name == *k) {
            continue;
        }
        let rel = PathBuf::from(&name);
        if entry.file_type()?.is_dir() {
            walk(&entry.path(), &rel, &mut files)?;
        } else {
            files.push(rel);
        }
    }
    files.sort();
    let is_last =
        |p: &PathBuf| p.parent() == Some(Path::new("")) && last.iter().any(|l| p == Path::new(l));
    let (programs, rest): (Vec<_>, Vec<_>) = files.into_iter().partition(is_last);
    Ok(rest.into_iter().chain(programs).collect())
}

/// Where a swap sets `file` aside: `<name>.old`, or `<name>.1.old`, `<name>.2.old`… when that is
/// taken (an earlier update's, still held). [`remove_old`] removes them all at the next start, by
/// the list the swap writes (`aside`).
pub fn aside_name(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    (0..)
        .map(|n| {
            if n == 0 {
                file.with_file_name(format!("{name}.old"))
            } else {
                file.with_file_name(format!("{name}.{n}.old"))
            }
        })
        .find(|p| p.symlink_metadata().is_err())
        .expect("a free name")
}

/// Where `file`, in the program's folder `dir`, is being set aside ([`aside_name`]): noted there,
/// for [`remove_old`] to remove it.
pub fn set_aside(dir: &Path, file: &Path) -> PathBuf {
    let aside = aside_name(file);
    super::aside::note(dir, &aside);
    aside
}

/// One step of a swap, as it is undone.
#[derive(Debug)]
enum Step {
    /// A folder the swap made.
    Made(PathBuf),
    /// An old file set aside.
    Aside { file: PathBuf, aside: PathBuf },
    /// A new file put in place (or being put: a copy that failed half-way left part of it).
    Placed(PathBuf),
}

/// Put every file of folder `new` into `target` (the program's folder), keeping `keep` (a
/// portable copy's `data`), the programs named in `last` after everything else. Each old file is
/// set aside ([`aside_name`]; removed at the next start by [`remove_old`]) and the new one moved
/// into its place, each step tried again while another program holds a file. All or nothing:
/// when a step fails, what the swap did is put back and its error returned (a file held by
/// another program: [`Error::InUse`]; a folder this user can't change: [`Error::NoAccess`]);
/// only when that too fails is it [`Error::Broken`].
pub fn swap_in(new: &Path, target: &Path, keep: &[&str], last: &[&str]) -> Result<(), Error> {
    swap_with(&RealDisk, new, target, keep, last, RETRY)
}

/// [`swap_in`] on `disk`, retrying as `retry` says.
pub fn swap_with(
    disk: &dyn Disk,
    new: &Path,
    target: &Path,
    keep: &[&str],
    last: &[&str],
    retry: Retry,
) -> Result<(), Error> {
    let files = plan(new, keep, last)?;
    let mut done: Vec<Step> = Vec::new();
    let mut put = || -> Result<(), Error> {
        for rel in &files {
            let (from, to) = (new.join(rel), target.join(rel));
            if let Some(parent) = to.parent() {
                make_dirs(target, parent, &mut done)?;
            }
            if to.symlink_metadata().is_ok() {
                let aside = set_aside(target, &to);
                retry_io(|| disk.rename(&to, &aside), retry).map_err(|e| io_error(e, &to))?;
                done.push(Step::Aside {
                    file: to.clone(),
                    aside,
                });
            }
            done.push(Step::Placed(to.clone()));
            retry_io(
                || {
                    disk.rename(&from, &to).or_else(|e| {
                        // Another disk (a stage elsewhere): copied.
                        if cross_device(&e) {
                            disk.copy(&from, &to)
                        } else {
                            Err(e)
                        }
                    })
                },
                retry,
            )
            .map_err(|e| io_error(e, &to))?;
        }
        Ok(())
    };
    let before = std::fs::read(target.join(super::aside::LIST)).ok();
    let res = put();
    if let Err(e) = res {
        undo(disk, done, retry)?;
        // Nothing is set aside any more but what was before.
        let list = target.join(super::aside::LIST);
        let _ = match before {
            Some(lines) => std::fs::write(&list, lines),
            None => std::fs::remove_file(&list),
        };
        return Err(e);
    }
    Ok(())
}

/// The folders from `root` down to `dir` that aren't there yet, made (and noted in `done`).
fn make_dirs(root: &Path, dir: &Path, done: &mut Vec<Step>) -> Result<(), Error> {
    let missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|d| *d != root && d.symlink_metadata().is_err())
        .collect();
    for d in missing.into_iter().rev() {
        std::fs::create_dir(d).map_err(|e| io_error(e, d))?;
        done.push(Step::Made(d.to_owned()));
    }
    Ok(())
}

/// Undo a swap's steps, the last first. [`Error::Broken`] names the first file that couldn't be
/// put back (the others are still tried).
fn undo(disk: &dyn Disk, done: Vec<Step>, retry: Retry) -> Result<(), Error> {
    let mut broken = None;
    for step in done.into_iter().rev() {
        let ok = match &step {
            Step::Placed(file) => !matches!(
                retry_io(|| disk.remove_file(file), retry),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound
            ),
            Step::Aside { file, aside } => retry_io(|| disk.rename(aside, file), retry).is_ok(),
            Step::Made(dir) => {
                let _ = std::fs::remove_dir(dir);
                true
            }
        };
        if !ok && broken.is_none() {
            broken = Some(match step {
                Step::Placed(f) | Step::Aside { file: f, .. } | Step::Made(f) => f,
            });
        }
    }
    match broken {
        Some(file) => Err(Error::Broken(file)),
        None => Ok(()),
    }
}

/// A rename across disks (Windows' ERROR_NOT_SAME_DEVICE, EXDEV elsewhere).
fn cross_device(e: &std::io::Error) -> bool {
    match e.raw_os_error() {
        Some(17) => cfg!(windows),
        Some(18) => cfg!(unix),
        _ => false,
    }
}

/// Files an earlier release put in the program's folder under a name a release no longer uses:
/// Firefox's add-on as `mdm-firefox.xpi` (Dannex up to 0.6.5; today's is `ddm-firefox.xpi`), in
/// the zips' `extension` folder and at the top of the Linux tar.gz.
pub const FORMER_FILES: [&str; 2] = ["extension/mdm-firefox.xpi", "mdm-firefox.xpi"];

/// Remove [`FORMER_FILES`] from `dir`, the program's folder, once an update put today's files
/// there ([`swap_in`] adds and replaces, it never removes).
pub fn remove_former(dir: &Path) {
    for f in FORMER_FILES {
        let _ = std::fs::remove_file(dir.join(f));
    }
}

/// Remove what an update left in `dir` (the program's folder) once nothing runs it: the files
/// [`swap_in`] set aside (in its folders too; no other `.old`: a portable copy's folder holds
/// its owner's files as well), a stage an update stopped before finishing ([`STAGE`]) and a probe
/// left by a crash.
pub fn remove_old(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join(STAGE));
    let _ = std::fs::remove_file(dir.join(PROBE));
    super::aside::remove(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_replaced_and_the_old_ones_set_aside_then_removed() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        std::fs::create_dir_all(new.join("extension")).unwrap();
        std::fs::create_dir_all(target.join("data")).unwrap();
        std::fs::write(new.join("mdm.exe"), "new").unwrap();
        std::fs::write(new.join("extension").join("manifest.json"), "new").unwrap();
        std::fs::write(new.join("data"), "must not land").unwrap();
        std::fs::write(target.join("mdm.exe"), "old").unwrap();
        std::fs::write(target.join("data").join("downloads.json"), "mine").unwrap();
        swap_in(&new, &target, &["data"], &["mdm.exe"]).unwrap();
        assert_eq!(
            std::fs::read_to_string(target.join("mdm.exe")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("mdm.exe.old")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("extension").join("manifest.json")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("data").join("downloads.json")).unwrap(),
            "mine"
        );
        // A file of the owner's, beside the programs.
        std::fs::write(target.join("notes.old"), "mine").unwrap();
        remove_old(&target);
        assert!(target.join("notes.old").exists());
        assert!(!target.join("mdm.exe.old").exists());
        assert!(target.join("mdm.exe").exists());
    }

    /// The error a file held by another program gives on this system.
    fn held_error() -> std::io::Error {
        std::io::Error::from_raw_os_error(if cfg!(windows) { 32 } else { 26 })
    }

    /// The real disk, except a rename into `fail_into` (another program holds that file) and,
    /// when given, the rename that would put `fail_undo` back.
    struct Failing {
        fail_into: &'static str,
        fail_undo: Option<&'static str>,
    }

    impl Disk for Failing {
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
            let undoing = name(from).ends_with(".old");
            if !undoing && name(to) == self.fail_into {
                return Err(held_error());
            }
            if undoing && self.fail_undo == Some(name(to).as_str()) {
                return Err(held_error());
            }
            std::fs::rename(from, to)
        }
        fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            std::fs::copy(from, to).map(|_| ())
        }
        fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            std::fs::remove_file(path)
        }
    }

    /// Every file under `dir` with its contents, as paths inside it.
    fn tree(dir: &Path) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut dirs = vec![dir.to_owned()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if p.is_dir() {
                    out.push((format!("{rel}/"), String::new()));
                    dirs.push(p);
                } else {
                    out.push((rel, std::fs::read_to_string(&p).unwrap_or_default()));
                }
            }
        }
        out.sort();
        out
    }

    const NO_WAIT: Retry = Retry {
        tries: 1,
        wait: Duration::ZERO,
    };

    /// A release whose new files go in before the programs: a file held by another program
    /// half-way, and the swap puts back every file it had replaced or added (the new folder
    /// too): the copy is exactly as it was, with no `.old` left.
    #[test]
    fn a_swap_that_fails_half_way_puts_everything_back() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        for (f, text) in [
            ("a.txt", "new a"),
            ("b.txt", "new b"),
            ("ext/added.json", "new"),
            ("c.txt", "new c"),
            ("prog.exe", "new program"),
        ] {
            std::fs::create_dir_all(new.join(f).parent().unwrap()).unwrap();
            std::fs::write(new.join(f), text).unwrap();
        }
        std::fs::create_dir_all(target.join("data")).unwrap();
        for (f, text) in [
            ("a.txt", "old a"),
            ("c.txt", "old c"),
            ("prog.exe", "old program"),
            ("data/downloads.json", "mine"),
        ] {
            std::fs::write(target.join(f), text).unwrap();
        }
        let before = tree(&target);
        let disk = Failing {
            fail_into: "c.txt",
            fail_undo: None,
        };
        let err = swap_with(&disk, &new, &target, &["data"], &["prog.exe"], NO_WAIT);
        assert!(
            matches!(&err, Err(Error::InUse(p)) if p.ends_with("c.txt")),
            "{err:?}"
        );
        assert_eq!(tree(&target), before);
        // The programs go last; held, they too leave the copy as it was.
        let disk = Failing {
            fail_into: "prog.exe",
            fail_undo: None,
        };
        let err = swap_with(&disk, &new, &target, &["data"], &["prog.exe"], NO_WAIT);
        assert!(matches!(err, Err(Error::InUse(_))), "{err:?}");
        assert_eq!(tree(&target), before);
    }

    /// A swap that can't put a file back says so (the release's download fixes the folder);
    /// it still puts back what it can.
    #[test]
    fn a_swap_that_cant_undo_is_broken() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        std::fs::create_dir_all(&new).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        for f in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(new.join(f), "new").unwrap();
            std::fs::write(target.join(f), "old").unwrap();
        }
        let disk = Failing {
            fail_into: "c.txt",
            fail_undo: Some("a.txt"),
        };
        let err = swap_with(&disk, &new, &target, &[], &[], NO_WAIT);
        assert!(
            matches!(&err, Err(Error::Broken(p)) if p.ends_with("a.txt")),
            "{err:?}"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("b.txt")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("c.txt")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("a.txt.old")).unwrap(),
            "old"
        );
    }

    #[test]
    fn the_plan_keeps_data_and_puts_the_programs_last() {
        let root = tempfile::tempdir().unwrap();
        let new = root.path();
        for f in [
            "dannexdownloadmanager.exe",
            "NEW-COPY.txt",
            "extension/manifest.json",
            "data/downloads.json",
            "zz.txt",
            "sub/dannexdownloadmanager.exe",
        ] {
            std::fs::create_dir_all(new.join(f).parent().unwrap()).unwrap();
            std::fs::write(new.join(f), "x").unwrap();
        }
        let files: Vec<String> = plan(new, &["data"], &["dannexdownloadmanager.exe"])
            .unwrap()
            .iter()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(
            files,
            [
                "NEW-COPY.txt",
                "extension/manifest.json",
                "sub/dannexdownloadmanager.exe",
                "zz.txt",
                "dannexdownloadmanager.exe",
            ]
        );
    }

    #[test]
    fn a_file_is_set_aside_under_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("prog.exe");
        assert_eq!(aside_name(&f), dir.path().join("prog.exe.old"));
        std::fs::write(dir.path().join("prog.exe.old"), "").unwrap();
        std::fs::write(dir.path().join("prog.exe.1.old"), "").unwrap();
        for f in ["prog.exe.old", "prog.exe.1.old"] {
            super::super::aside::note(dir.path(), &dir.path().join(f));
        }
        assert_eq!(aside_name(&f), dir.path().join("prog.exe.2.old"));
        // All of them go at the next start, with a stage and a probe left behind.
        std::fs::create_dir_all(dir.path().join(STAGE).join("x")).unwrap();
        std::fs::write(dir.path().join(PROBE), "").unwrap();
        std::fs::write(&f, "").unwrap();
        remove_old(dir.path());
        assert_eq!(tree(dir.path()), [("prog.exe".to_owned(), String::new())]);
    }

    #[test]
    fn a_held_file_is_waited_for_a_while() {
        let tries = std::cell::Cell::new(0);
        let op = || {
            tries.set(tries.get() + 1);
            if tries.get() < 4 {
                Err(held_error())
            } else {
                Ok(tries.get())
            }
        };
        let quick = Retry {
            tries: 5,
            wait: Duration::from_millis(1),
        };
        assert_eq!(retry_io(op, quick).unwrap(), 4);
        tries.set(0);
        let short = Retry {
            tries: 2,
            wait: Duration::from_millis(1),
        };
        assert!(retry_io(op, short).is_err());
        assert_eq!(tries.get(), 2);
        // Another error isn't waited for.
        tries.set(0);
        let missing = || -> std::io::Result<()> {
            tries.set(tries.get() + 1);
            Err(std::io::ErrorKind::NotFound.into())
        };
        assert!(retry_io(missing, quick).is_err());
        assert_eq!(tries.get(), 1);
        assert!(held(&held_error()));
        assert!(!held(&std::io::ErrorKind::NotFound.into()));
    }

    #[test]
    fn a_folder_says_whether_it_can_be_changed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(dir.path()));
        assert!(!dir.path().join(PROBE).exists());
        assert!(!writable(&dir.path().join("not-there")));
    }

    /// An update of a zip or tar.gz copy from Dannex 0.6.5 or earlier: Firefox's add-on file
    /// under its former name goes, today's stays.
    #[test]
    fn files_of_a_former_name_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let ext = dir.path().join("extension");
        std::fs::create_dir_all(&ext).unwrap();
        for f in [ext.join("mdm-firefox.xpi"), ext.join("ddm-firefox.xpi")] {
            std::fs::write(f, "x").unwrap();
        }
        std::fs::write(dir.path().join("mdm-firefox.xpi"), "x").unwrap();
        remove_former(dir.path());
        assert!(!ext.join("mdm-firefox.xpi").exists());
        assert!(!dir.path().join("mdm-firefox.xpi").exists());
        assert!(ext.join("ddm-firefox.xpi").exists());
        remove_former(dir.path());
    }

    #[test]
    fn a_zip_unpacks_into_its_folder_and_nothing_climbs_out() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("r.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("DannexDownloadManager-9.9.9-x64/mdm.exe", opts)
            .unwrap();
        w.write_all(b"exe").unwrap();
        w.start_file("../escape.txt", opts).unwrap();
        w.write_all(b"no").unwrap();
        w.finish().unwrap();
        let out = root.path().join("out");
        unzip(&zip_path, &out).unwrap();
        let folder = single_folder(&out);
        assert_eq!(std::fs::read(folder.join("mdm.exe")).unwrap(), b"exe");
        assert!(!root.path().join("escape.txt").exists());
    }
}
