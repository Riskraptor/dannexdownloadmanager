//! DDM's own files looked at once as it starts: the programs that came with it are beside it and
//! whole, and so is its extension. Where an antivirus program took one away, or a copy or an
//! update was cut short, the browsers no longer reached DDM and nothing said why.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The programs beside DDM's own: the one browsers start, the command line's.
const PROGRAMS: [&str; 2] = ["dannexdownloadmanager-nmhost", "dannexdownloadmanager-cli"];

/// Those of DDM's own files that are missing or damaged; none when this copy wasn't installed or
/// unpacked from a release (one built from the source may lack any). On a thread that may wait
/// for the disk.
pub fn wrong() -> Vec<PathBuf> {
    match std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::parent)
    {
        Some(dir) if released(dir) => wrong_in(dir),
        _ => Vec::new(),
    }
}

/// Whether `dir` is laid out as the setup, a package or a release's archive lays it out.
fn released(dir: &Path) -> bool {
    if cfg!(windows) {
        dir.join("LICENSE.txt").is_file()
    } else {
        dir.ends_with("usr/bin") || dir.ends_with("Contents/MacOS") || dir.join("LICENSE").is_file()
    }
}

fn wrong_in(dir: &Path) -> Vec<PathBuf> {
    let programs = PROGRAMS
        .iter()
        .map(|p| dir.join(format!("{p}{}", std::env::consts::EXE_SUFFIX)));
    let extension = dir.join("extension").join("chromium").join("manifest.json");
    programs
        .chain(cfg!(windows).then_some(extension))
        .filter(|f| !whole(f))
        .collect()
}

/// Whether the file is there with all its bytes, as far as it tells itself: a Windows program
/// says where its last part ends. One that can't be read now (in use, no right to) isn't called
/// damaged.
fn whole(file: &Path) -> bool {
    let len = match std::fs::metadata(file) {
        Ok(m) => m.len(),
        Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
    };
    if len == 0 {
        return false;
    }
    if !file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return true;
    }
    match std::fs::File::open(file).map(|mut f| program_end(&mut f)) {
        Ok(Some(end)) => end <= len,
        // Not a program any more.
        Ok(None) => false,
        Err(_) => true,
    }
}

/// Where the last part of a Windows program ends, by its own list of them.
fn program_end(f: &mut (impl Read + Seek)) -> Option<u64> {
    let mut start = [0; 64];
    f.read_exact(&mut start).ok()?;
    if &start[..2] != b"MZ" {
        return None;
    }
    let at = u32::from_le_bytes(start[60..64].try_into().ok()?);
    f.seek(SeekFrom::Start(at.into())).ok()?;
    let mut head = [0; 24];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"PE\0\0" {
        return None;
    }
    let parts = u16::from_le_bytes([head[6], head[7]]);
    let optional = u16::from_le_bytes([head[20], head[21]]);
    f.seek(SeekFrom::Current(optional.into())).ok()?;
    let mut end = 0;
    for _ in 0..parts {
        let mut part = [0; 40];
        f.read_exact(&mut part).ok()?;
        let n = |i: usize| {
            u64::from(u32::from_le_bytes([
                part[i],
                part[i + 1],
                part[i + 2],
                part[i + 3],
            ]))
        };
        end = end.max(n(20) + n(16));
    }
    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This test program itself is whole; cut short, emptied, or something else under its name,
    /// it isn't.
    #[cfg(windows)]
    #[test]
    fn a_program_cut_short_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let mine = std::env::current_exe().unwrap();
        assert!(whole(&mine));
        let copy = dir.path().join("copy.exe");
        let mut start = vec![0; 200_000];
        let mut f = std::fs::File::open(&mine).unwrap();
        f.read_exact(&mut start).unwrap();
        std::fs::write(&copy, &start).unwrap();
        assert!(!whole(&copy), "cut short");
        for other in [&b""[..], b"gone", &[0; 400]] {
            std::fs::write(&copy, other).unwrap();
            assert!(!whole(&copy), "{other:?}");
        }
        assert!(!whole(&dir.path().join("none.exe")));
    }

    /// A release's folder says which of its files are gone; one built from the source isn't
    /// looked at.
    #[test]
    fn what_is_gone_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(!released(dir));
        let licence = if cfg!(windows) {
            "LICENSE.txt"
        } else {
            "LICENSE"
        };
        std::fs::write(dir.join(licence), "x").unwrap();
        assert!(released(dir));
        let gone: Vec<String> = wrong_in(dir)
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let end = std::env::consts::EXE_SUFFIX;
        let mut want: Vec<String> = PROGRAMS.iter().map(|p| format!("{p}{end}")).collect();
        want.extend(cfg!(windows).then(|| "manifest.json".to_owned()));
        assert_eq!(gone, want);
    }
}
