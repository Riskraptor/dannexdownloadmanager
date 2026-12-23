//! An unfinished download taken to another computer: what came in of it and what a resume needs, in
//! one file (`<name>.ddmpack`). [`pack`] writes it from a stopped download, [`look`] reads what is
//! in one, and [`unpack`] puts it where it goes on as any stopped download does.
//!
//! The file: [`MARK`], the length of its head (4 bytes, little-endian), the head (JSON, [`Head`]),
//! the bytes on the disk of each segment, one after the other, and the SHA-256 of all before it.
//!
//! No sign-in is in it: a resume state holds no headers, and a name and password in an address are
//! taken out. And one is read as a stranger's file: nothing in it names a place on this computer,
//! its segments must fit the file it says it is of, and one that isn't whole leaves nothing here.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::download::{FileHook, supported};
use crate::planner::Planner;
use crate::state::ResumeState;
use crate::{disk, naming, sparse, state};

/// What such a file's name ends with.
pub const EXTENSION: &str = "ddmpack";
/// Its first bytes; the last is the layout's number.
const MARK: &[u8; 8] = b"DDMPACK1";
/// The most its head takes (a real one is a few kilobytes).
const MAX_HEAD: u64 = 1 << 20;
/// The largest file one may be of (16 TiB), and the most segments it may list.
const MAX_SIZE: u64 = 1 << 44;
const MAX_SEGMENTS: usize = 10_000;
const HASH: u64 = 32;
/// How much is copied at a time.
const CHUNK: usize = 1 << 20;

/// What the list knows of a download beside its data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// The page it was started from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Serialize, Deserialize)]
struct Head {
    name: String,
    #[serde(default)]
    notes: Notes,
    /// Its `dest` is the file's name alone.
    state: ResumeState,
}

/// What is in a pack.
#[derive(Debug)]
pub struct Pack {
    /// The file's name, made safe for this computer's disks.
    pub name: String,
    pub notes: Notes,
    state: ResumeState,
    /// Where its data starts.
    data_at: u64,
}

impl Pack {
    pub fn url(&self) -> &Url {
        &self.state.url
    }

    /// The finished file's size.
    pub fn size(&self) -> u64 {
        self.state.size
    }

    /// How much of it came in.
    pub fn downloaded(&self) -> u64 {
        self.state.downloaded()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum NotCarried {
    #[error("the download is running")]
    Running,
    #[error("a file of its name is there")]
    Taken,
    #[error("nothing of the download is on the disk")]
    Nothing,
    #[error("not an unfinished download's file")]
    NotAPack,
    #[error("the file is damaged")]
    Damaged,
    #[error("{0}")]
    State(String),
    #[error("not enough disk space: {needed} bytes needed, {free} free")]
    NoSpace { needed: u64, free: u64 },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// `url` without a name and password in it.
fn without_sign_in(mut url: Url) -> Url {
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

fn room(at: &Path, needed: u64) -> Result<(), NotCarried> {
    match at.parent().and_then(disk::volume_of) {
        Some(v) if v.free < needed => Err(NotCarried::NoSpace {
            needed,
            free: v.free,
        }),
        _ => Ok(()),
    }
}

/// Copy `len` bytes from `from` to `to`, each into `sum` too.
fn copy(
    from: &mut impl Read,
    to: &mut impl Write,
    mut len: u64,
    sum: &mut Sha256,
) -> io::Result<()> {
    let mut buf = vec![0; CHUNK.min(len.max(1) as usize)];
    while len > 0 {
        let n = buf.len().min(len.min(CHUNK as u64) as usize);
        from.read_exact(&mut buf[..n])?;
        to.write_all(&buf[..n])?;
        sum.update(&buf[..n]);
        len -= n as u64;
    }
    Ok(())
}

/// Write what came in of the stopped download to `dest`, named `name`, into the file `to` (one
/// there already is replaced, once the new one is whole). The download stays as it is. On a
/// thread that may wait for the disk.
pub fn pack(dest: &Path, name: &str, notes: Notes, to: &Path) -> Result<(), NotCarried> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let _stopped = naming::reserve(dest).ok_or(NotCarried::Running)?;
    state::migrate_legacy(dest);
    let file = state::find_state(dest).ok_or(NotCarried::Nothing)?;
    let mut saved = ResumeState::load(&file).map_err(NotCarried::State)?;
    let came = saved.downloaded();
    if came == 0 {
        return Err(NotCarried::Nothing);
    }
    let part = saved
        .part
        .take()
        .unwrap_or_else(|| naming::beside_part_path(&saved.dest));
    let part = File::open(part)?;
    saved.dest = PathBuf::from(name);
    saved.url = without_sign_in(saved.url);
    saved.final_url = without_sign_in(saved.final_url);
    let clean = |u: Option<String>| {
        u.and_then(|u| u.parse().ok())
            .map(|u| String::from(without_sign_in(u)))
    };
    let head = serde_json::to_vec(&Head {
        name: name.to_owned(),
        notes: Notes {
            referer: clean(notes.referer),
            page: clean(notes.page),
            description: notes.description,
        },
        state: saved.clone(),
    })
    .map_err(io::Error::other)?;
    if head.len() as u64 > MAX_HEAD {
        return Err(io::Error::other("its description is too long").into());
    }
    room(to, came + head.len() as u64 + 64)?;
    // Under a name Clean Up Temporary Files knows until it is whole.
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temp = to.with_file_name(format!(".pack-{}-{n}.ddm.part", std::process::id()));
    let written = write(&temp, &head, part, &saved).and_then(|()| std::fs::rename(&temp, to));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(e.into());
    }
    Ok(())
}

fn write(to: &Path, head: &[u8], mut part: File, saved: &ResumeState) -> io::Result<()> {
    let mut sum = Sha256::new();
    let mut out = File::create(to)?;
    let mut start = MARK.to_vec();
    start.extend((head.len() as u32).to_le_bytes());
    start.extend(head);
    sum.update(&start);
    out.write_all(&start)?;
    for s in &saved.segments {
        part.seek(SeekFrom::Start(s.start))?;
        copy(&mut part, &mut out, s.cursor - s.start, &mut sum)?;
    }
    out.write_all(&sum.finalize())?;
    out.sync_all()
}

/// What is in `file`: refused when it isn't a pack, or one that can't be right. Its data is
/// compared with its checksum by [`unpack`].
pub fn look(file: &Path) -> Result<Pack, NotCarried> {
    look_into(&mut File::open(file)?)
}

fn look_into(file: &mut File) -> Result<Pack, NotCarried> {
    let len = file.metadata()?.len();
    let mut start = [0; 12];
    file.read_exact(&mut start).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => NotCarried::NotAPack,
        _ => e.into(),
    })?;
    if &start[..8] != MARK {
        return Err(NotCarried::NotAPack);
    }
    let head_len = u64::from(u32::from_le_bytes([
        start[8], start[9], start[10], start[11],
    ]));
    let data_at = start.len() as u64 + head_len;
    if head_len > MAX_HEAD || data_at > len {
        return Err(NotCarried::Damaged);
    }
    let mut head = vec![0; head_len as usize];
    file.read_exact(&mut head)?;
    let Head { name, notes, state } =
        serde_json::from_slice(&head).map_err(|_| NotCarried::Damaged)?;
    let s = &state;
    let right = s.size <= MAX_SIZE
        && s.segments.len() <= MAX_SEGMENTS
        // They tile the file, so nothing of them is outside it.
        && Planner::resume(s.size, 1, &s.segments).is_ok()
        && s.foreign.iter().all(|(a, b)| a < b && *b <= s.size)
        && supported(&s.url)
        && supported(&s.final_url)
        && data_at + s.downloaded() + HASH == len;
    if !right {
        return Err(NotCarried::Damaged);
    }
    Ok(Pack {
        name: naming::sanitize(&name),
        notes,
        state,
        data_at,
    })
}

/// Put what is in `file` where the download to `to`, a free name, goes on from (`Download::resume`
/// with `state::find_state`); `mark` as `Options::on_file_created`. Nothing stays here of one that
/// is damaged or doesn't fit. On a thread that may wait for the disk.
pub fn unpack(file: &Path, to: &Path, mark: Option<&FileHook>) -> Result<Pack, NotCarried> {
    let mut from = File::open(file)?;
    let mut pack = look_into(&mut from)?;
    let _to = naming::reserve(to).ok_or(NotCarried::Taken)?;
    if to.exists() || state::find_state(to).is_some() {
        return Err(NotCarried::Taken);
    }
    if let Some(folder) = to.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)?;
    }
    let part = naming::part_path(to);
    naming::make_folder_of(&part)?;
    room(&part, pack.downloaded())?;
    let out = match File::create_new(&part) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(NotCarried::Taken),
        Err(e) => return Err(e.into()),
    };
    if let Some(hook) = mark {
        (hook.0)(&part);
    }
    let new_state = naming::new_state_path(to);
    pack.state.dest = to.to_owned();
    pack.state.set_part(&part);
    let put = read(&mut from, out, &pack).and_then(|()| {
        naming::make_folder_of(&new_state)?;
        Ok(pack.state.write(&new_state)?)
    });
    if let Err(e) = put {
        let _ = std::fs::remove_file(&part);
        naming::tidy_folder_of(&part);
        return Err(e);
    }
    Ok(pack)
}

/// The data of `pack` into its part file, all of the file compared with its checksum.
fn read(from: &mut File, mut out: File, pack: &Pack) -> Result<(), NotCarried> {
    let cut = |e: io::Error| match e.kind() {
        io::ErrorKind::UnexpectedEof => NotCarried::Damaged,
        _ => e.into(),
    };
    let mut sum = Sha256::new();
    from.seek(SeekFrom::Start(0))?;
    copy(from, &mut io::sink(), pack.data_at, &mut sum).map_err(cut)?;
    if pack.size() >= sparse::MIN_SIZE {
        sparse::set(&out, true);
    }
    out.set_len(pack.size())?;
    for s in &pack.state.segments {
        out.seek(SeekFrom::Start(s.start))?;
        copy(from, &mut out, s.cursor - s.start, &mut sum).map_err(cut)?;
    }
    let mut said = [0; HASH as usize];
    from.read_exact(&mut said).map_err(cut)?;
    if sum.finalize()[..] != said {
        return Err(NotCarried::Damaged);
    }
    out.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::SavedSegment;
    use crate::state::Validators;

    /// A download of 12 bytes stopped after its first 4 and 2 in the middle.
    fn stopped(dest: &Path) {
        let url: Url = "http://me:secret@files.test/a.bin".parse().unwrap();
        let mut s = ResumeState::new(url.clone(), url, dest.to_owned(), 12, Validators::default());
        let segment = |start, cursor, end| SavedSegment { start, cursor, end };
        s.segments = vec![segment(0, 4, 6), segment(6, 8, 12)];
        let part = naming::beside_part_path(dest);
        std::fs::write(&part, b"abcd\0\0gh\0\0\0\0").unwrap();
        s.set_part(&part);
        s.write(&naming::beside(dest, naming::STATE)).unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn what_came_in_is_there_on_the_other_computer() {
        let dir = tempfile::tempdir().unwrap();
        let (here, there) = (dir.path().join("here"), dir.path().join("there"));
        std::fs::create_dir(&here).unwrap();
        let (from, file) = (here.join("a.bin"), dir.path().join("a.bin.ddmpack"));
        stopped(&from);
        let before = names(&here);
        let notes = Notes {
            referer: Some("http://me:secret@files.test/".into()),
            page: None,
            description: "for later".into(),
        };
        pack(&from, "a.bin", notes, &file).unwrap();
        assert_eq!(names(&here), before, "the download stays");
        let bytes = std::fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("secret") && !text.contains("here"), "{text}");
        let seen = look(&file).unwrap();
        assert_eq!((seen.name.as_str(), seen.size()), ("a.bin", 12));
        assert_eq!(seen.notes.referer.as_deref(), Some("http://files.test/"));
        assert_eq!(seen.notes.description, "for later");

        let to = there.join("b.bin");
        let got = unpack(&file, &to, None).unwrap();
        assert_eq!(got.downloaded(), 6);
        let s = ResumeState::load(&state::find_state(&to).unwrap()).unwrap();
        assert_eq!((&s.dest, s.downloaded()), (&to, 6));
        let part = s.part.unwrap_or_else(|| naming::beside_part_path(&to));
        assert_eq!(std::fs::read(part).unwrap(), b"abcd\0\0gh\0\0\0\0");
        // Never over a download that is there.
        assert!(matches!(unpack(&file, &to, None), Err(NotCarried::Taken)));
    }

    /// Any byte of it changed, or its end missing: refused, and nothing of it stays.
    #[test]
    fn a_damaged_one_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (from, file) = (dir.path().join("a.bin"), dir.path().join("p.ddmpack"));
        stopped(&from);
        pack(&from, "a.bin", Notes::default(), &file).unwrap();
        let whole = std::fs::read(&file).unwrap();
        let there = dir.path().join("there");
        for at in 0..whole.len() {
            let mut hurt = whole.clone();
            hurt[at] ^= 1;
            std::fs::write(&file, &hurt).unwrap();
            assert!(unpack(&file, &there.join("a.bin"), None).is_err(), "{at}");
        }
        std::fs::write(&file, &whole[..whole.len() - 1]).unwrap();
        assert!(unpack(&file, &there.join("a.bin"), None).is_err());
        assert!(!there.exists() || names(&there).is_empty());
        std::fs::write(&file, b"PK").unwrap();
        assert!(matches!(look(&file), Err(NotCarried::NotAPack)));
    }

    /// Made by hand, its checksum right: still no place here, no segment outside its file and no
    /// address DDM doesn't download.
    #[test]
    fn a_made_up_one_is_held_to_what_it_may_say() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("p.ddmpack");
        let make = |name: &str, url: &str, segments: &str, data: &[u8]| {
            let head = format!(
                r#"{{"name":{name:?},"state":{{"version":1,"url":{url:?},"final_url":{url:?},
                "dest":"C:/Windows/x","size":12,"segments":{segments}}}}}"#
            );
            let mut all = MARK.to_vec();
            all.extend((head.len() as u32).to_le_bytes());
            all.extend(head.as_bytes());
            all.extend(data);
            let sum = Sha256::digest(&all);
            all.extend(sum);
            std::fs::write(&file, all).unwrap();
            look(&file)
        };
        let good = r#"[{"start":0,"cursor":2,"end":12}]"#;
        let url = "http://files.test/a";
        let p = make("../../evil\\a.bin", url, good, b"ab").unwrap();
        assert!(!p.name.contains(['/', '\\']), "{}", p.name);
        for (url, segments) in [
            ("file:///C:/Windows/win.ini", good),
            (url, r#"[{"start":0,"cursor":2,"end":900}]"#),
            (url, r#"[{"start":4,"cursor":6,"end":12}]"#),
            (url, r#"[{"start":0,"cursor":3,"end":12}]"#),
        ] {
            let said = make("a.bin", url, segments, b"ab");
            assert!(matches!(said, Err(NotCarried::Damaged)), "{url} {segments}");
        }
        let to = dir.path().join("to").join("a.bin");
        make("a.bin", url, good, b"ab").unwrap();
        unpack(&file, &to, None).unwrap();
        let s = ResumeState::load(&state::find_state(&to).unwrap()).unwrap();
        assert_eq!(s.dest, to);
    }

    #[test]
    fn one_running_or_not_begun_is_not_packed() {
        let dir = tempfile::tempdir().unwrap();
        let (from, file) = (dir.path().join("a.bin"), dir.path().join("p.ddmpack"));
        let pack = || pack(&from, "a.bin", Notes::default(), &file);
        assert!(matches!(pack(), Err(NotCarried::Nothing)));
        stopped(&from);
        let running = naming::reserve(&from).unwrap();
        assert!(matches!(pack(), Err(NotCarried::Running)));
        drop(running);
        assert!(!file.exists());
        pack().unwrap();
    }
}
