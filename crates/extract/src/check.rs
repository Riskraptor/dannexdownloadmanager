//! An archive tested without extracting it: every file in it read to its end and compared with
//! its checksum, nothing written. A ZIP says which of its files are damaged and where they are in
//! it, so that only those bytes need be downloaded again; 7-Zip tests a 7z or a RAR, and says
//! only that it is damaged.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use zip::result::ZipError;

use crate::safe::Limits;
use crate::volumes::{MultiFile, VolumeKind, volume_key};
use crate::zip_fmt::zip_error;
use crate::{Error, Format, external};

/// A damaged file's bytes in its archive: its header, its data and what follows up to the next
/// file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub start: u64,
    pub end: u64,
}

/// What a test found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    Whole,
    /// Damaged: the files that are, and where; none when nobody can say where.
    Damaged(Vec<Part>),
    /// It can't be tested here (a password, no 7-Zip, a format without checksums of its own).
    Untested,
}

/// Test `archive` (a split archive's first volume; `tool`: 7-Zip's program, when there is one).
pub fn check(
    archive: &Path,
    tool: Option<&Path>,
    cancel: Option<&AtomicBool>,
) -> Result<Checked, Error> {
    let split = archive
        .file_name()
        .and_then(|n| volume_key(&n.to_string_lossy()))
        .is_some_and(|v| v.kind == VolumeKind::Split);
    match Format::detect(archive)? {
        Some(Format::Zip) if split => {
            let all = MultiFile::open(archive)?.map_err(Error::MissingVolume)?;
            // Which volume a part is in isn't worked out: none is said.
            Ok(match zip(all, u64::MAX, cancel)? {
                Checked::Damaged(_) => Checked::Damaged(Vec::new()),
                other => other,
            })
        }
        Some(Format::Zip) => {
            let file = std::fs::File::open(archive)?;
            let size = file.metadata()?.len();
            zip(io::BufReader::new(file), size, cancel)
        }
        Some(Format::SevenZip | Format::Rar) => match tool {
            Some(tool) => external::test(tool, archive, cancel),
            None => Ok(Checked::Untested),
        },
        // A .tar has no checksums; a .gz's or an .xz's is seen as it is extracted.
        Some(_) => Ok(Checked::Untested),
        // Named an archive, and it isn't one.
        None => Ok(Checked::Damaged(Vec::new())),
    }
}

fn zip<R: Read + Seek>(
    reader: R,
    size: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Checked, Error> {
    let mut zip = match zip::ZipArchive::new(reader) {
        Ok(z) => z,
        Err(ZipError::Io(e)) if e.raw_os_error().is_some() => return Err(e.into()),
        // A kind DDM doesn't read: not tested, which isn't damaged.
        Err(ZipError::UnsupportedArchive(_)) => return Ok(Checked::Untested),
        Err(why) => {
            tracing::info!("check: {why}");
            return Ok(Checked::Damaged(Vec::new()));
        }
    };
    let mut starts: Vec<u64> = (0..zip.len())
        .filter_map(|i| zip.by_index_data(i).ok().map(|e| e.header_start()))
        .collect();
    starts.push(zip.central_directory_start());
    starts.sort_unstable();
    // What is unpacked is dropped, but a bomb would keep a processor busy for hours.
    let most = Limits::for_archive(size).total;
    let (mut unpacked, mut tested) = (0u64, 0);
    let mut bad = Vec::new();
    let mut buf = vec![0u8; 256 * 1024];
    for i in 0..zip.len() {
        let (name, start, locked) = {
            let e = zip.by_index_data(i).map_err(|e| zip_error(e, None))?;
            let name = e.name().map(|n| n.into_owned()).unwrap_or_default();
            (name, e.header_start(), e.encrypted())
        };
        if locked {
            continue;
        }
        let damaged = match zip.by_index(i) {
            Ok(mut entry) => loop {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(Error::Cancelled);
                }
                match entry.read(&mut buf) {
                    Ok(0) => break None,
                    Ok(n) => unpacked = unpacked.saturating_add(n as u64),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    // The disk's own error, not the archive's.
                    Err(e) if e.raw_os_error().is_some() => return Err(e.into()),
                    Err(e) => break Some(e.to_string()),
                }
                if unpacked > most {
                    return Ok(Checked::Untested);
                }
            },
            // A method DDM doesn't unpack: not tested, which isn't damaged.
            Err(ZipError::CompressionMethodNotSupported(_) | ZipError::UnsupportedArchive(_)) => {
                continue;
            }
            Err(ZipError::Io(e)) if e.raw_os_error().is_some() => return Err(e.into()),
            Err(e) => Some(e.to_string()),
        };
        tested += 1;
        if let Some(why) = damaged {
            tracing::info!("check: {name:?} is damaged: {why}");
            let next = starts.partition_point(|s| *s <= start);
            let end = starts.get(next).copied().unwrap_or(start);
            bad.push(Part { name, start, end });
        }
    }
    Ok(if !bad.is_empty() {
        Checked::Damaged(bad)
    } else if tested == 0 && !zip.is_empty() {
        Checked::Untested
    } else {
        Checked::Whole
    })
}

/// What [`mend`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mended {
    /// The parts were written over with the source's bytes, which were others.
    Changed,
    /// The source has the same bytes there: its own copy is damaged.
    Same,
    /// The source is another file, or another version of it: nothing was written.
    Another,
}

/// How much of both files' ends must be the same: a ZIP's list is there, with every file's
/// checksum.
const SAME_END: u64 = 64 << 10;

/// Write `parts` of `archive` over with `source`'s bytes (the same archive, where it came from).
/// `parts`, where [`check`] found it damaged; test it again afterwards.
pub fn mend<R: Read + Seek>(
    archive: &Path,
    source: &mut R,
    parts: &[Part],
    cancel: Option<&AtomicBool>,
) -> Result<Mended, Error> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(archive)?;
    let size = file.metadata()?.len();
    if source.seek(SeekFrom::End(0))? != size || parts.iter().any(|p| p.end > size) {
        return Ok(Mended::Another);
    }
    let end = size.saturating_sub(SAME_END);
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    file.seek(SeekFrom::Start(end))?;
    (&mut file).take(SAME_END).read_to_end(&mut ours)?;
    source.seek(SeekFrom::Start(end))?;
    (&mut *source).take(SAME_END).read_to_end(&mut theirs)?;
    // A damaged part may be in there: what is outside of those is compared.
    let outside = |k: usize| {
        let at = end + k as u64;
        !parts.iter().any(|p| (p.start..p.end).contains(&at))
    };
    if ours.len() != theirs.len() || (0..ours.len()).any(|k| ours[k] != theirs[k] && outside(k)) {
        return Ok(Mended::Another);
    }
    let mut changed = false;
    let mut have = vec![0u8; 256 * 1024];
    let mut came = vec![0u8; 256 * 1024];
    for part in parts {
        let mut at = part.start;
        while at < part.end {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(Error::Cancelled);
            }
            let n = (part.end - at).min(came.len() as u64) as usize;
            source.seek(SeekFrom::Start(at))?;
            source.read_exact(&mut came[..n])?;
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut have[..n])?;
            if have[..n] != came[..n] {
                file.seek(SeekFrom::Start(at))?;
                file.write_all(&came[..n])?;
                changed = true;
            }
            at += n as u64;
        }
    }
    file.sync_all()?;
    Ok(if changed {
        Mended::Changed
    } else {
        Mended::Same
    })
}
