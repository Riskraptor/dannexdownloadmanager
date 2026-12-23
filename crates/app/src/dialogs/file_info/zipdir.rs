//! A ZIP archive's list of files read from its end, as Download File Info's Preview fetches it
//! before the archive downloads: the end of central directory record (its ZIP64 form too), then
//! the central directory. Bytes in, entries out: no network, no disk (the Preview's own part
//! asks the server for the ranges, `preview`).

/// How much of the archive's end holds its end record wherever it is: the record (22 bytes) and
/// the longest comment a ZIP may have after it.
pub(crate) const TAIL: u64 = 22 + 0xFFFF;
/// The largest central directory read (about a quarter of a million files): a larger one, or a
/// broken size, isn't fetched.
pub const MAX_DIRECTORY: u64 = 32 << 20;
/// The most entries listed (the window lists what it can show, not millions).
pub(crate) const MAX_ENTRIES: usize = 250_000;
/// The ZIP64 end record's length, as fetched when it lies before the tail.
pub(crate) const ZIP64_RECORD: u64 = 56;

const SIG_END: u32 = 0x0605_4b50;
const SIG_LOCATOR: u32 = 0x0706_4b50;
const SIG_ZIP64_END: u32 = 0x0606_4b50;
const SIG_ENTRY: u32 = 0x0201_4b50;

/// One file (or folder) of the archive, as its central directory lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// Its path in the archive, `/`-separated (`photos/2026/beach.jpg`; a folder ends in `/`).
    pub name: String,
    pub size: u64,
    /// What it takes in the archive (compressed).
    pub packed: u64,
    /// Where it starts in the archive: some files can be fetched without the rest.
    pub at: u64,
    pub folder: bool,
    /// Encrypted: a password opens it.
    pub locked: bool,
    /// Its date as the archive says (local time, to the even second), when it says a real one.
    pub modified: Option<chrono::NaiveDateTime>,
}

/// Where the central directory is, and how many entries it says it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Directory {
    pub offset: u64,
    pub size: u64,
    pub entries: u64,
}

/// What the archive's end said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Found(Directory),
    /// A ZIP64 archive whose ZIP64 end record starts at this offset, before the bytes read: it
    /// is fetched ([`ZIP64_RECORD`] bytes) and read with [`zip64_record`].
    Zip64At(u64),
}

/// Why no list came of the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZipError {
    /// No end record: not a ZIP archive, or a damaged one.
    NotZip,
    /// An archive in several parts (`.z01`, `.z02`, ...): its list is in the last part.
    Split,
    /// Its central directory is larger than [`MAX_DIRECTORY`].
    TooLarge,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8).map(|s| {
        let mut a = [0; 8];
        a.copy_from_slice(s);
        u64::from_le_bytes(a)
    })
}

/// The end of central directory record in `tail`, the archive's last bytes, which start at
/// offset `tail_at` of the archive. The last record whose comment fits in what follows it (a
/// record's signature inside a comment is not the record).
pub(crate) fn end(tail: &[u8], tail_at: u64) -> Result<End, ZipError> {
    if tail.len() < 22 {
        return Err(ZipError::NotZip);
    }
    let at = (0..=tail.len() - 22)
        .rev()
        .find(|&i| {
            u32_at(tail, i) == Some(SIG_END)
                && u16_at(tail, i + 20).is_some_and(|c| i + 22 + c as usize <= tail.len())
        })
        .ok_or(ZipError::NotZip)?;
    let field16 = |k| u16_at(tail, at + k).unwrap_or(0);
    let field32 = |k| u32_at(tail, at + k).unwrap_or(0);
    let (disk, dir_disk) = (field16(4), field16(6));
    let (entries, size, offset) = (field16(10), field32(12), field32(16));
    let zip64 = entries == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF;
    if !zip64 {
        if disk != 0 || dir_disk != 0 {
            return Err(ZipError::Split);
        }
        return Ok(End::Found(Directory {
            offset: offset.into(),
            size: size.into(),
            entries: entries.into(),
        }));
    }
    // ZIP64: the locator, 20 bytes before the record, says where the ZIP64 end record is.
    let locator = at.checked_sub(20).ok_or(ZipError::NotZip)?;
    if u32_at(tail, locator) != Some(SIG_LOCATOR) {
        return Err(ZipError::NotZip);
    }
    if u32_at(tail, locator + 16).is_some_and(|disks| disks > 1) {
        return Err(ZipError::Split);
    }
    let record = u64_at(tail, locator + 8).ok_or(ZipError::NotZip)?;
    match record.checked_sub(tail_at) {
        Some(i) if (i + ZIP64_RECORD) as usize <= tail.len() => {
            zip64_record(&tail[i as usize..]).map(End::Found)
        }
        _ => Ok(End::Zip64At(record)),
    }
}

/// The ZIP64 end of central directory record, `rec` starting at its signature.
pub(crate) fn zip64_record(rec: &[u8]) -> Result<Directory, ZipError> {
    if u32_at(rec, 0) != Some(SIG_ZIP64_END) {
        return Err(ZipError::NotZip);
    }
    if u32_at(rec, 16).is_some_and(|d| d != 0) || u32_at(rec, 20).is_some_and(|d| d != 0) {
        return Err(ZipError::Split);
    }
    match (u64_at(rec, 32), u64_at(rec, 40), u64_at(rec, 48)) {
        (Some(entries), Some(size), Some(offset)) => Ok(Directory {
            offset,
            size,
            entries,
        }),
        _ => Err(ZipError::NotZip),
    }
}

/// Whether a directory of `dir` lies within the `len` bytes read from offset `at`: its bytes
/// there, without another request.
pub(crate) fn within(dir: &Directory, at: u64, len: usize) -> Option<std::ops::Range<usize>> {
    let start = dir.offset.checked_sub(at)?;
    let end = start.checked_add(dir.size)?;
    (end <= len as u64).then_some(start as usize..end as usize)
}

/// The central directory's entries (`dir`, its bytes), at most [`MAX_ENTRIES`]. A directory
/// that ends early lists what it had; one with nothing it can read, when it said it had some,
/// is no archive's.
pub(crate) fn entries(dir: &[u8], said: u64) -> Result<Vec<Entry>, ZipError> {
    let mut out = Vec::new();
    let mut at = 0;
    while out.len() < MAX_ENTRIES && u32_at(dir, at) == Some(SIG_ENTRY) {
        let Some(entry) = entry_at(dir, at) else {
            break;
        };
        out.push(entry.0);
        at = entry.1;
    }
    if out.is_empty() && said > 0 {
        return Err(ZipError::NotZip);
    }
    Ok(out)
}

/// The entry whose header starts at `at`, and where the next one starts.
fn entry_at(dir: &[u8], at: usize) -> Option<(Entry, usize)> {
    let flags = u16_at(dir, at + 8)?;
    let (time, date) = (u16_at(dir, at + 12)?, u16_at(dir, at + 14)?);
    let mut packed = u64::from(u32_at(dir, at + 20)?);
    let mut size = u64::from(u32_at(dir, at + 24)?);
    let name_len = u16_at(dir, at + 28)? as usize;
    let extra_len = u16_at(dir, at + 30)? as usize;
    let comment_len = u16_at(dir, at + 32)? as usize;
    let name_at = at + 46;
    let raw = dir.get(name_at..name_at + name_len)?;
    let extra = dir.get(name_at + name_len..name_at + name_len + extra_len)?;
    let mut place = u64::from(u32_at(dir, at + 42)?);
    let next = name_at + name_len + extra_len + comment_len;
    if next > dir.len() {
        return None;
    }
    // ZIP64's sizes and place, in its extra field, for those the header left at 0xFFFFFFFF (in
    // order).
    let mut i = 0;
    while i + 4 <= extra.len() {
        let (id, len) = (u16_at(extra, i)?, u16_at(extra, i + 2)? as usize);
        let body = extra.get(i + 4..i + 4 + len)?;
        if id == 0x0001 {
            let mut k = 0;
            if size == 0xFFFF_FFFF {
                size = u64_at(body, k).unwrap_or(size);
                k += 8;
            }
            if packed == 0xFFFF_FFFF {
                packed = u64_at(body, k).unwrap_or(packed);
                k += 8;
            }
            if place == 0xFFFF_FFFF {
                place = u64_at(body, k).unwrap_or(place);
            }
        }
        i += 4 + len;
    }
    let name = decode_name(raw, flags & 0x0800 != 0).replace('\\', "/");
    let folder = name.ends_with('/');
    Some((
        Entry {
            name,
            size,
            packed,
            at: place,
            folder,
            locked: flags & 1 != 0,
            modified: dos_time(date, time),
        },
        next,
    ))
}

/// A name as the archive wrote it: UTF-8 when it says so (or when the bytes are, as many tools
/// write without saying), else the old DOS code page (437) ZIP's names default to.
pub(crate) fn decode_name(raw: &[u8], utf8: bool) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_owned(),
        Err(_) if utf8 => String::from_utf8_lossy(raw).into_owned(),
        Err(_) => raw
            .iter()
            .map(|&b| match b {
                0..=0x7F => b as char,
                _ => CP437_HIGH.chars().nth((b - 0x80) as usize).unwrap_or('?'),
            })
            .collect(),
    }
}

/// Code page 437's characters for bytes 0x80 to 0xFF.
pub(crate) const CP437_HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// A DOS date and time (ZIP's), when they are a real one.
pub(crate) fn dos_time(date: u16, time: u16) -> Option<chrono::NaiveDateTime> {
    let day = chrono::NaiveDate::from_ymd_opt(
        1980 + i32::from(date >> 9),
        u32::from((date >> 5) & 0x0F),
        u32::from(date & 0x1F),
    )?;
    day.and_hms_opt(
        u32::from(time >> 11),
        u32::from((time >> 5) & 0x3F),
        u32::from(time & 0x1F) * 2,
    )
}

/// What the list adds up to: its files, the folders they are in, their size unpacked and in the
/// archive, and how many a password opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub files: usize,
    pub folders: usize,
    pub size: u64,
    pub packed: u64,
    pub locked: usize,
}

pub(crate) fn totals(entries: &[Entry]) -> Totals {
    let mut folders = std::collections::HashSet::new();
    let mut t = Totals::default();
    for e in entries {
        // Every folder a path goes through, listed or not (many archives list only files).
        let path = e.name.trim_end_matches('/');
        let mut cut = path.len();
        if e.folder {
            folders.insert(path);
        }
        while let Some(i) = path[..cut].rfind('/') {
            folders.insert(&path[..i]);
            cut = i;
        }
        if !e.folder {
            t.files += 1;
            t.size = t.size.saturating_add(e.size);
            t.packed = t.packed.saturating_add(e.packed);
            t.locked += usize::from(e.locked);
        }
    }
    folders.remove("");
    t.folders = folders.len();
    t
}
