//! Some of a ZIP's files taken out, without the rest: the archive read through any reader (one
//! on a server, which fetches only what is read: `mdm_engine::remote`), each file wanted found
//! where the archive's list had it, unpacked and checked as an extraction's is ([`Writer`]: its
//! path, its size, its checksum), and put in place as soon as it is whole, so that a stop loses
//! only the one being unpacked.

use std::collections::HashMap;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::Error;
use crate::safe::{Limits, Staging, Writer, numbered, rel_path};
use crate::zip_fmt::zip_error;

/// One file wanted, as the archive's list showed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// Its path in the archive, `/`-separated: where it goes under the folder chosen.
    pub name: String,
    /// Where its header starts in the archive: which entry it is, whatever its name's alphabet.
    pub at: u64,
    pub size: u64,
}

/// What [`pick`] is doing.
pub enum Step<'a> {
    /// File `which` of those wanted is read next; the bytes wanted from there on end before
    /// `until` in the archive (the next files' too, where they follow it).
    Reading { which: usize, until: u64 },
    /// So many bytes more were unpacked.
    Unpacked(u64),
    /// File `which` of those wanted is whole, at `path`.
    Placed { which: usize, path: &'a Path },
}

/// The folders a path may go through.
const DEPTH: usize = 64;

/// Whether a file of this name in an archive can be taken out of it: its path is one this
/// computer can have, under the folder chosen.
pub fn takes_name(name: &str) -> bool {
    rel_path(name, DEPTH).is_ok()
}

/// Take `wanted` out of the ZIP `reader` reads, into `dest` (made when it isn't there), in the
/// archive's own order: one way through it. A name taken there already is numbered. An archive
/// that isn't the one listed is [`Error::Damaged`].
pub fn pick<R: Read + Seek>(
    reader: R,
    wanted: &[Wanted],
    dest: &Path,
    cancel: Option<&AtomicBool>,
    on: &mut dyn FnMut(Step<'_>),
) -> Result<(), Error> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| zip_error(e, None))?;
    let mut places = HashMap::with_capacity(zip.len());
    for i in 0..zip.len() {
        if let Ok(e) = zip.by_index_data(i) {
            places.insert(e.header_start(), (i, e.size()));
        }
    }
    let mut starts: Vec<u64> = places.keys().copied().collect();
    starts.push(zip.central_directory_start());
    starts.sort_unstable();
    let next_after = |at: u64| {
        let next = starts.partition_point(|s| *s <= at);
        starts.get(next).copied().unwrap_or(0)
    };
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|k| wanted[*k].at);
    // Files one after another in the archive are read as one piece.
    let mut until = vec![0; order.len()];
    for k in (0..order.len()).rev() {
        let end = next_after(wanted[order[k]].at);
        until[k] = match order.get(k + 1) {
            Some(next) if wanted[*next].at == end => until[k + 1],
            _ => end,
        };
    }
    let staging = Staging::new(dest)?;
    let limits = Limits {
        total: wanted.iter().fold(0, |t: u64, w| t.saturating_add(w.size)),
        entries: wanted.len() as u64,
        depth: DEPTH,
    };
    let mut w = Writer::new(staging.path(), limits, cancel);
    for (which, until) in order.into_iter().zip(until) {
        let want = &wanted[which];
        let i = match places.get(&want.at) {
            Some((i, size)) if *size == want.size => *i,
            _ => return Err(Error::Damaged("not the archive that was listed".into())),
        };
        let rel = rel_path(&want.name, DEPTH).map_err(|why| Error::Damaged(why.into()))?;
        on(Step::Reading { which, until });
        let mut entry = zip.by_index(i).map_err(|e| zip_error(e, None))?;
        if entry.is_symlink() || entry.is_dir() {
            return Err(Error::Damaged("not the archive that was listed".into()));
        }
        let mode = entry.unix_mode();
        let mut counted = Counted {
            inner: &mut entry,
            on: &mut *on,
        };
        w.file(&want.name, Some(want.size), &mut counted, mode)?;
        drop(entry);
        if let Some((_, why)) = w.take_skipped().pop() {
            return Err(Error::Damaged(why.into()));
        }
        let path = put(&staging.path().join(&rel), &dest.join(&rel))?;
        on(Step::Placed { which, path: &path });
    }
    Ok(())
}

/// Move the file `from`, whole, to `to`, or to the next numbered name when one is there.
fn put(from: &Path, to: &Path) -> Result<PathBuf, Error> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let to = if std::fs::symlink_metadata(to).is_ok() {
        numbered(to)
    } else {
        to.to_path_buf()
    };
    std::fs::rename(from, &to)?;
    Ok(to)
}

/// An entry being unpacked, its bytes told as they come.
struct Counted<'a, 'b, R: Read> {
    inner: &'a mut R,
    on: &'a mut (dyn FnMut(Step<'_>) + 'b),
}

impl<R: Read> Read for Counted<'_, '_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        (self.on)(Step::Unpacked(n as u64));
        Ok(n)
    }
}
