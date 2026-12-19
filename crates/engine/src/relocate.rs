//! An unfinished download moved to another folder or drive: its part file and its resume state go
//! along, and it goes on from there. Until all of it is at the new place the old one stays as it
//! was, so a move cut short (the drive full or pulled out, DDM ended) loses nothing.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::download::FileHook;
use crate::state::ResumeState;
use crate::{disk, naming, sparse, state};

/// Why an unfinished download stayed where it was.
#[derive(Debug, thiserror::Error)]
pub enum Stayed {
    #[error("the download is running")]
    Running,
    #[error("another download has its files there")]
    Taken,
    #[error("{0}")]
    State(String),
    #[error("not enough disk space: {needed} bytes needed, {free} free")]
    NoSpace { needed: u64, free: u64 },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// What came in of the download to `from` goes on as `to`, a free name in any folder; `mark` as
/// `Options::on_file_created`, for a part file made anew on another drive. False: nothing of it is
/// on the disk. On a thread that may wait for the disk.
pub fn unfinished(from: &Path, to: &Path, mark: Option<&FileHook>) -> Result<bool, Stayed> {
    let _from = naming::reserve(from).ok_or(Stayed::Running)?;
    let _to = naming::reserve(to).ok_or(Stayed::Taken)?;
    state::migrate_legacy(from);
    let Some(old_state) = state::find_state(from) else {
        return Ok(false);
    };
    if state::find_state(to).is_some() {
        return Err(Stayed::Taken);
    }
    let mut saved = ResumeState::load(&old_state).map_err(Stayed::State)?;
    let old_part = saved
        .part
        .clone()
        .unwrap_or_else(|| naming::beside_part_path(&saved.dest));
    let there: Vec<(u64, u64)> = saved.segments.iter().map(|s| (s.start, s.cursor)).collect();
    let moved = Moving::start(&old_part, to, &there, mark)?;
    saved.dest = to.to_owned();
    saved.set_part(moved.part());
    let new_state = naming::new_state_path(to);
    let written = naming::make_folder_of(&new_state).and_then(|()| saved.write(&new_state));
    if let Err(e) = written {
        moved.back();
        return Err(e.into());
    }
    let _ = std::fs::remove_file(&old_state);
    naming::tidy_folder_of(&old_state);
    moved.done();
    Ok(true)
}

/// A part file on its way to its new place: there already, and gone from the old one only with
/// [`Moving::done`]. [`Moving::back`] undoes it.
pub struct Moving {
    old: PathBuf,
    new: PathBuf,
    /// On another drive: the old file is still there.
    copied: bool,
}

impl Moving {
    /// `part` to where a part file of `to` goes. Only its bytes `there` (`[from, to)`) are copied
    /// to another drive: the rest of a large file hasn't come in yet.
    pub fn start(
        part: &Path,
        to: &Path,
        there: &[(u64, u64)],
        mark: Option<&FileHook>,
    ) -> Result<Moving, Stayed> {
        if let Some(folder) = to.parent().filter(|f| !f.as_os_str().is_empty()) {
            std::fs::create_dir_all(folder)?;
        }
        let new = naming::part_path(to);
        naming::make_folder_of(&new)?;
        if new.exists() {
            return Err(Stayed::Taken);
        }
        let copied = match std::fs::rename(part, &new) {
            Ok(()) => false,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(e.into()),
            Err(_) => {
                let needed = there.iter().map(|(a, b)| b.saturating_sub(*a)).sum();
                if let Some(v) = new.parent().and_then(disk::volume_of)
                    && v.free < needed
                {
                    return Err(Stayed::NoSpace {
                        needed,
                        free: v.free,
                    });
                }
                if let Err(e) = copy_ranges(part, &new, there, mark) {
                    let _ = std::fs::remove_file(&new);
                    return Err(e.into());
                }
                true
            }
        };
        Ok(Moving {
            old: part.to_owned(),
            new,
            copied,
        })
    }

    /// Where the part file is now.
    pub fn part(&self) -> &Path {
        &self.new
    }

    /// The new place is the download's: nothing stays at the old one.
    pub fn done(self) {
        if self.copied {
            let _ = std::fs::remove_file(&self.old);
        }
        naming::tidy_folder_of(&self.old);
    }

    /// As it was before.
    pub fn back(self) {
        if self.copied {
            let _ = std::fs::remove_file(&self.new);
        } else {
            let _ = std::fs::rename(&self.new, &self.old);
        }
        naming::tidy_folder_of(&self.new);
    }
}

/// The bytes `there` of `from` into a new file `to` of the same size, on the disk when it returns.
fn copy_ranges(
    from: &Path,
    to: &Path,
    there: &[(u64, u64)],
    mark: Option<&FileHook>,
) -> io::Result<()> {
    let mut old = File::open(from)?;
    let size = old.metadata()?.len();
    let mut new = File::create_new(to)?;
    if let Some(hook) = mark {
        (hook.0)(to);
    }
    if size >= sparse::MIN_SIZE {
        sparse::set(&new, true);
    }
    new.set_len(size)?;
    for &(a, b) in there {
        let len = b.min(size).saturating_sub(a);
        if len == 0 {
            continue;
        }
        old.seek(SeekFrom::Start(a))?;
        new.seek(SeekFrom::Start(a))?;
        if io::copy(&mut (&mut old).take(len), &mut new)? != len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    new.flush()?;
    new.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::SavedSegment;
    use crate::state::Validators;

    /// A download of 12 bytes stopped after its first 4 and 2 in the middle.
    fn stopped(dest: &Path) -> PathBuf {
        let url: url::Url = "http://files.test/a.bin".parse().unwrap();
        let mut s = ResumeState::new(url.clone(), url, dest.to_owned(), 12, Validators::default());
        s.segments = vec![
            SavedSegment {
                start: 0,
                cursor: 4,
                end: 6,
            },
            SavedSegment {
                start: 6,
                cursor: 8,
                end: 12,
            },
        ];
        let part = naming::beside_part_path(dest);
        std::fs::write(&part, b"abcd\0\0gh\0\0\0\0").unwrap();
        s.set_part(&part);
        let file = naming::beside(dest, naming::STATE);
        s.write(&file).unwrap();
        part
    }

    #[test]
    fn what_came_in_goes_along() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.bin"), dir.path().join("new/b.bin"));
        let part = stopped(&from);
        assert!(unfinished(&from, &to, None).unwrap());
        assert!(!part.exists() && state::find_state(&from).is_none());
        let s = ResumeState::load(&state::find_state(&to).unwrap()).unwrap();
        assert_eq!((s.dest.as_path(), s.downloaded()), (to.as_path(), 6));
        let new = s.part.unwrap_or_else(|| naming::beside_part_path(&to));
        assert_eq!(std::fs::read(new).unwrap(), b"abcd\0\0gh\0\0\0\0");
        assert!(!unfinished(&from, &dir.path().join("c.bin"), None).unwrap());
    }

    #[test]
    fn a_copy_to_another_drive_holds_what_came_in() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, b"abcdXXghYYYY").unwrap();
        copy_ranges(&a, &b, &[(0, 4), (6, 8), (9, 9)], None).unwrap();
        assert_eq!(std::fs::read(&b).unwrap(), b"abcd\0\0gh\0\0\0\0");
        assert!(a.exists());
        // Never over a file that is there.
        assert!(copy_ranges(&a, &b, &[(0, 4)], None).is_err());
    }

    /// A download running, a taken name: it stays, whole.
    #[test]
    fn it_stays_when_it_cannot_go() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        let part = stopped(&from);
        {
            let _running = naming::reserve(&from).unwrap();
            assert!(matches!(unfinished(&from, &to, None), Err(Stayed::Running)));
        }
        stopped(&to);
        assert!(matches!(unfinished(&from, &to, None), Err(Stayed::Taken)));
        assert!(part.exists() && state::find_state(&from).is_some());
        assert!(naming::reserve(&from).is_some(), "free again");
    }
}
