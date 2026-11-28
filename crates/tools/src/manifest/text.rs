//! A playlist's text as yt-dlp's Python reads it: its lines, a tag's attributes, numbers,
//! RESOLUTION and CODECS, and its signs of DRM.

use super::*;

/// The lines of `text` as Python's `splitlines` makes them; None for characters it splits on
/// and Rust doesn't (or the other way), and for a playlist too long to be one.
pub(super) fn lines(text: &str) -> Option<Vec<&str>> {
    let odd = |c: char| {
        (c.is_ascii_control() && !matches!(c, '\t' | '\n' | '\r'))
            || matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}')
    };
    if text.chars().any(odd) {
        return None;
    }
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        out.push(&rest[..end]);
        let after = &rest[end..];
        rest = after
            .strip_prefix("\r\n")
            .or_else(|| after.strip_prefix('\r'))
            .or_else(|| after.strip_prefix('\n'))
            .unwrap_or(after);
        if out.len() > MAX_LINES {
            return None;
        }
    }
    Some(out)
}

/// A tag line's attributes as yt-dlp's `parse_m3u8_attributes` finds them, the whole line
/// searched for `KEY=VALUE` followed by a comma or the end (`[A-Z0-9-]+=("[^"]+"|[^",]+)(,|$)`,
/// quotes taken off), a later key winning. None for a line with too many.
pub(super) fn attributes(line: &str) -> Option<HashMap<String, String>> {
    let b = line.as_bytes();
    if b.len() > MAX_ATTRIBUTE_LINE {
        return None;
    }
    let mut out = HashMap::new();
    let mut found = 0;
    let mut i = 0;
    while i < b.len() {
        match attribute_at(b, i) {
            Some((key, value, end)) => {
                found += 1;
                if found > MAX_ATTRIBUTES {
                    return None;
                }
                out.insert(line[key].to_owned(), line[value].to_owned());
                i = end;
            }
            // No match can start inside the key run that just failed (its end and what follows
            // are the same from any of its letters): on after it.
            None => i = key_run_end(b, i).max(i + 1),
        }
    }
    Some(out)
}

/// Where the run of key characters (`[A-Z0-9-]`) starting at `i` ends.
fn key_run_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() && key_char(b[j]) {
        j += 1;
    }
    j
}

fn key_char(c: u8) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'-'
}

type Span = std::ops::Range<usize>;

/// The attribute the pattern matches at `i`: its key, its value and where the search goes on.
fn attribute_at(b: &[u8], i: usize) -> Option<(Span, Span, usize)> {
    let j = key_run_end(b, i);
    if j == i || b.get(j) != Some(&b'=') {
        return None;
    }
    let v = j + 1;
    // The comma or the end after a value at `from..to`.
    let ends = |from: usize, to: usize, next: usize| match b.get(next) {
        None => Some((i..j, from..to, next)),
        Some(b',') => Some((i..j, from..to, next + 1)),
        _ => None,
    };
    if b.get(v) == Some(&b'"') {
        // `"[^"]+"`; failing that, `[^",]+` can't start on a quote either.
        let close = v + 1 + b[v + 1..].iter().position(|&c| c == b'"')?;
        if close == v + 1 {
            return None;
        }
        return ends(v + 1, close, close + 1);
    }
    let mut k = v;
    while k < b.len() && b[k] != b'"' && b[k] != b',' {
        k += 1;
    }
    if k == v {
        return None;
    }
    ends(v, k, k)
}

/// Python's `float()` of a value as yt-dlp's `float_or_none` takes it: `Ok(None)` when Python
/// can't read it either; `Err` for what Python reads and Rust doesn't (underscores between
/// digits, other scripts' digits), and for infinities and NaN, which nothing here mirrors.
pub(super) fn py_float(s: &str) -> Result<Option<f64>, Doubt> {
    let s = s.trim();
    if !s.is_ascii() || s.contains('_') {
        return Err(Doubt);
    }
    match s.parse::<f64>() {
        Ok(f) if f.is_finite() => Ok(Some(f)),
        Ok(_) => Err(Doubt),
        Err(_) => Ok(None),
    }
}

/// RESOLUTION's width and height as yt-dlp searches them (`(\d+)[xX](\d+)`); none when it
/// finds none.
pub(super) fn resolution(s: &str) -> Result<Option<(u32, u32)>, Doubt> {
    if !s.is_ascii() {
        return Err(Doubt);
    }
    let b = s.as_bytes();
    let digits = |from: usize| from + b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let x = digits(i);
        if matches!(b.get(x), Some(b'x' | b'X')) && b.get(x + 1).is_some_and(u8::is_ascii_digit) {
            let end = digits(x + 1);
            let width = s[i..x].parse().map_err(|_| Doubt)?;
            let height = s[x + 1..end].parse().map_err(|_| Doubt)?;
            return Ok(Some((width, height)));
        }
        i = x;
    }
    Ok(None)
}

/// CODECS as yt-dlp's `parse_codecs` reads it: (picture, sound), `none` for the one that isn't
/// there; None when it names nothing yt-dlp knows (both unknown). `Err` for what it reads into
/// more than that (HDR and subtitle codecs, which yt-dlp sorts and lists apart).
pub(super) fn codecs(s: Option<&str>) -> Result<Option<(String, String)>, Doubt> {
    let Some(s) = s else { return Ok(None) };
    if !s.is_ascii() {
        return Err(Doubt);
    }
    let split: Vec<&str> = s
        .trim()
        .trim_matches(',')
        .split(',')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .collect();
    const PICTURE: [&str; 16] = [
        "avc1", "avc2", "avc3", "avc4", "vp9", "vp8", "hev1", "hev2", "h263", "h264", "mp4v",
        "hvc1", "av1", "theora", "dvh1", "dvhe",
    ];
    const SOUND: [&str; 14] = [
        "flac", "mp4a", "opus", "vorbis", "mp3", "aac", "ac-4", "ac-3", "ec-3", "eac3", "dtsc",
        "dtse", "dtsh", "dtsl",
    ];
    let (mut picture, mut sound): (Option<String>, Option<String>) = (None, None);
    for codec in &split {
        // The name lowercased up to its first dot; zeros before a digit dropped to tell it
        // (`av01` is `av1`, `vp09.02` is `vp9.2`).
        let (head, tail) = codec.split_at(codec.find('.').unwrap_or(codec.len()));
        let full = format!("{}{tail}", head.to_ascii_lowercase());
        let parts: Vec<String> = no_leading_zeros(&full)
            .split('.')
            .map(str::to_owned)
            .collect();
        let kind = parts[0].as_str();
        if PICTURE.contains(&kind) {
            if picture.is_some() {
                continue;
            }
            let hdr = matches!(kind, "dvh1" | "dvhe")
                || (kind == "av1" && parts.get(3).map(String::as_str) == Some("10"))
                || (kind == "vp9" && parts.get(1).map(String::as_str) == Some("2"));
            if hdr {
                return Err(Doubt);
            }
            picture = Some(full);
        } else if SOUND.contains(&kind) {
            sound = sound.or(Some(full));
        } else if matches!(kind, "stpp" | "wvtt") {
            return Err(Doubt);
        }
    }
    Ok(match (picture, sound) {
        (None, None) if split.len() == 2 => Some((split[0].to_owned(), split[1].to_owned())),
        (None, None) => None,
        (p, s) => Some((
            p.unwrap_or_else(|| "none".into()),
            s.unwrap_or_else(|| "none".into()),
        )),
    })
}

/// Python's `re.sub(r'0+(?=\d)', '', s)`: runs of zeros before a digit taken out.
pub(super) fn no_leading_zeros(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'0' {
            // A run of zeros goes whole before a digit; before anything else all but its last
            // zero go (that one is the digit the others are before).
            let run = b[i..].iter().take_while(|&&c| c == b'0').count();
            if !b.get(i + run).is_some_and(u8::is_ascii_digit) {
                out.push('0');
            }
            i += run;
            continue;
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

/// Whether the master's text says DRM: yt-dlp's own signs of it (FairPlay, PlayReady, Flash
/// Access, which it drops the formats for), and any key that isn't plain AES-128 (`SAMPLE-AES`,
/// or a key format other than `identity`), in a key or a session key.
pub(super) fn drm(text: &str, lines: &[&str]) -> bool {
    [
        "skd://",
        "com.apple.streamingkeydelivery",
        "com.microsoft.playready",
        "#EXT-X-FAXS-CM:",
    ]
    .iter()
    .any(|s| text.contains(s))
        || lines
            .iter()
            .filter(|l| l.starts_with("#EXT-X-KEY:") || l.starts_with("#EXT-X-SESSION-KEY:"))
            .any(|l| {
                let Some(a) = attributes(l) else { return true };
                a.get("METHOD").is_some_and(|m| m.starts_with("SAMPLE-AES"))
                    || a.get("KEYFORMAT").is_some_and(|f| f != "identity")
            })
}
