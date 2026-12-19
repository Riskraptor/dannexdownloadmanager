//! The system's bin (the Recycle Bin on Windows, the Trash on macOS and Linux), for every file
//! DDM sends there: a deleted download's finished file, an archive after extracting, the original
//! of a conversion, a subscription's older files. A file is only ever sent there: one the bin
//! can't take stays where it is, and the error says why. It is never deleted for good instead,
//! which is what Windows' own silent delete does on a drive without a bin and with a file too
//! big for it (`win32::recycle`).
//!
//! [`Bins`] tells beforehand which files have a bin to go to, so the question Delete asks can
//! say which ones would go for good (`dialogs::ConfirmDelete`).
//!
//! Tests never fill the real bin: `MDM_TEST_TRASH_DIR` names a folder that stands for it, and a
//! unit test without one has no bin at all.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

/// Tests only: files sent to the bin go into this folder instead. Never set for users.
const TEST_TRASH: &str = "MDM_TEST_TRASH_DIR";

fn test_trash() -> Option<PathBuf> {
    std::env::var_os(TEST_TRASH)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// What becomes of a finished file deleted with its download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// To the bin, as the question said: when the bin doesn't take it after all, it stays.
    Bin,
    /// To the bin where there is one for it, else for good: a delete nobody was asked about (a
    /// phone's, a program's), which has always taken the file with it.
    BinElseGood,
    /// For good: the person ticked it, or was told that this file has no bin to go to.
    Good,
}

/// Which files have a bin to go to. Windows keeps one on its fixed drives only, and only while
/// it is on for that drive and the file fits in it; Linux's is the home folder's, for the files
/// on its file system; macOS has one on every local volume. Each folder is looked up once,
/// however many of its files are deleted. It asks the drives: for a thread other than the
/// window's.
#[derive(Default)]
pub struct Bins(HashMap<PathBuf, Option<u64>>);

impl Bins {
    /// Whether `file`, of `size` bytes, can go to the bin.
    pub fn take(&mut self, file: &Path, size: u64) -> bool {
        if test_trash().is_some() {
            return true;
        }
        let folder = file.parent().unwrap_or(file).to_path_buf();
        let room = *self.0.entry(folder).or_insert_with(|| room_for(file));
        room.is_some_and(|room| size <= room)
    }
}

/// The largest file the bin of `file`'s drive takes; None: it has none.
fn room_for(file: &Path) -> Option<u64> {
    // The real bin isn't a unit test's to fill.
    if cfg!(test) {
        return None;
    }
    room_on(file)
}

#[cfg(windows)]
fn room_on(file: &Path) -> Option<u64> {
    crate::win32::bin_room(file)
}

#[cfg(target_os = "macos")]
fn room_on(file: &Path) -> Option<u64> {
    crate::unix::local_volume(file).then_some(u64::MAX)
}

/// By the kernel's table of mounts and the paths alone.
#[cfg(target_os = "linux")]
fn room_on(file: &Path) -> Option<u64> {
    let (trash, file) = (freedesktop::home_trash()?, std::path::absolute(file).ok()?);
    let mounts = freedesktop::mounts(&std::fs::read_to_string("/proc/self/mountinfo").ok()?);
    let on = freedesktop::mount_of(&mounts, &file)?;
    (Some(on) == freedesktop::mount_of(&mounts, &trash)).then_some(u64::MAX)
}

/// Send `file` to the bin, on a thread other than the window's (the bin can be slow). One that
/// isn't there is `NotFound`, as a delete says it; one that can't go stays, and the error, in
/// the person's language, says why.
pub fn to_bin(file: &Path) -> io::Result<()> {
    if let Some(dir) = test_trash() {
        std::fs::create_dir_all(&dir)?;
        let name = file.file_name().unwrap_or_default();
        return std::fs::rename(file, dir.join(name));
    }
    if std::fs::symlink_metadata(file).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        return Err(io::ErrorKind::NotFound.into());
    }
    if cfg!(test) {
        return Err(refused());
    }
    send(file)
}

/// Each of `files` to the bin: true when all went. Those that couldn't go are kept.
pub fn all_to_bin(files: &[PathBuf]) -> bool {
    let mut all = true;
    for f in files {
        if let Err(e) = to_bin(f) {
            tracing::warn!("the bin didn't take \"{}\": {e}", f.display());
            all = false;
        }
    }
    all
}

/// Delete `file` as `fate` says: an error when it is still there. For a thread other than the
/// window's.
pub fn delete(file: &Path, fate: Fate) -> io::Result<()> {
    match fate {
        Fate::Good => std::fs::remove_file(file),
        Fate::Bin => to_bin(file),
        Fate::BinElseGood => {
            let size = std::fs::metadata(file)?.len();
            if Bins::default().take(file, size) && to_bin(file).is_ok() {
                return Ok(());
            }
            std::fs::remove_file(file)
        }
    }
}

/// Why a file stayed where it is.
fn refused() -> io::Error {
    let why = if cfg!(windows) {
        // i18n: after "{file} could not be deleted from the disk: ": the Recycle Bin wouldn't take the file, which stays in its folder
        crate::i18n::t(
            "the Recycle Bin can't take it (it is turned off for that drive, or too small), so it stays",
        )
    } else {
        // i18n: after "{file} could not be deleted from the disk: " (macOS, Linux): the Trash wouldn't take the file, which stays in its folder
        crate::i18n::t("the Trash can't take it, so it stays")
    };
    io::Error::other(why.to_owned())
}

#[cfg(windows)]
fn send(file: &Path) -> io::Result<()> {
    if crate::win32::recycle(file)? {
        Ok(())
    } else {
        Err(refused())
    }
}

/// With the system's own tool; on Linux, when there is none, as its tools do it.
#[cfg(unix)]
fn send(file: &Path) -> io::Result<()> {
    if crate::unix::to_trash(&[file.to_owned()]) && !file.exists() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if let Some(trash) = freedesktop::home_trash()
        && std::fs::create_dir_all(trash.join("files")).is_ok()
        && std::fs::create_dir_all(trash.join("info")).is_ok()
        && freedesktop::put(&trash, file, chrono::Local::now().naive_local()).is_ok()
    {
        return Ok(());
    }
    Err(refused())
}

/// The Trash as freedesktop.org describes it and Linux' file managers keep it: the home folder's
/// `~/.local/share/Trash`, the files in `files/`, and what to restore each as in
/// `info/<name>.trashinfo`.
#[cfg(any(target_os = "linux", test))]
mod freedesktop {
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    /// The home folder's Trash, from the environment alone.
    #[cfg(target_os = "linux")]
    pub fn home_trash() -> Option<PathBuf> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
        Some(data.join("Trash"))
    }

    /// The mount points in a `/proc/self/mountinfo` table: each line's fifth field.
    pub fn mounts(table: &str) -> Vec<PathBuf> {
        table
            .lines()
            .filter_map(|l| l.split(' ').nth(4))
            .map(|m| PathBuf::from(unescape(m)))
            .collect()
    }

    /// The table's octal escapes (`\040` is a space) undone.
    fn unescape(field: &str) -> String {
        let mut out = Vec::with_capacity(field.len());
        let mut rest = field.as_bytes();
        while let Some((&b, tail)) = rest.split_first() {
            let octal = tail
                .get(..3)
                .filter(|_| b == b'\\')
                .and_then(|d| std::str::from_utf8(d).ok())
                .and_then(|d| u8::from_str_radix(d, 8).ok());
            match octal {
                Some(c) => {
                    out.push(c);
                    rest = &tail[3..];
                }
                None => {
                    out.push(b);
                    rest = tail;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// The mount `path` is on: the longest of `mounts` above it.
    pub fn mount_of<'a>(mounts: &'a [PathBuf], path: &Path) -> Option<&'a Path> {
        mounts
            .iter()
            .filter(|m| path.starts_with(m))
            .max_by_key(|m| m.components().count())
            .map(PathBuf::as_path)
    }

    /// Put `file`, deleted at `when`, into `trash`: its record first, made new so that no other
    /// file's is taken, then the file under the same name; a name that is there already is
    /// numbered. A file of another file system stays (a rename only).
    pub fn put(trash: &Path, file: &Path, when: chrono::NaiveDateTime) -> io::Result<()> {
        let path = std::path::absolute(file)?;
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let record = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            encode(path.as_os_str().as_encoded_bytes()),
            when.format("%Y-%m-%dT%H:%M:%S")
        );
        for n in 1..10_000 {
            let mut held = name.to_os_string();
            if n > 1 {
                held.push(format!(".{n}"));
            }
            let at = trash.join("files").join(&held);
            held.push(".trashinfo");
            let info = trash.join("info").join(held);
            if std::fs::symlink_metadata(&at).is_ok() {
                continue;
            }
            let mut f = match std::fs::File::create_new(&info) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let moved = f
                .write_all(record.as_bytes())
                .and_then(|()| std::fs::rename(&path, &at));
            if moved.is_err() {
                let _ = std::fs::remove_file(&info);
            }
            return moved;
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// A path as a record holds it: its bytes percent-encoded, the slashes kept.
    fn encode(path: &[u8]) -> String {
        path.iter()
            .map(|&b| {
                if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The file goes with a record of where it was; a second of its name is numbered.
        #[test]
        fn a_file_goes_to_the_trash_with_its_record() {
            let t = tempfile::tempdir().unwrap();
            let trash = t.path().join("Trash");
            std::fs::create_dir_all(trash.join("files")).unwrap();
            std::fs::create_dir_all(trash.join("info")).unwrap();
            let when = chrono::NaiveDate::from_ymd_opt(2026, 12, 19)
                .unwrap()
                .and_hms_opt(8, 5, 9)
                .unwrap();
            let file = t.path().join("sea shells.zip");
            for round in ["first", "second"] {
                std::fs::write(&file, round).unwrap();
                put(&trash, &file, when).unwrap();
                assert!(!file.exists());
            }
            let held = |n: &str| std::fs::read_to_string(trash.join("files").join(n)).unwrap();
            assert_eq!(held("sea shells.zip"), "first");
            assert_eq!(held("sea shells.zip.2"), "second");
            let info = std::fs::read_to_string(trash.join("info").join("sea shells.zip.trashinfo"))
                .unwrap();
            assert!(info.starts_with("[Trash Info]\nPath="), "{info}");
            assert!(info.contains("sea%20shells.zip\n"), "{info}");
            assert!(info.ends_with("DeletionDate=2026-12-19T08:05:09\n"));
        }

        /// Which mount a file is on comes from the table and the paths alone.
        #[test]
        fn a_file_is_on_the_closest_mount_above_it() {
            let table = "\
22 1 8:1 / / rw - ext4 /dev/sda1 rw
40 22 8:17 / /home rw - ext4 /dev/sdb1 rw
41 22 0:50 / /mnt/My\\040Disk rw - ntfs3 /dev/sdc1 rw
";
            let m = mounts(table);
            let on = |p: &str| mount_of(&m, Path::new(p)).map(Path::to_path_buf);
            assert_eq!(on("/home/a/x.zip"), Some(PathBuf::from("/home")));
            assert_eq!(
                on("/mnt/My Disk/x.zip"),
                Some(PathBuf::from("/mnt/My Disk"))
            );
            assert_eq!(on("/homework/x.zip"), Some(PathBuf::from("/")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file the bin doesn't take stays where it is: it is deleted for good only where that was
    /// chosen, or where nobody was asked.
    #[test]
    fn a_file_the_bin_refuses_stays() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("a.bin");
        std::fs::write(&file, b"x").unwrap();
        assert!(!Bins::default().take(&file, 1));
        assert!(!all_to_bin(std::slice::from_ref(&file)));
        assert!(delete(&file, Fate::Bin).is_err());
        assert!(file.exists());
        delete(&file, Fate::BinElseGood).unwrap();
        assert!(!file.exists());
        std::fs::write(&file, b"x").unwrap();
        delete(&file, Fate::Good).unwrap();
        assert!(!file.exists());
        assert_eq!(
            delete(&file, Fate::Bin).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
