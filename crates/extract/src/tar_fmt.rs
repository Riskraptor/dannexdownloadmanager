//! Tar (#37), plain or in gzip or xz: read entry by entry (never `unpack_in`), so the same rules
//! hold as for every format; links, hard links, devices and pipes are left out.

use std::cell::Cell;
use std::io::{self, Read};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::safe::{Limits, Writer};
use crate::{Error, Format};

/// Everything read out of the (compressed) tar, whoever reads it: the bytes of an entry that is
/// left out are read past by the tar reader itself, which neither the limits nor a cancel would
/// stop otherwise.
struct Watched<'a, R> {
    inner: R,
    read: u64,
    limit: u64,
    cancel: Option<&'a AtomicBool>,
    stop: Rc<Cell<Option<Stop>>>,
}

/// Why [`Watched`] stopped the reading.
#[derive(Clone, Copy)]
enum Stop {
    Cancelled,
    TooBig { would: u64, limit: u64 },
}

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let stop = if self.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            Some(Stop::Cancelled)
        } else if self.read > self.limit {
            Some(Stop::TooBig {
                would: self.read,
                limit: self.limit,
            })
        } else {
            None
        };
        if stop.is_some() {
            self.stop.set(stop);
            return Err(io::Error::other("stopped"));
        }
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}

/// All a tar may hold in bytes when its entries may hold `limits`: each has a header, a name and
/// its filling beside its data.
fn whole(limits: Limits) -> u64 {
    limits
        .total
        .saturating_add(limits.entries.saturating_mul(4096))
}

pub fn extract(archive: &Path, format: Format, w: &mut Writer) -> Result<(), Error> {
    let file = std::io::BufReader::new(std::fs::File::open(archive)?);
    let reader: Box<dyn Read> = match format {
        Format::TarGz => Box::new(flate2::read::MultiGzDecoder::new(file)),
        Format::TarXz => Box::new(lzma_rust2::XzReader::new(file, true)),
        _ => Box::new(file),
    };
    let stop = Rc::new(Cell::new(None));
    let watched = Watched {
        inner: reader,
        read: 0,
        limit: whole(w.limits()),
        cancel: w.cancel(),
        stop: stop.clone(),
    };
    run(watched, w).map_err(|e| match stop.get() {
        Some(Stop::Cancelled) => Error::Cancelled,
        Some(Stop::TooBig { would, limit }) => Error::TooBig { would, limit },
        None => e,
    })
}

fn run(reader: impl Read, w: &mut Writer) -> Result<(), Error> {
    let mut tar = tar::Archive::new(reader);
    let entries = tar.entries().map_err(damaged)?;
    for entry in entries {
        let mut entry = entry.map_err(damaged)?;
        let name = entry
            .path()
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(damaged)?;
        let kind = entry.header().entry_type();
        let mode = entry.header().mode().ok();
        if kind.is_dir() {
            w.dir(&name)?;
        } else if kind.is_file() || kind.is_contiguous() {
            let size = entry.header().size().ok();
            w.file(&name, size, &mut entry, mode)?;
        } else if kind.is_gnu_longname()
            || kind.is_gnu_longlink()
            || kind.is_pax_global_extensions()
            || kind.is_pax_local_extensions()
        {
            // Read by the tar crate itself for the entries they describe.
        } else {
            w.skip(&name, "link or device");
        }
    }
    Ok(())
}

fn damaged(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::NotFound || e.kind() == std::io::ErrorKind::PermissionDenied
    {
        Error::Io(e)
    } else {
        Error::Damaged(e.to_string())
    }
}
