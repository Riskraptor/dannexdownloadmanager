//! OpenSubtitles' "moviehash": the file's size plus the sum of its first and last 64 KiB read as
//! little-endian 64-bit words, wrapping, written as 16 hex digits. Only those 128 KiB are read,
//! so a torrent still downloading has one as soon as its first and last pieces are there.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeek, AsyncSeekExt};

/// How much of each end is read.
pub const CHUNK: u64 = 64 * 1024;

/// The hash of a file of `size` bytes whose first and last [`CHUNK`] bytes are `head` and
/// `tail`. None for a file shorter than both ends (the hash isn't defined there), or ends of
/// another length.
pub fn moviehash(size: u64, head: &[u8], tail: &[u8]) -> Option<String> {
    if size < 2 * CHUNK || head.len() as u64 != CHUNK || tail.len() as u64 != CHUNK {
        return None;
    }
    let sum = |bytes: &[u8]| {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .fold(0u64, |acc, w| acc.wrapping_add(u64::from_le_bytes(*w)))
    };
    let h = size.wrapping_add(sum(head)).wrapping_add(sum(tail));
    Some(format!("{h:016x}"))
}

/// The hash of the file at `path` (its two ends read).
pub fn moviehash_file(path: &Path) -> std::io::Result<Option<String>> {
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    if size < 2 * CHUNK {
        return Ok(None);
    }
    let mut head = vec![0u8; CHUNK as usize];
    f.read_exact(&mut head)?;
    let mut tail = vec![0u8; CHUNK as usize];
    f.seek(SeekFrom::Start(size - CHUNK))?;
    f.read_exact(&mut tail)?;
    Ok(moviehash(size, &head, &tail))
}

/// The hash of a file of `size` bytes read through `r` (a torrent's stream: reading its ends
/// asks for those pieces first).
pub async fn moviehash_reader<R: AsyncRead + AsyncSeek + Unpin>(
    r: &mut R,
    size: u64,
) -> std::io::Result<Option<String>> {
    if size < 2 * CHUNK {
        return Ok(None);
    }
    let mut head = vec![0u8; CHUNK as usize];
    r.seek(SeekFrom::Start(0)).await?;
    r.read_exact(&mut head).await?;
    let mut tail = vec![0u8; CHUNK as usize];
    r.seek(SeekFrom::Start(size - CHUNK)).await?;
    r.read_exact(&mut tail).await?;
    Ok(moviehash(size, &head, &tail))
}
