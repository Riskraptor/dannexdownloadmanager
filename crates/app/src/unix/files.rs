//! What is done to files: a download's marks of where it came from (macOS' quarantine, the
//! freedesktop.org origin attributes), the Trash, and renames that never replace.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Move `files` to the Trash (`crate::trash`), with the system's own tool: `gio trash` (GLib's, on most Linux desktops) or `trash-put`; on macOS
/// `trash` (macOS 14 and later), else the Finder. False when none could: the files are kept.
pub fn to_trash(files: &[PathBuf]) -> bool {
    if files.is_empty() {
        return true;
    }
    let run = |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if cfg!(target_os = "macos") {
        if run(Command::new("trash").args(files)) {
            return true;
        }
        // The Finder moves them as a person would (it may ask once to let DDM drive it).
        let list: Vec<String> = files
            .iter()
            .map(|f| {
                let p = f
                    .display()
                    .to_string()
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"");
                format!("POSIX file \"{p}\"")
            })
            .collect();
        let script = format!(
            "tell application \"Finder\" to delete {{{}}}",
            list.join(", ")
        );
        return run(Command::new("osascript").arg("-e").arg(script));
    }
    run(Command::new("gio").arg("trash").arg("--").args(files))
        || run(Command::new("trash-put").arg("--").args(files))
}

/// Whether `path` is on a volume of this computer, whose Trash takes its files; a network one
/// deletes them for good. From the kernel's table of mounted volumes and the path alone, so a
/// network volume that doesn't answer isn't asked. True when the system doesn't say: the Trash is
/// then tried, and a file it turns down stays.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn local_volume(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::path::absolute(path) else {
        return true;
    };
    // SAFETY: a null buffer asks only how many volumes there are.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    // Room for a few mounted meanwhile.
    let room = usize::try_from(count).unwrap_or_default() + 8;
    // SAFETY: plain C structs, for which all zeros are valid values.
    let mut table: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; room];
    let bytes = (room * std::mem::size_of::<libc::statfs>()) as libc::c_int;
    // SAFETY: `table` is `bytes` long; the call fills at most that.
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    table
        .iter()
        .take(usize::try_from(filled).unwrap_or_default())
        .filter_map(|v| {
            // SAFETY: the kernel's NUL-terminated mount point, within the struct.
            let on = unsafe { std::ffi::CStr::from_ptr(v.f_mntonname.as_ptr()) };
            let on = Path::new(std::ffi::OsStr::from_bytes(on.to_bytes()));
            path.starts_with(on)
                .then_some((on.components().count(), v.f_flags))
        })
        .max_by_key(|(depth, _)| *depth)
        .is_none_or(|(_, flags)| flags & libc::MNT_LOCAL as u32 != 0)
}

/// The counterpart of win32's Mark-of-the-Web on a file being downloaded from `url`: macOS'
/// quarantine attribute (Gatekeeper checks a program before its first start, as for a browser's
/// download) and its "Where from" (Finder's Get Info, `safety::where_froms`), and on Linux the
/// freedesktop.org origin attributes file managers show (where the file system keeps extended
/// attributes). Nothing while Options' "Mark downloaded files as coming from the internet" is
/// off.
pub fn mark_downloaded(path: &Path, url: &str, referrer: Option<&str>) {
    if !crate::safety::marks_on() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        set_xattr(
            path,
            "com.apple.quarantine",
            &format!("0081;{now:x};Dannex Download Manager;"),
        );
        let mut from = vec![url];
        from.extend(referrer.filter(|r| r.starts_with("http")));
        if url.starts_with("http") || url.starts_with("ftp") {
            set_xattr_bytes(
                path,
                "com.apple.metadata:kMDItemWhereFroms",
                &crate::safety::where_froms(&from),
            );
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        // The attribute is an address's: a file without one (a paired phone's) has none.
        if url.starts_with("http") || url.starts_with("ftp") {
            set_xattr(path, "user.xdg.origin.url", url);
        }
        if let Some(r) = referrer.filter(|r| r.starts_with("http")) {
            set_xattr(path, "user.xdg.referrer.url", r);
        }
    }
}

/// One extended attribute; a file system without them is left as it is.
fn set_xattr(path: &Path, name: &str, value: &str) {
    set_xattr_bytes(path, name, value.as_bytes());
}

/// One extended attribute of any bytes; a file system without them is left as it is.
#[allow(unsafe_code)]
fn set_xattr_bytes(path: &Path, name: &str, value: &[u8]) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let (Ok(p), Ok(n)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new(name),
    ) else {
        return;
    };
    // SAFETY: both strings are NUL-terminated and live through the call; the value is a byte
    // slice with its length.
    #[cfg(target_os = "macos")]
    let _ = unsafe {
        libc::setxattr(
            p.as_ptr(),
            n.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    #[cfg(not(target_os = "macos"))]
    let _ = unsafe {
        libc::setxattr(
            p.as_ptr(),
            n.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    };
}

/// Rename `from` to `to` without ever replacing an existing entry (`ErrorKind::AlreadyExists`
/// when `to` is already there).
#[allow(unsafe_code)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from_c = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "interior NUL"))?;
    let to_c = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "interior NUL"))?;

    #[cfg(target_os = "macos")]
    {
        // SAFETY: both paths are valid NUL-terminated C strings alive for the call.
        let rc = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
        if rc == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: AT_FDCWD with two valid NUL-terminated C strings and RENAME_NOREPLACE.
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_renameat2,
                    libc::AT_FDCWD,
                    from_c.as_ptr(),
                    libc::AT_FDCWD,
                    to_c.as_ptr(),
                    libc::RENAME_NOREPLACE as libc::c_uint,
                )
            };
            if rc == 0 {
                return Ok(());
            }
            let err = std::io::Error::last_os_error();
            if !matches!(err.raw_os_error(), Some(libc::ENOSYS | libc::EINVAL)) {
                return Err(err);
            }
        }

        fallback_rename_no_replace(from, to)
    }
}

/// Non-replacing POSIX fallback when `RENAME_NOREPLACE` is unavailable (`ENOSYS` / `EINVAL` or
/// non-Linux Unix):
/// - Directories claim `to` atomically via `create_dir(to)` (`EEXIST` -> `AlreadyExists` even if
///   `to` is an empty folder), then `fs::rename(from, to)` replaces only our own placeholder.
/// - Files link atomically via `hard_link(from, to)` (`EEXIST` -> `AlreadyExists` without ever
///   falling through to `fs::rename`), falling back to `symlink_metadata` + `fs::rename` only on
///   filesystems that reject hard links (`EXDEV` / `EOPNOTSUPP` / `EPERM`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn fallback_rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir(to)?;
        if let Err(e) = std::fs::rename(from, to) {
            let _ = std::fs::remove_dir(to);
            return Err(e);
        }
        return Ok(());
    }
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            if let Err(e) = std::fs::remove_file(from) {
                let _ = std::fs::remove_file(to);
                return Err(e);
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            std::fs::rename(from, to)
        }
    }
}
