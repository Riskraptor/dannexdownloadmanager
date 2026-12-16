//! Where an unfinished download keeps its files until it is complete (its part file, its resume
//! state, a stream's pieces) and how the finished file gets to its folder.
//!
//! By default, as in IDM, a download's folder only ever shows finished files: they wait in DDM's
//! own temporary folder (the app's data folder's `temp`, [`set_own_temp_dir`]) when that is on
//! the download's drive, and finishing is a rename. A download to another drive waits in a hidden
//! `.ddm` folder in its own folder instead, so finishing is still a rename: from DDM's folder on
//! the system drive, a 50 GB file would be copied whole at the end, taking minutes and its space
//! twice on the smaller drive. Options → Save to → Temporary directory ([`set_temp_dir`]) holds
//! the part files (and a stream's pieces) instead; finishing from there onto another drive copies
//! the file safely ([`place_file`]). With neither set (the command line), beside the file.
//!
//! Downloads under way keep their files where they are when these settings change, and finish
//! there: a resume finds its state in any of these places (`state::state_path`), and the state
//! says where its part file is (`ResumeState::part`).

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::RwLock;

use super::*;

/// The hidden folder of DDM's in a download's folder on a drive other than DDM's temporary
/// folder's.
pub const HIDDEN: &str = ".ddm";

/// What a part file's name ends in; its resume state's and a stream's pieces folder's.
pub const PART: &str = ".ddm.part";
pub const STATE: &str = ".ddm.json";
pub const PIECES: &str = ".ddm.pieces";

/// The places unfinished downloads' files may go, as the app sets them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// Options → Save to → Temporary directory: the person's folder for every part file.
    pub chosen: Option<PathBuf>,
    /// DDM's own temporary folder: the default for the part and state files.
    pub own: Option<PathBuf>,
}

static PLACES: RwLock<Places> = RwLock::new(Places {
    chosen: None,
    own: None,
});

/// Options → Save to → Temporary directory: where new downloads write their part files (None or
/// empty: DDM's own place). Cheap when it didn't change. Downloads already under way keep theirs
/// where they are.
pub fn set_temp_dir(dir: Option<PathBuf>) {
    let dir = dir.filter(|d| !d.as_os_str().is_empty());
    if PLACES.read().unwrap().chosen != dir {
        PLACES.write().unwrap().chosen = dir;
    }
}

/// DDM's own temporary folder (the app's data folder's `temp`): where new downloads keep their
/// part and state files unless the person chose a folder (None: beside their files, as the
/// command line does). Cheap when it didn't change.
pub fn set_own_temp_dir(dir: Option<PathBuf>) {
    let dir = dir.filter(|d| !d.as_os_str().is_empty());
    if PLACES.read().unwrap().own != dir {
        PLACES.write().unwrap().own = dir;
    }
}

/// The places set now.
pub fn places() -> Places {
    PLACES.read().unwrap().clone()
}

/// `dest`'s name with a short hash of its whole path, in a folder holding many folders'
/// downloads (two downloads of one name into two folders keep apart): `a.zip.1f2e3d4c`. Its files
/// there are named this and their ending.
pub fn hashed_name(dest: &Path) -> String {
    let whole = dest.to_string_lossy();
    // Paths compared as the system compares them: in any case on Windows.
    let whole = if cfg!(windows) {
        whole.to_lowercase()
    } else {
        whole.into_owned()
    };
    let hash = whole.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}.{:08x}", hash as u32)
}

/// What `dest`'s files are named in `folder` (DDM's or the person's temporary folder), before
/// their ending: `<folder>/<name>.<hash>`.
fn in_folder(dest: &Path, folder: &Path) -> PathBuf {
    folder.join(hashed_name(dest))
}

/// What `dest`'s files are named in its folder's hidden `.ddm`: `<folder>/.ddm/<name>`.
fn in_hidden(dest: &Path) -> PathBuf {
    let dir = dest.parent().unwrap_or(Path::new(""));
    dir.join(HIDDEN).join(dest.file_name().unwrap_or_default())
}

/// `base` with `ending` added (`.ddm.part`, `.ddm.json`, `.ddm.pieces`).
fn with(base: &Path, ending: &str) -> PathBuf {
    beside(base, ending)
}

/// Whether `base`'s files stay within the path limit.
fn fits(base: &Path) -> bool {
    utf16_len(base.as_os_str()) + PIECES.len() <= MAX_PATH_LEN
}

/// Whether `dest`'s folder is on the drive of `own`, remembered for each folder (a look at the
/// disk); one that can't be told (a drive not there) is asked again next time.
fn on_drive_of(dest: &Path, own: &Path) -> Option<bool> {
    type Seen = HashMap<(PathBuf, PathBuf), bool>;
    static SEEN: std::sync::OnceLock<Mutex<Seen>> = std::sync::OnceLock::new();
    let dir = dest.parent().unwrap_or(Path::new("")).to_owned();
    let key = (dir, own.to_owned());
    let seen = SEEN.get_or_init(Default::default);
    if let Some(&same) = seen.lock().unwrap().get(&key) {
        return Some(same);
    }
    let same = crate::disk::same_volume(&key.0, own)?;
    seen.lock().unwrap().insert(key, same);
    Some(same)
}

/// Where a new download of `dest` keeps its resume state (and its part file, unless the person
/// chose a folder for those), before the ending: DDM's own folder when it is on `dest`'s drive,
/// else the hidden `.ddm` in `dest`'s folder; beside `dest` without DDM's own folder, or when a
/// name there would be too long. `same`: whether `dest`'s folder is on `own`'s drive.
fn state_base_with(dest: &Path, places: &Places, same: impl Fn(&Path) -> Option<bool>) -> PathBuf {
    if let Some(own) = &places.own {
        if same(own) == Some(true) {
            let base = in_folder(dest, own);
            if fits(&base) {
                return base;
            }
        }
        let base = in_hidden(dest);
        if fits(&base) {
            return base;
        }
    }
    dest.to_owned()
}

/// Where a new download of `dest` keeps its part file: the person's temporary folder, else where
/// its state goes ([`state_base_with`]).
fn part_base_with(dest: &Path, places: &Places, same: impl Fn(&Path) -> Option<bool>) -> PathBuf {
    if let Some(chosen) = &places.chosen {
        let base = in_folder(dest, chosen);
        if fits(&base) {
            return base;
        }
    }
    state_base_with(dest, places, same)
}

/// Every place `dest`'s files may be, before their ending, each once: the person's folder, DDM's
/// own and the hidden `.ddm` (where DDM keeps its own), beside the file. What finds a download's
/// files whatever the settings were when it started. Without DDM's own folder (the command line)
/// only the person's and beside the file, as before 2.2.
fn bases_with(dest: &Path, places: &Places) -> Vec<PathBuf> {
    let mut all = Vec::new();
    let candidates = [
        places.chosen.as_deref().map(|c| in_folder(dest, c)),
        places.own.as_deref().map(|o| in_folder(dest, o)),
        places.own.as_ref().map(|_| in_hidden(dest)),
        Some(dest.to_owned()),
    ];
    for base in candidates.into_iter().flatten() {
        if !all.contains(&base) {
            all.push(base);
        }
    }
    all
}

/// The part file a new download of `dest` writes to before it is complete (see the module's
/// notes): `<DDM's temporary folder>/a.zip.1f2e3d4c.ddm.part`, `<folder>/.ddm/a.zip.ddm.part`,
/// `<the person's folder>/a.zip.1f2e3d4c.ddm.part` or `a.zip.ddm.part` beside it.
pub fn part_path(dest: &Path) -> PathBuf {
    let places = places();
    with(
        &part_base_with(dest, &places, |own| on_drive_of(dest, own)),
        PART,
    )
}

/// Where a new download of `dest` saves its resume state (`state::state_path` finds an existing
/// one first).
pub fn new_state_path(dest: &Path) -> PathBuf {
    let places = places();
    with(
        &state_base_with(dest, &places, |own| on_drive_of(dest, own)),
        STATE,
    )
}

/// Every place `dest`'s resume state may be, the likeliest first.
pub fn state_paths(dest: &Path) -> Vec<PathBuf> {
    bases_with(dest, &places())
        .iter()
        .map(|b| with(b, STATE))
        .collect()
}

/// [`part_path`] in `temp` as the person's temporary folder: there, the file's name with a short
/// hash of its whole path (two downloads of one name into two folders keep apart),
/// `a.zip.1f2e3d4c.ddm.part`; beside the file without one, or when that path would be too long.
pub fn part_path_in(dest: &Path, temp: Option<&Path>) -> PathBuf {
    match temp.filter(|t| !t.as_os_str().is_empty()) {
        Some(temp) if fits(&in_folder(dest, temp)) => with(&in_folder(dest, temp), PART),
        _ => beside_part_path(dest),
    }
}

/// Whether `name` (a file's or folder's name, any case) is what DDM calls `dest`'s files in a
/// temporary folder, whichever folder: `<name>.<hash>.ddm.part`, `.ddm.json`, `.ddm.pieces`.
pub fn names_files_of(dest: &Path, name: &str) -> bool {
    let name = name.to_lowercase();
    let hashed = hashed_name(dest).to_lowercase();
    [PART, STATE, PIECES]
        .iter()
        .any(|ending| name == format!("{hashed}{ending}"))
}

/// Whether `state_file` is a name DDM gives `dest`'s resume state: beside it, in its folder's
/// hidden `.ddm`, or in a temporary folder (any: the settings may have changed since) under
/// `dest`'s name and the hash of its path.
pub fn is_state_of(dest: &Path, state_file: &Path) -> bool {
    state_file == with(dest, STATE)
        || state_file == with(&in_hidden(dest), STATE)
        || state_file.to_string_lossy().ends_with(STATE)
            && state_file
                .file_name()
                .is_some_and(|n| names_files_of(dest, &n.to_string_lossy()))
}

/// The part file beside its file, `<dest>.ddm.part`, whatever the settings: where a download
/// started without a temporary folder keeps it (DDM up to 2.1, the command line).
pub fn beside_part_path(dest: &Path) -> PathBuf {
    with(dest, PART)
}

/// The places a part file of `dest` may be (each once): for what removes a download's files.
pub fn part_paths(dest: &Path) -> Vec<PathBuf> {
    bases_with(dest, &places())
        .iter()
        .map(|b| with(b, PART))
        .collect()
}

/// A stream's pieces folder for `dest` (`<…>.ddm.pieces`, #769): one already there in any place
/// DDM keeps them, else where a new part file of `dest` would go.
pub fn pieces_path(dest: &Path) -> PathBuf {
    pieces_paths(dest)
        .into_iter()
        .find(|p| p.is_dir())
        .unwrap_or_else(|| {
            let places = places();
            with(
                &part_base_with(dest, &places, |own| on_drive_of(dest, own)),
                PIECES,
            )
        })
}

/// Every place a stream's pieces folder for `dest` may be.
pub fn pieces_paths(dest: &Path) -> Vec<PathBuf> {
    bases_with(dest, &places())
        .iter()
        .map(|b| with(b, PIECES))
        .collect()
}

/// The part file's former name, `<dest>.mdm.part` (Dannex up to 0.6.5, and Mister Download
/// Manager, whose code DDM's is): still DDM's own. A name it holds is taken, Delete with its
/// files removes it, and it takes today's name when its download goes on
/// (`state::migrate_legacy`).
pub fn legacy_part_path(dest: &Path) -> PathBuf {
    beside(dest, ".mdm.part")
}

/// Whether a part file of DDM's for `dest` is anywhere DDM keeps them, under today's name or the
/// former one.
pub fn has_part(dest: &Path) -> bool {
    part_paths(dest).iter().any(|p| p.exists()) || legacy_part_path(dest).exists()
}

/// Remove `dest`'s part and resume state wherever DDM keeps them (a download given up: started
/// again from scratch, handed to another program), the part a state names too, and the hidden
/// `.ddm` with its last file. Never `dest` itself.
pub fn remove_files_of(dest: &Path) {
    for state in state_paths(dest) {
        if let Some(part) = crate::state::ResumeState::load(&state)
            .ok()
            .and_then(|s| s.part)
        {
            let _ = std::fs::remove_file(&part);
            tidy_folder_of(&part);
        }
        let _ = std::fs::remove_file(&state);
        tidy_folder_of(&state);
    }
    for part in part_paths(dest) {
        let _ = std::fs::remove_file(&part);
        tidy_folder_of(&part);
    }
}

/// DDM's unfinished files (parts, states, pieces folders) for files of folder `dir` whose name
/// `wanted` takes (lowercase), wherever DDM keeps them: in `dir`'s hidden `.ddm`, and in DDM's and
/// the person's temporary folders (there, only a name whose hash is of a file in `dir`). What
/// removes a video's streams' files, whose names only the video's stem tells. Reads the disk.
pub fn files_for_folder(dir: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    // A name without its ending (an ASCII one, so its length is the same in any case).
    let stem = |name: &str| -> Option<String> {
        let low = name.to_ascii_lowercase();
        [PART, STATE, PIECES]
            .iter()
            .find(|e| low.ends_with(*e))
            .map(|e| name[..name.len() - e.len()].to_owned())
    };
    let mut found = Vec::new();
    let places = places();
    let entries = |folder: &Path| {
        std::fs::read_dir(folder)
            .map(|rd| rd.filter_map(Result::ok).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    for e in entries(&dir.join(HIDDEN)) {
        if stem(&e.file_name().to_string_lossy()).is_some_and(|n| wanted(&n.to_lowercase())) {
            found.push(e.path());
        }
    }
    for folder in places.chosen.iter().chain(places.own.iter()) {
        for e in entries(folder) {
            let Some(stem) = stem(&e.file_name().to_string_lossy()) else {
                continue;
            };
            // `<name>.<hash>`: the name, then its file's path checked against the hash.
            let Some((name, _)) = stem.rsplit_once('.') else {
                continue;
            };
            if wanted(&name.to_lowercase())
                && hashed_name(&dir.join(name)).eq_ignore_ascii_case(&stem)
            {
                found.push(e.path());
            }
        }
    }
    found
}

/// Make the folder `file` goes in (a part file, a state, a pieces folder): a hidden `.ddm` made
/// hidden.
pub fn make_folder_of(file: &Path) -> io::Result<()> {
    let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) else {
        return Ok(());
    };
    std::fs::create_dir_all(dir)?;
    if dir.file_name().is_some_and(|n| n == HIDDEN) {
        crate::disk::hide(dir);
    }
    Ok(())
}

/// The hidden `.ddm` folder `file` was in, removed once nothing is left in it (a download
/// finished or deleted). Nothing for a file anywhere else.
pub fn tidy_folder_of(file: &Path) {
    if let Some(dir) = file.parent()
        && dir.file_name().is_some_and(|n| n == HIDDEN)
    {
        let _ = std::fs::remove_dir(dir);
    }
}

/// How much of a file [`place_file`] reads back to check a copy: a window at the start, the end,
/// and evenly between.
const CHECKED_WINDOWS: u64 = 16;
const CHECKED_WINDOW: usize = 64 << 10;

/// Move the finished part file `part` to `dest`: renamed (antivirus scanners and indexers
/// briefly lock new files on Windows: retried), or, from a temporary folder on another drive,
/// copied safely. The copy is written under DDM's part name beside `dest` (`<dest>.ddm.part`),
/// flushed to the disk, checked (its length, and windows of it read back against the part's), and
/// only then renamed to `dest`; the part file goes last. Never a half file under `dest`: a copy
/// cut short (the drive full or pulled, `stop` answering true, a crash) leaves the part file
/// whole where it was, and the next try starts the copy again. `copied(done, total)` tells how
/// far a copy is.
pub fn place_file(
    part: &Path,
    dest: &Path,
    stop: &dyn Fn() -> bool,
    copied: &dyn Fn(u64, u64),
) -> io::Result<()> {
    place_file_at(part, dest, stop, copied).map(|_| ())
}

/// [`place_file`], saying where the file went: `dest`, or, when a file appeared under that name
/// while the copy onto another drive went on (minutes, for a large one), the next free numbered
/// name beside it ([`unique_path`]): a file that is someone else's is never replaced.
pub fn place_file_at(
    part: &Path,
    dest: &Path,
    stop: &dyn Fn() -> bool,
    copied: &dyn Fn(u64, u64),
) -> io::Result<PathBuf> {
    let renamed = craft_atomic::retry_rename(craft_atomic::RenameRetry::platform(), || {
        std::fs::rename(part, dest)
    });
    let err = match renamed {
        Ok(()) => return Ok(dest.to_path_buf()),
        Err(e) => e,
    };
    // A rename can't cross drives; any other refusal (no such folder, no permission) is the
    // answer, unless the two are on different drives (a refusal some systems give instead).
    let dir = |p: &Path| p.parent().unwrap_or(Path::new("")).to_owned();
    if !crosses_drives(&err) && crate::disk::same_volume(&dir(part), &dir(dest)) != Some(false) {
        return Err(err);
    }
    copy_into_place(part, dest, stop, copied)
}

/// [`place_file`]'s copy onto another drive: `<dest>.ddm.part` written, flushed and checked, then
/// given `dest`'s name ([`put_new`]: never over a file that appeared meanwhile), then `part`
/// removed; on any failure the copy goes and `part` stays. Where it went.
fn copy_into_place(
    part: &Path,
    dest: &Path,
    stop: &dyn Fn() -> bool,
    copied: &dyn Fn(u64, u64),
) -> io::Result<PathBuf> {
    let copy = beside_part_path(dest);
    let result = copy_checked(part, &copy, stop, copied).and_then(|()| put_new(&copy, dest));
    let at = match result {
        Ok(at) => at,
        Err(e) => {
            let _ = std::fs::remove_file(&copy);
            return Err(e);
        }
    };
    // The file is whole in its place: the part goes (a part that can't go is a leftover, which
    // DDM removes later).
    let _ = std::fs::remove_file(part);
    Ok(at)
}

/// `file` given the name `dest`, never replacing a file that has it: a hard link (which the
/// system refuses when the name is taken), then `file`'s own name removed; a name taken gives
/// the next free numbered one. A drive without hard links (FAT32, exFAT) gets a rename after a
/// last look. Where it went.
fn put_new(file: &Path, dest: &Path) -> io::Result<PathBuf> {
    let dir = dest.parent().unwrap_or(Path::new("."));
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download")
        .to_owned();
    let mut to = dest.to_path_buf();
    for _ in 0..8 {
        match std::fs::hard_link(file, &to) {
            Ok(()) => {
                let _ = std::fs::remove_file(file);
                return Ok(to);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => to = unique_path(dir, &name),
            Err(_) if to.exists() => to = unique_path(dir, &name),
            Err(_) => {
                craft_atomic::retry_rename(craft_atomic::RenameRetry::platform(), || {
                    std::fs::rename(file, &to)
                })?;
                return Ok(to);
            }
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// Whether a rename failed because its two paths are on different drives: ERROR_NOT_SAME_DEVICE
/// (17) on Windows, EXDEV (18) on Linux and macOS.
fn crosses_drives(e: &io::Error) -> bool {
    let code = if cfg!(windows) { 17 } else { 18 };
    e.kind() == io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(code)
}

/// Whether files `a` and `b` have the same length and the same bytes at a window at each end and
/// evenly between (what [`place_file`] checks a copy by).
pub fn same_bytes(a: &Path, b: &Path) -> bool {
    let check = || -> io::Result<bool> {
        let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
        let len = a.metadata()?.len();
        Ok(len == b.metadata()?.len() && windows_match(&mut a, &mut b, len)?)
    };
    check().unwrap_or(false)
}

/// Whether `a` and `b` (each `total` bytes long) hold the same bytes at [`CHECKED_WINDOWS`]
/// windows, one at each end and the others evenly between.
fn windows_match(a: &mut std::fs::File, b: &mut std::fs::File, total: u64) -> io::Result<bool> {
    let (mut x, mut y) = (vec![0u8; CHECKED_WINDOW], vec![0u8; CHECKED_WINDOW]);
    let span = total.saturating_sub(CHECKED_WINDOW as u64);
    let count = CHECKED_WINDOWS.min(total.div_ceil(CHECKED_WINDOW as u64).max(1));
    for i in 0..count {
        let at = if count > 1 { span * i / (count - 1) } else { 0 };
        let len = (CHECKED_WINDOW as u64).min(total - at) as usize;
        a.seek(SeekFrom::Start(at))?;
        b.seek(SeekFrom::Start(at))?;
        a.read_exact(&mut x[..len])?;
        b.read_exact(&mut y[..len])?;
        if x[..len] != y[..len] {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `from` copied to `to` (made or emptied), flushed, then checked: the same length, and windows
/// of it the same as `from`'s. Stopped between blocks when `stop` says so.
fn copy_checked(
    from: &Path,
    to: &Path,
    stop: &dyn Fn() -> bool,
    copied: &dyn Fn(u64, u64),
) -> io::Result<()> {
    let mut src = std::fs::File::open(from)?;
    let total = src.metadata()?.len();
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .read(true)
        .create(true)
        .truncate(true)
        .open(to)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        if stop() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        done += n as u64;
        copied(done, total);
    }
    dst.sync_all()?;
    if dst.metadata()?.len() != total || done != total {
        return Err(io::Error::other(
            "the copy's length differs from the file's",
        ));
    }
    // Read back at a window at each end and evenly between: a copy that lost a block (a drive
    // that acknowledged writes it never kept) is caught before the part file goes.
    if !windows_match(&mut src, &mut dst, total)? {
        return Err(io::Error::other("the copy differs from the file"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(chosen: Option<&Path>, own: Option<&Path>) -> Places {
        Places {
            chosen: chosen.map(Path::to_owned),
            own: own.map(Path::to_owned),
        }
    }

    /// DDM's own folder on the download's drive holds its part and state; on another drive (or
    /// one that can't be told) the hidden `.ddm` beside its file does; the person's folder holds
    /// the part only; nothing set: beside the file, as the command line keeps them.
    #[test]
    fn each_download_has_its_place() {
        let dest = Path::new("dl").join("a.zip");
        let own = Path::new("data").join("temp");
        let chosen = Path::new("mine");
        let same = |_: &Path| Some(true);
        let other = |_: &Path| Some(false);
        let unknown = |_: &Path| None;

        let p = places(None, Some(&own));
        let state = state_base_with(&dest, &p, same);
        assert_eq!(state.parent(), Some(own.as_path()));
        let name = state.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("a.zip.") && name.len() == "a.zip.".len() + 8,
            "{name}"
        );
        assert_eq!(part_base_with(&dest, &p, same), state);

        let hidden = Path::new("dl").join(".ddm").join("a.zip");
        assert_eq!(state_base_with(&dest, &p, other), hidden);
        assert_eq!(state_base_with(&dest, &p, unknown), hidden);
        assert_eq!(part_base_with(&dest, &p, other), hidden);

        let p = places(Some(chosen), Some(&own));
        assert_eq!(part_base_with(&dest, &p, other).parent(), Some(chosen));
        assert_eq!(
            state_base_with(&dest, &p, other),
            hidden,
            "the state stays DDM's"
        );

        let p = places(None, None);
        assert_eq!(part_base_with(&dest, &p, same), dest);
        assert_eq!(state_base_with(&dest, &p, same), dest);
        let p = places(Some(chosen), None);
        assert_eq!(part_base_with(&dest, &p, same).parent(), Some(chosen));
        assert_eq!(state_base_with(&dest, &p, same), dest);
    }

    /// Two files of one name in two folders keep apart in a shared folder; a name too long for
    /// the path limit there falls back to the next place.
    #[test]
    fn names_keep_apart_and_fit() {
        let own = Path::new("t");
        let p = places(None, Some(own));
        let a = state_base_with(&Path::new("x").join("a.zip"), &p, |_| Some(true));
        let b = state_base_with(&Path::new("y").join("a.zip"), &p, |_| Some(true));
        assert_ne!(a, b);
        if cfg!(windows) {
            let deep = Path::new("C:\\").join("d".repeat(200)).join("e".repeat(40));
            let dest = deep.join("f.bin");
            let p = places(Some(&deep), Some(&deep));
            // `<deep>/f.bin.<hash>.ddm.pieces` is too long; `<deep>/.ddm/f.bin…` too; beside fits.
            assert_eq!(part_base_with(&dest, &p, |_| Some(true)), dest);
        }
    }

    /// Every place a download's files may be is looked in, each once, and its names are known
    /// there whatever folder holds them.
    #[test]
    fn every_place_is_known() {
        let dest = Path::new("dl").join("a.zip");
        let p = places(Some(Path::new("mine")), Some(Path::new("own")));
        let all = bases_with(&dest, &p);
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(all[2], in_hidden(&dest));
        assert_eq!(all[3], dest);
        for base in &all[..2] {
            for ending in [PART, STATE, PIECES] {
                let file = with(base, ending);
                let name = file.file_name().unwrap().to_string_lossy();
                assert!(names_files_of(&dest, &name.to_uppercase()), "{name}");
            }
        }
        assert!(!names_files_of(&dest, "a.zip.ddm.part"));
        assert!(!names_files_of(&dest, "a.zip.12345678.ddm.part"));
        // Its state's names, wherever a temporary folder was; not another file's.
        for base in &all {
            assert!(is_state_of(&dest, &with(base, STATE)), "{base:?}");
        }
        let elsewhere = Path::new("old temp").join(all[0].file_name().unwrap());
        assert!(is_state_of(&dest, &with(&elsewhere, STATE)));
        assert!(!is_state_of(&dest, &with(&elsewhere, PART)));
        assert!(!is_state_of(
            &dest,
            &Path::new("other").join("a.zip.ddm.json")
        ));
        assert!(!is_state_of(&dest, &Path::new("dl").join("b.zip.ddm.json")));
        // Without DDM's own folder (the command line), as before: beside the file, and the
        // person's folder.
        assert_eq!(
            bases_with(&dest, &places(None, None)),
            std::slice::from_ref(&dest)
        );
        let p = places(Some(Path::new("mine")), None);
        assert_eq!(bases_with(&dest, &p).len(), 2);
    }

    /// The hidden folder is made hidden, and goes once empty; any other folder stays.
    #[test]
    fn the_hidden_folder_comes_and_goes() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join(HIDDEN).join("a.zip.ddm.part");
        make_folder_of(&part).unwrap();
        std::fs::write(&part, b"x").unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let attrs = std::fs::metadata(part.parent().unwrap())
                .unwrap()
                .file_attributes();
            assert!(attrs & 2 != 0, "hidden: {attrs:#x}");
        }
        tidy_folder_of(&part);
        assert!(part.exists(), "not while a file is in it");
        std::fs::remove_file(&part).unwrap();
        tidy_folder_of(&part);
        assert!(!part.parent().unwrap().exists());
        let other = dir.path().join("keep").join("b.ddm.part");
        make_folder_of(&other).unwrap();
        tidy_folder_of(&other);
        assert!(other.parent().unwrap().exists());
    }

    /// The copy onto another drive: one stopped half-way leaves the part whole and nothing under
    /// the final name or the copy's; one that ends is whole under the final name, the part gone.
    #[test]
    fn a_copy_is_whole_or_absent() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("p.ddm.part");
        let data: Vec<u8> = (0..(3 << 20) + 12345)
            .map(|i| (i * 7 % 251) as u8)
            .collect();
        std::fs::write(&part, &data).unwrap();
        let to = dir.path().join("out").join("f.bin");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let blocks = std::cell::Cell::new(0);
        let err = copy_into_place(&part, &to, &|| blocks.get() >= 2, &|_, _| {
            blocks.set(blocks.get() + 1);
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert!(!to.exists() && !beside_part_path(&to).exists());
        assert_eq!(std::fs::read(&part).unwrap(), data);
        let seen = std::cell::Cell::new((0, 0));
        copy_into_place(&part, &to, &|| false, &|d, t| seen.set((d, t))).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), data);
        assert_eq!(seen.get(), (data.len() as u64, data.len() as u64));
        assert!(!part.exists() && !beside_part_path(&to).exists());
        // An empty file too.
        std::fs::write(&part, b"").unwrap();
        let empty = dir.path().join("out").join("empty.bin");
        copy_into_place(&part, &empty, &|| false, &|_, _| {}).unwrap();
        assert_eq!(std::fs::read(&empty).unwrap(), b"");
    }

    /// The copy's last step (onto another drive): a file that appeared under the name while the
    /// copy went on stays as it was; the download takes the next free numbered name.
    #[test]
    fn a_file_that_appeared_meanwhile_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("report.pdf.ddm.part");
        std::fs::write(&copy, b"ours").unwrap();
        let dest = dir.path().join("report.pdf");
        std::fs::write(&dest, b"theirs").unwrap();
        let at = put_new(&copy, &dest).unwrap();
        assert_eq!(at, dir.path().join("report (1).pdf"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&at).unwrap(), b"ours");
        assert!(!copy.exists());
        // Nothing there: the name itself.
        let copy = dir.path().join("notes.txt.ddm.part");
        std::fs::write(&copy, b"n").unwrap();
        let free = dir.path().join("notes.txt");
        assert_eq!(put_new(&copy, &free).unwrap(), free);
    }

    /// On one drive, a rename: the part gone, the file whole.
    #[test]
    fn on_one_drive_the_part_is_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join(HIDDEN).join("f.bin.ddm.part");
        make_folder_of(&part).unwrap();
        std::fs::write(&part, b"data").unwrap();
        let to = dir.path().join("f.bin");
        place_file(&part, &to, &|| panic!("no copy"), &|_, _| panic!("no copy")).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"data");
        assert!(!part.exists());
    }

    /// The copy across two drives, when the test names a folder on another drive
    /// (DDM_TEST_OTHER_DRIVE): the part's drive differs, and the file arrives whole.
    #[test]
    fn across_two_drives_the_part_is_copied() {
        let Some(other) = std::env::var_os("DDM_TEST_OTHER_DRIVE") else {
            return;
        };
        let other = PathBuf::from(other).join(format!("ddm-place-{}", std::process::id()));
        std::fs::create_dir_all(&other).unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(crate::disk::same_volume(dir.path(), &other), Some(false));
        let part = other.join("x.bin.ddm.part");
        std::fs::write(&part, vec![5u8; 2 << 20]).unwrap();
        let to = dir.path().join("x.bin");
        place_file(&part, &to, &|| false, &|_, _| {}).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), vec![5u8; 2 << 20]);
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&other);
    }
}
