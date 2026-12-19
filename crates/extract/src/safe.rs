//! The rules every entry passes, whatever the format (#37):
//! - a path is relative, has no `..`, no drive or device prefix and no `:` (an NTFS stream name
//!   would let `a.txt:Zone.Identifier` overwrite the file's mark), and each part is made a safe
//!   file name; it can't leave the staging folder;
//! - links, devices and pipes are left out, and nothing is written through a link;
//! - limits on what is read and written (a bomb), the number of entries and the depth, and some
//!   of the drive is always left free;
//! - written into an empty staging folder, then moved into place without overwriting anything.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::{Error, Report, Subfolder};

/// What an extraction may write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes in all.
    pub total: u64,
    pub entries: u64,
    /// Folders inside folders.
    pub depth: usize,
}

impl Limits {
    /// For an archive of `size` bytes: at most 200 times its size or 20 GiB, whichever is more
    /// (real archives compress well, bombs a thousandfold), 100 000 entries, 64 levels.
    pub fn for_archive(size: u64) -> Limits {
        Limits {
            total: size.saturating_mul(200).max(20 << 30),
            entries: 100_000,
            depth: 64,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits::for_archive(0)
    }
}

/// An entry's name inside an archive as a safe path under the extraction folder, or why it
/// can't be one. Both `/` and `\` separate (Windows tools write `\`).
pub fn rel_path(name: &str, depth: usize) -> Result<PathBuf, &'static str> {
    if name.starts_with('/') || name.starts_with('\\') {
        return Err("absolute path");
    }
    let mut out = PathBuf::new();
    let mut parts = 0;
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("goes outside the folder");
        }
        // A drive (`C:`), a device or a stream name: never part of a file name here.
        if part.contains(':') {
            return Err("drive or stream name");
        }
        let safe = mdm_engine::naming::sanitize_whole(part);
        if safe.is_empty() {
            continue;
        }
        out.push(safe);
        parts += 1;
        if parts > depth {
            return Err("folders too deep");
        }
    }
    if parts == 0 {
        return Err("empty name");
    }
    // Belt and braces: nothing but plain names went in.
    if !out.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("not a plain path");
    }
    Ok(out)
}

/// Whether a folder on the way from `root` to `path` (or `path` itself) is a link: nothing is
/// written through one (a junction or symlink made by an archive, or by anyone).
fn through_link(root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    let mut at = root.to_path_buf();
    for c in rel.components() {
        at.push(c);
        match fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    false
}

/// Whether something that isn't a folder stands where `path`, or a folder on the way to it from
/// `root`, should be (an archive can hold `a` and `a/b` both as files).
fn in_the_way(root: &Path, path: &Path) -> bool {
    path.ancestors()
        .take_while(|p| *p != root)
        .any(|p| fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir()))
}

/// An error about one name only (the disk doesn't take it): that entry is left out, the others
/// go on. Any other (a full disk, a drive that is gone) ends the extraction.
fn only_this_name(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::InvalidFilename
}

/// How much is written between two looks at the drive's free space.
const ROOM_EVERY: u64 = 64 << 20;

/// An error when the drive `dir` is on has less than the engine keeps free ([`MARGIN`]): other
/// downloads fill it meanwhile. A drive that doesn't say has room.
///
/// [`MARGIN`]: mdm_engine::disk::MARGIN
pub(crate) fn room_left(dir: &Path) -> Result<(), Error> {
    match mdm_engine::disk::volume_of(dir) {
        Some(v) if v.free < mdm_engine::disk::MARGIN => {
            Err(Error::Io(io::ErrorKind::StorageFull.into()))
        }
        _ => Ok(()),
    }
}

/// Writes entries into the staging folder, counting what is written against the limits.
pub struct Writer<'a> {
    root: PathBuf,
    limits: Limits,
    cancel: Option<&'a AtomicBool>,
    written: u64,
    /// What was written when the drive's free space was last looked at.
    looked: u64,
    entries: u64,
    skipped: Vec<(String, &'static str)>,
}

impl<'a> Writer<'a> {
    pub fn new(root: &Path, limits: Limits, cancel: Option<&'a AtomicBool>) -> Self {
        Writer {
            root: root.to_path_buf(),
            limits,
            cancel,
            written: 0,
            looked: 0,
            entries: 0,
            skipped: Vec::new(),
        }
    }

    pub fn bytes(&self) -> u64 {
        self.written
    }

    pub fn take_skipped(&mut self) -> Vec<(String, &'static str)> {
        std::mem::take(&mut self.skipped)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    pub fn cancel(&self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    /// Another program wrote `bytes` into the folder (for the report).
    pub fn wrote(&mut self, bytes: u64) {
        self.written = self.written.saturating_add(bytes);
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
    }

    /// Left out, with why (kept for the download's log).
    pub fn skip(&mut self, name: &str, why: &'static str) {
        tracing::info!("extract: skipped {name:?}: {why}");
        self.skipped.push((name.to_owned(), why));
    }

    fn count(&mut self) -> Result<(), Error> {
        self.entries += 1;
        if self.entries > self.limits.entries {
            return Err(Error::TooMany);
        }
        if self.cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    /// A folder entry.
    pub fn dir(&mut self, name: &str) -> Result<(), Error> {
        self.count()?;
        let rel = match rel_path(name, self.limits.depth) {
            Ok(r) => r,
            Err(why) => {
                self.skip(name, why);
                return Ok(());
            }
        };
        let path = self.root.join(rel);
        if through_link(&self.root, &path) {
            self.skip(name, "through a link");
            return Ok(());
        }
        self.make(name, &path)?;
        Ok(())
    }

    /// Make the folder `path` for the entry `name`; false when it can't be there (a file stands
    /// in its place, the disk doesn't take the name): the entry is left out, the others go on.
    fn make(&mut self, name: &str, path: &Path) -> Result<bool, Error> {
        match fs::create_dir_all(path) {
            Ok(()) => Ok(true),
            Err(_) if in_the_way(&self.root, path) => {
                self.skip(name, "a file is where its folder should be");
                Ok(false)
            }
            Err(e) if only_this_name(&e) => {
                self.skip(name, "a name the disk doesn't take");
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// A file entry: its bytes read from `data` (at most `size` and a little more when the
    /// archive says how big it is).
    pub fn file(
        &mut self,
        name: &str,
        size: Option<u64>,
        data: &mut dyn Read,
        mode: Option<u32>,
    ) -> Result<(), Error> {
        self.count()?;
        let rel = match rel_path(name, self.limits.depth) {
            Ok(r) => r,
            Err(why) => {
                // Its bytes aren't read: a ZIP's next entry has its own place, and a tar's reader
                // goes past them by itself, watched as all it reads (`tar_fmt`).
                self.skip(name, why);
                return Ok(());
            }
        };
        let mut path = self.root.join(&rel);
        if let Some(parent) = path.parent() {
            if through_link(&self.root, parent) {
                self.skip(name, "through a link");
                return Ok(());
            }
            if !self.make(name, parent)? {
                return Ok(());
            }
        }
        // Two entries of one name (an archive can hold that): the second is numbered.
        if fs::symlink_metadata(&path).is_ok() {
            path = numbered(&path);
        }
        let mut out = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if only_this_name(&e) => {
                self.skip(name, "a name the disk doesn't take");
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let entry_cap = size.map(|s| s.saturating_add(1 << 20));
        let mut buf = vec![0u8; 256 * 1024];
        let mut this = 0u64;
        loop {
            let n = match data.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(read_error(e)),
            };
            this += n as u64;
            self.written += n as u64;
            if entry_cap.is_some_and(|c| this > c) {
                return Err(Error::Damaged(format!("{name} is bigger than it says")));
            }
            if self.written > self.limits.total {
                return Err(Error::TooBig {
                    would: self.written,
                    limit: self.limits.total,
                });
            }
            out.write_all(&buf[..n])?;
            if self.cancelled() {
                return Err(Error::Cancelled);
            }
            if self.written - self.looked >= ROOM_EVERY {
                self.looked = self.written;
                room_left(&self.root)?;
            }
        }
        out.flush()?;
        drop(out);
        set_mode(&path, mode);
        Ok(())
    }
}

/// A decoder's read error: a wrong password often shows only as data that doesn't check out.
fn read_error(e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::InvalidData {
        Error::Damaged(e.to_string())
    } else {
        Error::Io(e)
    }
}

/// Unix: only the execute bits are kept (never setuid, setgid or sticky). Elsewhere nothing.
#[cfg(unix)]
fn set_mode(path: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(m) = mode {
        let keep = if m & 0o111 != 0 { 0o755 } else { 0o644 };
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(keep));
    }
}

/// Windows has no permission bits for an archive to carry.
#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: Option<u32>) {}

/// `name (1).ext`, `name (2).ext`… the first free one beside `path`; a name as long as the disk
/// takes loses the end of its stem for the number.
pub fn numbered(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new(""));
    let file = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (stem, ext) = match file.rfind('.') {
        Some(i) if i > 0 => (&file[..i], &file[i..]),
        _ => (file.as_str(), ""),
    };
    let units = mdm_engine::naming::name_units;
    (1..)
        .map(|n| {
            let end = format!(" ({n}){ext}");
            let mut stem = stem;
            while units(stem) + units(&end) > mdm_engine::naming::NAME_LIMIT {
                let Some((at, _)) = stem.char_indices().next_back() else {
                    break;
                };
                stem = &stem[..at];
            }
            parent.join(format!("{stem}{end}"))
        })
        .find(|p| fs::symlink_metadata(p).is_err())
        .expect("a free name")
}

/// An empty folder beside the destination that the archive is extracted into; removed with
/// whatever is left in it when dropped (after a failure, everything).
pub struct Staging {
    dest: PathBuf,
    path: PathBuf,
}

static NEXT: AtomicU64 = AtomicU64::new(0);

impl Staging {
    pub fn new(dest: &Path) -> Result<Staging, Error> {
        fs::create_dir_all(dest)?;
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = dest.join(format!(".ddm-extract-{}-{n}", std::process::id()));
        if fs::symlink_metadata(&path).is_ok() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir(&path)?;
        Ok(Staging {
            dest: dest.to_path_buf(),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Move what was extracted into place, as `subfolder` says; every file put there is told
    /// to `on_file`. Returns the report's folder and renamed count, and the files placed.
    pub fn place(
        self,
        base: &str,
        subfolder: Subfolder,
        on_file: &mut dyn FnMut(&Path),
    ) -> Result<(Report, u64), Error> {
        let tops: Vec<PathBuf> = fs::read_dir(&self.path)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        let together = match subfolder {
            Subfolder::Always => true,
            Subfolder::Never => false,
            Subfolder::Smart => tops.len() > 1,
        };
        let mut report = Report::default();
        let mut placed = 0;
        if together {
            let name = mdm_engine::naming::sanitize(base);
            let name = if name.is_empty() {
                "extracted".to_owned()
            } else {
                name
            };
            let mut folder = self.dest.join(&name);
            if fs::symlink_metadata(&folder).is_ok() {
                folder = numbered(&folder);
                report.renamed += 1;
            }
            fs::rename(&self.path, &folder)?;
            placed += mark_all(&folder, on_file)?;
            report.folder = folder;
        } else {
            for top in tops {
                let Some(name) = top.file_name() else {
                    continue;
                };
                let mut to = self.dest.join(name);
                if fs::symlink_metadata(&to).is_ok() {
                    to = numbered(&to);
                    report.renamed += 1;
                }
                fs::rename(&top, &to)?;
                placed += if to.is_dir() {
                    mark_all(&to, on_file)?
                } else {
                    on_file(&to);
                    1
                };
            }
            report.folder = self.dest.clone();
        }
        Ok((report, placed))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Every file under `dir`, told to `on_file`; links are never followed. Iterative (no recursion
/// limit to hit on a deep tree).
fn mark_all(dir: &Path, on_file: &mut dyn FnMut(&Path)) -> io::Result<u64> {
    let mut n = 0;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d)? {
            let e = e?;
            let t = e.file_type()?;
            if t.is_symlink() {
                continue;
            }
            if t.is_dir() {
                todo.push(e.path());
            } else {
                on_file(&e.path());
                n += 1;
            }
        }
    }
    Ok(n)
}

/// An external tool's output in the staging folder, checked as our own entries are, before
/// anything is moved into place: a link, anything that isn't a plain file or folder, and what is
/// deeper than `depth` folders is removed. A name that isn't safe is made safe, as the names of
/// our own entries are ([`rel_path`]): the file itself stays, under that name. Returns what was
/// left out.
pub fn check_tree(root: &Path, depth: usize) -> io::Result<Vec<(String, &'static str)>> {
    // The whole path: on Windows it is a verbatim one (`\\?\`), the only way to a name that ends
    // in a dot or a space (a plain path drops that ending and names another file, or none).
    let root = fs::canonicalize(root)?;
    let mut out = Vec::new();
    let mut todo = vec![(root.clone(), 1)];
    while let Some((dir, level)) = todo.pop() {
        // All read before anything is renamed: a folder read while its names change can give one
        // twice.
        let inside = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
        for e in inside {
            let mut path = e.path();
            let t = e.file_type()?;
            let bad = if t.is_symlink() {
                Some("link")
            } else if !t.is_dir() && !t.is_file() {
                Some("not a file")
            } else if level > depth {
                Some("folders too deep")
            } else {
                let name = e.file_name();
                let safe = mdm_engine::naming::sanitize_whole(&name.to_string_lossy());
                if name.to_str() == Some(safe.as_str()) {
                    None
                } else {
                    let mut to = dir.join(&safe);
                    if fs::symlink_metadata(&to).is_ok() {
                        to = numbered(&to);
                    }
                    match fs::rename(&path, &to) {
                        Ok(()) => {
                            tracing::info!("extract: {name:?} is now {:?}", to.file_name());
                            path = to;
                            None
                        }
                        Err(e) => {
                            tracing::warn!("extract: {name:?} can't be renamed: {e}");
                            Some("unsafe name")
                        }
                    }
                }
            };
            match bad {
                Some(why) => {
                    let rel = path
                        .strip_prefix(&root)
                        .map(|r| r.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    out.push((rel, why));
                    if t.is_dir() && !t.is_symlink() {
                        let _ = fs::remove_dir_all(&path);
                    } else {
                        let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir(&path));
                    }
                }
                None if t.is_dir() => todo.push((path, level + 1)),
                None => {}
            }
        }
    }
    Ok(out)
}
