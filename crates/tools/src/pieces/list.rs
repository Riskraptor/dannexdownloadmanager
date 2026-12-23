//! A stream's pieces listed: an HLS media playlist read as yt-dlp's hlsnative reads it, DASH's
//! as yt-dlp lists them.

use super::*;

/// An attribute list (`METHOD=AES-128,URI="k.bin",IV=0x01`): names and values, quotes taken off.
pub(crate) fn attributes(s: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let Some((name, after)) = rest.split_once('=') else {
            break;
        };
        let (value, next) = if let Some(q) = after.strip_prefix('"') {
            match q.split_once('"') {
                Some((v, n)) => (v, n.trim_start_matches(',').trim_start()),
                None => (q, ""),
            }
        } else {
            match after.split_once(',') {
                Some((v, n)) => (v, n.trim_start()),
                None => (after, ""),
            }
        };
        out.insert(name.trim().to_ascii_uppercase(), value.trim().to_owned());
        rest = next;
    }
    out
}

/// An IV as the playlist writes it (`0x` and up to 32 hex digits), right-aligned in 16 bytes.
pub(crate) fn iv_of(s: &str) -> Option<[u8; 16]> {
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    if hex.is_empty() || hex.len() > 32 || !hex.is_ascii() {
        return None;
    }
    let padded = format!("{hex:0>32}");
    let mut iv = [0u8; 16];
    for (i, b) in iv.iter_mut().enumerate() {
        *b = u8::from_str_radix(&padded[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(iv)
}

/// The IV of the piece numbered `sequence` when the playlist gives none: 8 zero bytes, then the
/// number, big-endian (hlsnative's `struct.pack('>8xq', media_sequence)`).
pub(crate) fn sequence_iv(sequence: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&sequence.to_be_bytes());
    iv
}

/// `url` with yt-dlp's `extra_param_to_segment_url` (or `_key_url`) query added.
pub(crate) fn with_query(mut url: Url, extra: Option<&str>) -> Url {
    if let Some(extra) = extra.filter(|e| !e.is_empty()) {
        let query = match url.query() {
            Some(q) if !q.is_empty() => format!("{q}&{extra}"),
            _ => extra.to_owned(),
        };
        url.set_query(Some(&query));
    }
    url
}

/// An HLS media playlist's pieces, read as yt-dlp's hlsnative reads them: `#EXT-X-MAP`'s init
/// section first where it stands, each piece's key (`#EXT-X-KEY`, AES-128 or none) with its IV
/// (the playlist's, else the piece's sequence number), byte ranges (`#EXT-X-BYTERANGE`, an
/// offset left out following on from the range before), addresses taken from `base`, with
/// yt-dlp's extra queries for pieces and keys.
pub fn hls(
    text: &str,
    base: &Url,
    extra_query: Option<&str>,
    extra_key_query: Option<&str>,
) -> Result<Vec<Piece>, Unlisted> {
    let mut pieces = Vec::new();
    let mut sequence = 0u64;
    let mut key: Option<(Url, Option<[u8; 16]>)> = None;
    let mut range: Option<(u64, u64)> = None;
    let mut range_end = 0u64;
    let mut ms: Option<u32> = None;
    let mut ended = false;
    let join = |uri: &str| base.join(uri).ok();
    let key_for = |key: &Option<(Url, Option<[u8; 16]>)>, sequence: u64| {
        key.as_ref().map(|(uri, iv)| Key {
            uri: uri.clone(),
            iv: iv.unwrap_or_else(|| sequence_iv(sequence)),
        })
    };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !line.starts_with('#') {
            let url = join(line).ok_or(Unlisted::NoPieces)?;
            pieces.push(Piece {
                url: with_query(url, extra_query),
                range: range.take(),
                key: key_for(&key, sequence),
                ms: ms.take(),
            });
            sequence += 1;
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("#EXT-X-KEY:") {
            let a = attributes(v);
            match a.get("METHOD").map(String::as_str) {
                Some("NONE") => key = None,
                Some("AES-128") => {
                    let uri = a
                        .get("URI")
                        .and_then(|u| join(u))
                        .ok_or(Unlisted::NoPieces)?;
                    let iv = a.get("IV").and_then(|iv| iv_of(iv));
                    key = Some((with_query(uri, extra_key_query), iv));
                }
                other => return Err(Unlisted::Protected(other.unwrap_or("?").to_owned())),
            }
        } else if let Some(v) = line.strip_prefix("#EXT-X-MAP:") {
            let a = attributes(v);
            let url = a
                .get("URI")
                .and_then(|u| join(u))
                .ok_or(Unlisted::NoPieces)?;
            let part = a.get("BYTERANGE").and_then(|r| byte_range(r, 0));
            pieces.push(Piece {
                url: with_query(url, extra_query),
                range: part,
                key: key_for(&key, sequence),
                ms: None,
            });
        } else if let Some(v) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            if let Some(r) = byte_range(v, range_end) {
                // (`byte_range` checks that it has an end.)
                range_end = r.0 + r.1;
                range = Some(r);
            }
        } else if let Some(v) = line.strip_prefix("#EXTINF:") {
            // Seconds, then a title ("9.009,"); nonsense says nothing.
            let secs = v
                .split(',')
                .next()
                .and_then(|s| s.trim().parse::<f64>().ok());
            ms = secs
                .filter(|s| (0.0..86_400.0).contains(s))
                .map(|s| (s * 1000.0).round() as u32);
        } else if line.starts_with("#EXT-X-ENDLIST") {
            ended = true;
        } else if line.starts_with("#EXT-X-STREAM-INF") {
            return Err(Unlisted::NoPieces);
        }
    }
    if !ended {
        return Err(Unlisted::Live);
    }
    if pieces.is_empty() {
        return Err(Unlisted::NoPieces);
    }
    Ok(pieces)
}

/// `<length>[@<offset>]`: (offset, length), the offset `after` when left out. None for one that
/// ends past any file.
pub(crate) fn byte_range(s: &str, after: u64) -> Option<(u64, u64)> {
    let (len, at) = match s.trim().split_once('@') {
        Some((l, o)) => (l.trim().parse().ok()?, o.trim().parse().ok()?),
        None => (s.trim().parse().ok()?, after),
    };
    let (at, len): (u64, u64) = (at, len);
    at.checked_add(len).map(|_| (at, len))
}

/// A DASH format's pieces from yt-dlp (`fragments`, each its `url`, or a `path` from
/// `fragment_base_url`, with an optional `byte_range` {start, end} or `range` "a-b").
pub fn dash(format: &Value) -> Option<Vec<Piece>> {
    let base = format
        .get("fragment_base_url")
        .and_then(Value::as_str)
        .and_then(|b| Url::parse(b).ok());
    let fragments = format.get("fragments")?.as_array()?;
    let pieces: Option<Vec<Piece>> = fragments
        .iter()
        .map(|f| {
            let url = match f.get("url").and_then(Value::as_str) {
                Some(u) => Url::parse(u).ok()?,
                None => base.as_ref()?.join(f.get("path")?.as_str()?).ok()?,
            };
            let range = match (f.get("byte_range"), f.get("range").and_then(Value::as_str)) {
                (Some(r), _) => {
                    let start = r.get("start")?.as_u64()?;
                    let end = r.get("end")?.as_u64()?;
                    Some((start, end.checked_sub(start)?))
                }
                (None, Some(r)) => {
                    let (a, b) = r.split_once('-')?;
                    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
                    Some((a, b.checked_sub(a)?.checked_add(1)?))
                }
                (None, None) => None,
            };
            Some(Piece {
                url,
                range,
                key: None,
                ms: None,
            })
        })
        .collect();
    pieces.filter(|p| !p.is_empty())
}
