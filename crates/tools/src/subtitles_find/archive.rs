//! What a provider sends, unpacked: a zip's subtitle file (the one for the episode wanted, in a
//! season pack), a gzip's contents, or the file itself. Only a subtitle file's bytes are read
//! out, within a size limit; nothing is written or run, and an archive of anything else is
//! refused.

use std::io::Read;

use super::Problem;

/// The most a provider's answer may be (a season pack's zip).
pub const MAX_DOWNLOAD: u64 = 16 << 20;
/// The most a subtitle file may be (an ASS file with styles runs to a few MB at most).
pub const MAX_FILE: u64 = 8 << 20;
/// The most entries a zip is looked through.
const MAX_ENTRIES: usize = 500;

/// The subtitle extensions taken out of an archive.
const TAKEN: &[&str] = &["srt", "ass", "ssa", "vtt"];

fn taken(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| TAKEN.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Read at most `MAX_FILE` bytes of `r`; more is refused.
fn read_limited(r: impl Read) -> Result<Vec<u8>, Problem> {
    let mut out = Vec::new();
    r.take(MAX_FILE + 1)
        .read_to_end(&mut out)
        .map_err(|_| Problem::NotSubtitle)?;
    if out.len() as u64 > MAX_FILE {
        return Err(Problem::TooBig);
    }
    Ok(out)
}

/// How well an entry's name fits: the episode wanted named in it first, then the larger file.
fn fits(name: &str, episode: Option<(u32, u32)>) -> u32 {
    let Some((s, e)) = episode else { return 0 };
    let lower = name.to_ascii_lowercase();
    let marks = [
        format!("s{s:02}e{e:02}"),
        format!("s{s}e{e:02}"),
        format!("{s}x{e:02}"),
        format!("e{e:02}"),
    ];
    match marks.iter().position(|m| {
        lower.match_indices(m.as_str()).any(|(i, _)| {
            // Not "e01" inside "e010".
            !lower[i + m.len()..].starts_with(|c: char| c.is_ascii_digit())
        })
    }) {
        Some(0..=2) => 2,
        Some(_) => 1,
        None => 0,
    }
}

/// The subtitle file in `bytes` (a zip, a gzip, or the file itself), and its name when an
/// archive gave one. `episode`: the one wanted from a season pack.
pub(super) fn unpack(
    bytes: &[u8],
    episode: Option<(u32, u32)>,
) -> Result<(Vec<u8>, Option<String>), Problem> {
    if bytes.len() as u64 > MAX_DOWNLOAD {
        return Err(Problem::TooBig);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return unzip(bytes, episode);
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let out = read_limited(flate2::read::GzDecoder::new(bytes))?;
        // A gzip of a zip (seen from some providers' archives) is a zip still.
        if out.starts_with(b"PK\x03\x04") {
            return unzip(&out, episode);
        }
        return Ok((out, None));
    }
    // Other archives (RAR, 7z) and programs are never subtitles.
    if bytes.starts_with(b"Rar!") || bytes.starts_with(b"7z\xbc\xaf") || bytes.starts_with(b"MZ") {
        return Err(Problem::NotSubtitle);
    }
    if bytes.len() as u64 > MAX_FILE {
        return Err(Problem::TooBig);
    }
    Ok((bytes.to_vec(), None))
}

fn unzip(bytes: &[u8], episode: Option<(u32, u32)>) -> Result<(Vec<u8>, Option<String>), Problem> {
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| Problem::NotSubtitle)?;
    let mut best: Option<(u32, u64, usize, String)> = None;
    for i in 0..zip.len().min(MAX_ENTRIES) {
        let Ok(f) = zip.by_index(i) else { continue };
        // A name that isn't UTF-8 (an old zip's code page) is read byte for byte.
        let name = f
            .name()
            .map(|n| n.into_owned())
            .unwrap_or_else(|_| String::from_utf8_lossy(f.name_raw()).into_owned());
        if f.is_dir() || f.encrypted() || !taken(&name) || f.size() > MAX_FILE {
            continue;
        }
        let key = (fits(&name, episode), f.size());
        if best.as_ref().is_none_or(|b| key > (b.0, b.1)) {
            best = Some((key.0, key.1, i, name));
        }
    }
    let (_, _, i, name) = best.ok_or(Problem::NotSubtitle)?;
    let f = zip.by_index(i).map_err(|_| Problem::NotSubtitle)?;
    let out = read_limited(f)?;
    // Only the name's last part: a zip's folders are never followed.
    let short = name.rsplit(['/', '\\']).next().unwrap_or(&name).to_owned();
    Ok((out, Some(short)))
}
