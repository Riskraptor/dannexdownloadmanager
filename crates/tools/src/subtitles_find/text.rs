//! A subtitle file's bytes as UTF-8 text, and its format. Many are in a legacy encoding
//! (Windows-1252, -1250, -1256, ISO-8859-x, GB18030, Big5, Shift_JIS...): a byte-order mark says
//! which when there is one; UTF-8 that reads as such stays; anything else is guessed by
//! `chardetng` with the language's country as its hint. Only SubRip, ASS/SSA and WebVTT are
//! accepted: anything else (a web page, another format, a program) is refused.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

use super::{Problem, langs};

/// The formats kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Srt,
    Ass,
    Vtt,
}

impl Format {
    /// The file extension it is written with.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Srt => "srt",
            Format::Ass => "ass",
            Format::Vtt => "vtt",
        }
    }
}

/// UTF-16 without a byte-order mark: most of one side's bytes are zero (Latin text).
fn utf16_without_bom(b: &[u8]) -> Option<&'static Encoding> {
    let n = b.len().min(4096) & !1;
    if n < 16 {
        return None;
    }
    let even = b[..n].iter().step_by(2).filter(|&&x| x == 0).count();
    let odd = b[1..n].iter().step_by(2).filter(|&&x| x == 0).count();
    let half = n / 2;
    if odd * 10 > half * 6 && even * 10 < half {
        Some(UTF_16LE)
    } else if even * 10 > half * 6 && odd * 10 < half {
        Some(UTF_16BE)
    } else {
        None
    }
}

/// `bytes` as text: its byte-order mark's encoding, UTF-8 when it is valid UTF-8, else the one
/// guessed for `lang` (a subtitle language's code). Line ends become `\n`; NULs go.
pub fn decode(bytes: &[u8], lang: Option<&str>) -> String {
    let enc = if let Some((enc, _)) = Encoding::for_bom(bytes) {
        enc
    } else if let Some(enc) = utf16_without_bom(bytes) {
        enc
    } else if std::str::from_utf8(bytes).is_ok() {
        UTF_8
    } else {
        // A subtitle file runs no script: ISO-2022-JP may be guessed (Japanese ones use it).
        let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
        d.feed(bytes, true);
        let tld = lang.map(langs::tld);
        d.guess(tld.map(str::as_bytes), chardetng::Utf8Detection::Deny)
    };
    let (text, _, _) = enc.decode(bytes);
    let mut s = text.replace("\r\n", "\n").replace('\r', "\n");
    s.retain(|c| c != '\0');
    s.trim_start_matches('\u{feff}').to_owned()
}

/// "00:01:02,345 --> 00:01:04,000" (a SubRip cue's times; WebVTT's too, with a dot).
fn is_cue_times(line: &str) -> bool {
    let Some((a, b)) = line.split_once("-->") else {
        return false;
    };
    let time = |t: &str| {
        let t = t.trim();
        let t = t.split_whitespace().next().unwrap_or_default();
        let parts: Vec<&str> = t.split([':', ',', '.']).collect();
        (parts.len() == 4 || parts.len() == 3)
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    time(a) && time(b)
}

/// What `text` is, when it is one of the formats kept.
pub fn format_of(text: &str) -> Option<Format> {
    let head = text.trim_start();
    let lower: String = head
        .chars()
        .take(512)
        .collect::<String>()
        .to_ascii_lowercase();
    if lower.starts_with("<!doctype") || lower.starts_with("<html") || lower.starts_with("<?xml") {
        return None;
    }
    if head.starts_with("WEBVTT") {
        return Some(Format::Vtt);
    }
    if head.contains("[Script Info]") && (head.contains("[Events]") || head.contains("\nDialogue:"))
    {
        return Some(Format::Ass);
    }
    // A cue's times within its first lines (a few lines of notes may come first).
    let cues = text
        .lines()
        .take(4000)
        .filter(|l| is_cue_times(l))
        .take(2)
        .count();
    (cues >= 1).then_some(Format::Srt)
}

/// Control characters other than tabs and line ends: a binary file, not text.
fn looks_binary(text: &str) -> bool {
    let sample: Vec<char> = text.chars().take(8192).collect();
    let bad = sample
        .iter()
        .filter(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        .count();
    bad * 50 > sample.len().max(1)
}

/// `bytes` as subtitle text in `lang`, or why not.
pub(super) fn subtitle_text(bytes: &[u8], lang: &str) -> Result<(String, Format), Problem> {
    if bytes.len() as u64 > super::MAX_FILE {
        return Err(Problem::TooBig);
    }
    let text = decode(bytes, Some(lang));
    if looks_binary(&text) {
        return Err(Problem::NotSubtitle);
    }
    let format = format_of(&text).ok_or(Problem::NotSubtitle)?;
    Ok((text, format))
}
