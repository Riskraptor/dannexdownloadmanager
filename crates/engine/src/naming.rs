//! Choosing the local file name for a download.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use percent_encoding::percent_decode_str;
use url::Url;

mod bare;
mod parts;
mod titles;
mod types;
pub use bare::{says_nothing, title_stem, without_count};
pub use parts::*;
pub use titles::nice_title;
pub use types::{ext_of_type, typed};

/// File name from `Content-Disposition`, else the last URL path segment, else `download`.
/// Always safe to use as a single path component on Windows and Unix.
pub fn file_name(content_disposition: Option<&str>, url: &Url) -> String {
    let from_url = || {
        url.path_segments()
            .and_then(|mut s| s.next_back())
            .map(|s| percent_decode_str(s).decode_utf8_lossy().into_owned())
    };
    let name = content_disposition
        .and_then(disposition_name)
        .or_else(from_url)
        .unwrap_or_default();
    // A header may carry a path; keep only its last component.
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    sanitize(name)
}

/// The file name a `Content-Disposition` value suggests (RFC 6266), read as browsers do:
/// `filename*` (RFC 8187: `charset'language'percent-encoded`, UTF-8 or ISO-8859-1) wins over
/// `filename`, which is only the fallback for clients that can't decode it. A plain
/// `filename` is unquoted (with `\` escapes), and percent-encoded UTF-8 in it is decoded, as
/// Chromium does. Not sanitized.
pub fn disposition_name(value: &str) -> Option<String> {
    let params = disposition_params(value);
    let param = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    };
    // An empty `filename*` doesn't hide the plain name.
    let given = |n: &String| !n.trim().is_empty();
    let extended = param("filename*").and_then(decode_extended).filter(given);
    let plain = || param("filename").map(decode_plain).filter(given);
    extended.or_else(plain)
}

/// The `name=value` parameters after the disposition type, values unquoted. A quoted value may
/// hold `;` and `\"`. Parameters without a type before them (`filename=x`, seen in the wild)
/// count too.
fn disposition_params(value: &str) -> Vec<(String, String)> {
    let rest = match value.split_once(';') {
        Some((kind, _)) if kind.contains('=') => value,
        Some((_, rest)) => rest,
        None if value.contains('=') => value,
        None => "",
    };
    let mut out = Vec::new();
    let mut it = rest.chars().peekable();
    while it.peek().is_some() {
        let mut name = String::new();
        for c in it.by_ref() {
            match c {
                '=' => break,
                ';' => name.clear(), // a parameter without a value
                c => name.push(c),
            }
        }
        while it.next_if(|c| c.is_whitespace()).is_some() {}
        let mut value = String::new();
        if it.next_if_eq(&'"').is_some() {
            while let Some(c) = it.next() {
                match c {
                    '\\' => value.extend(it.next()),
                    '"' => break,
                    c => value.push(c),
                }
            }
            // Anything after the closing quote, up to the next parameter, is not part of it.
            for c in it.by_ref() {
                if c == ';' {
                    break;
                }
            }
        } else {
            for c in it.by_ref() {
                if c == ';' {
                    break;
                }
                value.push(c);
            }
            value.truncate(value.trim_end().len());
        }
        let name = name.trim();
        if !name.is_empty() {
            out.push((name.to_owned(), value));
        }
    }
    out
}

/// `UTF-8''na%C3%AFve.txt` → `naïve.txt` (RFC 8187). Charsets other than UTF-8 and
/// ISO-8859-1 (and its subset US-ASCII) are refused, like bytes that aren't valid UTF-8: the
/// plain `filename` is used instead.
fn decode_extended(v: &str) -> Option<String> {
    let mut parts = v.splitn(3, '\'');
    let (charset, _language, encoded) = (parts.next()?, parts.next()?, parts.next()?);
    let bytes: Vec<u8> = percent_decode_str(encoded.trim()).collect();
    match charset.trim().to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => String::from_utf8(bytes).ok(),
        "iso-8859-1" | "iso_8859-1" | "latin1" | "us-ascii" => {
            Some(bytes.into_iter().map(char::from).collect())
        }
        _ => None,
    }
}

/// A plain `filename` as given, or decoded when it is percent-encoded UTF-8 (`My%20Report.pdf`),
/// as Chrome and Firefox do: every `%` in it begins an escape (`50% off.zip` stays as it is).
fn decode_plain(v: &str) -> String {
    let escapes = v.split('%').skip(1).all(|after| {
        let hex = after.as_bytes().get(..2);
        hex.is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
    });
    if v.contains('%')
        && escapes
        && let Ok(decoded) = percent_decode_str(v).decode_utf8()
    {
        return decoded.into_owned();
    }
    v.to_owned()
}

/// Make `name` a valid single file name on Windows (the strictest target). Invisible format
/// characters are dropped: a right-to-left override shows `invoice\u{202E}fdp.exe` as
/// "invoiceexe.pdf".
pub fn sanitize(name: &str) -> String {
    sanitize_within(name, clamp)
}

/// [`sanitize`] for a name nothing is added to (a file out of an archive): as long as the disk
/// takes it, not cut to leave room for a part file's ending.
pub fn sanitize_whole(name: &str) -> String {
    sanitize_within(name, |s| clamp_by(s, NAME_LIMIT, name_units))
}

/// The longest file name the disks of this system take, in [`name_units`].
pub const NAME_LIMIT: usize = 255;

/// How long `name` is to the system's disks: in bytes on Linux, in UTF-16 units elsewhere.
pub fn name_units(name: &str) -> usize {
    if cfg!(target_os = "linux") {
        name.len()
    } else {
        name.encode_utf16().count()
    }
}

fn sanitize_within(name: &str, clamp: impl Fn(&str) -> String) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !is_format_char(*c))
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    usable(clamp(cleaned.trim().trim_end_matches(['.', ' '])))
}

/// `name` as a file can be called: never empty, never one of Windows' devices.
fn usable(name: String) -> String {
    if name.is_empty() {
        return "download".to_owned();
    }
    if is_windows_reserved(&name) {
        return format!("_{name}");
    }
    name
}

/// Whether `name` (with or without an extension) names one of Windows' reserved DOS devices
/// (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0`–`COM9`, `LPT0`–`LPT9`, and the
/// superscripted `COM¹`–`COM³` / `LPT¹`–`LPT³`).
pub fn is_windows_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.chars().count() == 4
        && stem
            .chars()
            .nth(3)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³')))
}

/// Unicode's format characters (general category Cf): bidirectional marks, embeddings,
/// overrides and isolates, zero-width spaces and joiners, the byte order mark, the soft
/// hyphen, invisible operators, tags.
pub fn is_format_char(c: char) -> bool {
    matches!(c,
        '\u{AD}'
        | '\u{600}'..='\u{605}'
        | '\u{61C}'
        | '\u{6DD}'
        | '\u{70F}'
        | '\u{890}'..='\u{891}'
        | '\u{8E2}'
        | '\u{180E}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206F}'
        | '\u{FEFF}'
        | '\u{FFF9}'..='\u{FFFB}'
        | '\u{110BD}'
        | '\u{110CD}'
        | '\u{13430}'..='\u{1343F}'
        | '\u{1BCA0}'..='\u{1BCA3}'
        | '\u{1D173}'..='\u{1D17A}'
        | '\u{E0001}'
        | '\u{E0020}'..='\u{E007F}'
    )
}

/// Longest file name we create, in the units the system counts ([`units`]): NTFS allows 255, and
/// the part file adds ".ddm.part" (9) and a duplicate may add " (NNN)" (6). The extension is kept.
const MAX_NAME: usize = 230;
/// The longest name the system takes at all.
const SYSTEM_NAME: usize = 255;

/// Longest full path we create, in UTF-16 units. On Windows: `MAX_PATH` (260) without the
/// terminating NUL, so Explorer and other programs can still open the file.
#[cfg(windows)]
const MAX_PATH_LEN: usize = 259;
#[cfg(not(windows))]
const MAX_PATH_LEN: usize = 4095;
/// What our files add to a destination: ".ddm.part" / ".ddm.json".
const SIDECAR: usize = 9;
/// What a duplicate's number adds: " (NNN)".
const DUPLICATE: usize = 6;
/// What a video's pieces add to its name while they come, in place of its extension: the format,
/// the piece's number (".fhls-audio-english-160k.webm.part-Frag10000.part").
const PIECE: usize = 48;
/// Shortest name worth making when a deep folder leaves little room.
const MIN_NAME: usize = 20;

/// How long `s` is as the system's limit on a name counts it: bytes on Linux and Android, UTF-16
/// units on Windows and macOS.
fn units(s: &str) -> usize {
    if cfg!(any(target_os = "linux", target_os = "android")) {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

fn utf16_len(s: &std::ffi::OsStr) -> usize {
    s.to_string_lossy().encode_utf16().count()
}

/// Whether `dest` and the part and state files beside it stay within the limits on a path and
/// on a name.
pub fn path_fits(dest: &Path) -> bool {
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    utf16_len(dest.as_os_str()) + SIDECAR <= MAX_PATH_LEN && units(&name) + SIDECAR <= SYSTEM_NAME
}

/// `name`, shortened (keeping the extension) so that `dir/name`, its part and state files and a
/// duplicate's number stay within the path limit. None when `dir` alone leaves too little room.
pub fn fit_name(dir: &Path, name: &str) -> Option<String> {
    let room = MAX_PATH_LEN.checked_sub(utf16_len(dir.as_os_str()) + 1 + SIDECAR + DUPLICATE)?;
    (room >= MIN_NAME).then(|| clamp_to(name, room.min(MAX_NAME)))
}

/// [`fit_name`] for a video, with room for what its pieces add to the name while they come
/// ([`PIECE`]): "No such file or directory" otherwise, at 0 %. A folder that leaves no such room
/// keeps the name as [`fit_name`] gives it.
fn fit_video(dir: &Path, name: &str) -> String {
    let used = utf16_len(dir.as_os_str()) + 1 + PIECE + DUPLICATE;
    match MAX_PATH_LEN.checked_sub(used).filter(|r| *r >= MIN_NAME) {
        Some(room) => clamp_to(name, room.min(SYSTEM_NAME - PIECE - DUPLICATE)),
        None => fitted(dir, name),
    }
}

/// Where a new download named `name` goes in `dir`: the name shortened to fit the path limit
/// (`fit_name`, keeping the extension), then numbered if taken (`unique_path`). A folder too
/// deep for any name keeps it whole, and the download says the path is too long. A name from a
/// long address (a token hundreds of characters long, #28) no longer fails the download.
pub fn destination(dir: &Path, name: &str) -> PathBuf {
    unique_path(dir, &fitted(dir, name))
}

/// `destination` before the folder is looked at: the name fitted to the path limit, not yet
/// numbered. What a window shows while the disk is asked (a sleeping drive or a network folder
/// can take seconds to answer, #743); a download started there is numbered on if the name is
/// taken by then ([`crate::Destination::Free`]). Never touches the disk.
pub fn guess(dir: &Path, name: &str) -> PathBuf {
    dir.join(fitted(dir, name))
}

/// `name` fitted to `dir` (`fit_name`), kept whole when `dir` leaves too little room.
fn fitted(dir: &Path, name: &str) -> String {
    fit_name(dir, name).unwrap_or_else(|| name.to_owned())
}

/// `destination` for a download whose helper picks the extension and takes any `<stem>.*` it
/// finds as its own (a video: yt-dlp reuses a file of the stem already there, and after an
/// MP3's conversion deletes it, #32). The stem is numbered on until no file in `dir` starts
/// with it and a dot, letter case aside, and `in_use` (the other downloads' stems in `dir`)
/// says no.
pub fn stem_destination(dir: &Path, name: &str, in_use: impl Fn(&str) -> bool) -> PathBuf {
    stem_destination_among(dir, name, &names_in(dir), in_use)
}

/// The names of the files and folders in `dir`, lowercase; none when it can't be read. What
/// [`stem_destination_among`] takes, read where a wait for the disk holds nothing up (a sleeping
/// drive or a network folder can take seconds to answer, #743).
pub fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

/// [`stem_destination`] with `dir`'s names read already (`there`, [`names_in`]): the same rule,
/// never touching the disk.
pub fn stem_destination_among(
    dir: &Path,
    name: &str,
    there: &[String],
    in_use: impl Fn(&str) -> bool,
) -> PathBuf {
    let name = fit_video(dir, name);
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name.as_str(), ""),
    };
    let free = |s: &str| {
        let prefix = format!("{}.", s.to_lowercase());
        let p = dir.join(format!("{s}{ext}"));
        !there
            .iter()
            .any(|n| n.starts_with(&prefix) || *n == s.to_lowercase())
            && !is_reserved(&p)
            && !in_use(s)
    };
    std::iter::once(stem.to_owned())
        .chain((1u32..).map(|n| format!("{stem} ({n})")))
        .find(|s| free(s))
        .map(|s| dir.join(format!("{s}{ext}")))
        .expect("unbounded search finds a free name")
}

/// [`stem_destination`] for many downloads into one folder (a playlist's videos, #69): the
/// folder is read once, not once a name, and each stem handed out counts as taken for the next.
/// The same rule: no file there starts with the stem and a dot (or is it), letter case aside,
/// and no other download there has it.
pub struct Stems {
    dir: PathBuf,
    /// Lowercase: every file name there, each of its prefixes before a dot, and the other
    /// downloads' stems.
    taken: HashSet<String>,
}

impl Stems {
    /// `in_use`: the stems of the other downloads into `dir`.
    pub fn new(dir: &Path, in_use: impl IntoIterator<Item = String>) -> Stems {
        Stems::among(dir, &names_in(dir), in_use)
    }

    /// [`Stems::new`] with `dir`'s names read already (`there`, lowercase: [`names_in`], read
    /// where a wait for the disk holds nothing up, #743): the same rule, never touching the disk.
    pub fn among(dir: &Path, there: &[String], in_use: impl IntoIterator<Item = String>) -> Stems {
        let mut taken = HashSet::new();
        for name in there {
            let name = name.to_lowercase();
            for (i, _) in name.match_indices('.') {
                taken.insert(name[..i].to_owned());
            }
            taken.insert(name);
        }
        taken.extend(in_use.into_iter().map(|s| s.to_lowercase()));
        Stems {
            dir: dir.to_owned(),
            taken,
        }
    }

    /// Where `name` goes: its stem, else numbered on (` (1)`, ` (2)`…).
    pub fn pick(&mut self, name: &str) -> PathBuf {
        let name = fit_video(&self.dir, name);
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 => (&name[..i], &name[i..]),
            _ => (name.as_str(), ""),
        };
        let s = std::iter::once(stem.to_owned())
            .chain((1u32..).map(|n| format!("{stem} ({n})")))
            .find(|s| {
                !self.taken.contains(&s.to_lowercase())
                    && !is_reserved(&self.dir.join(format!("{s}{ext}")))
            })
            .expect("unbounded search finds a free name");
        self.taken.insert(s.to_lowercase());
        self.dir.join(format!("{s}{ext}"))
    }
}

fn clamp(name: &str) -> String {
    clamp_to(name, MAX_NAME)
}

/// Where `name`'s extension begins (its dot), if it has one.
fn extension_at(name: &str) -> Option<usize> {
    let i = name.rfind('.')?;
    let ext = &name[i..];
    ((2..=16).contains(&units(ext)) && !ext.contains(' ')).then_some(i)
}

/// `name` in at most `max` ([`units`]), cut at the end of a word where one ends near enough, its
/// extension kept; what shortening leaves is still a file's name ([`usable`]).
fn clamp_to(name: &str, max: usize) -> String {
    clamp_by(name, max, |s| s.encode_utf16().count())
}

/// `name` cut to `max` as `len` counts, its extension kept.
fn clamp_by(name: &str, max: usize, len: fn(&str) -> usize) -> String {
    let name = name.trim_end_matches(['.', ' ']);
    if len(name) <= max {
        return name.to_owned();
    }
    let (stem, ext) = name.split_at(extension_at(name).filter(|i| *i > 0).unwrap_or(name.len()));
    let room = max.saturating_sub(len(ext));
    let mut end = 0;
    for (i, c) in stem.char_indices() {
        let next = i + c.len_utf8();
        if len(&stem[..next]) > room {
            break;
        }
        end = next;
    }
    let mut cut = &stem[..end];
    // Within a word: back to its beginning, unless that loses a fifth of the name.
    if !stem[end..].starts_with(' ')
        && let Some(word) = cut.rfind(' ')
        && len(&cut[word..]) * 5 <= room
    {
        cut = &cut[..word];
    }
    let kept = match cut.trim_end_matches(['.', ' ', ',', '-', '_']) {
        "" => format!("download{ext}"),
        stem => format!("{stem}{ext}"),
    };
    if len(&kept) > max {
        // No room for an extension.
        let fits = name.char_indices().map(|(i, _)| i).chain([name.len()]);
        let end = fits.take_while(|i| len(&name[..*i]) <= max).last();
        let cut = &name[..end.unwrap_or(0)];
        return cut.trim_end_matches(['.', ' ']).to_owned();
    }
    usable(kept.trim_end_matches(['.', ' ']).to_owned())
}

/// `dest` with `suffix` added to its whole name (`a.zip` + `.ddm.part`: `a.zip.ddm.part`).
pub fn beside(dest: &Path, suffix: &str) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// `dir/name`, or `dir/stem (N).ext` with the lowest N that is free — IDM's default for a
/// duplicate link is "add the duplicate with a numbered file name" (notes/ENGINE.md §6).
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let taken = |p: &Path| p.exists() || has_part(p) || is_reserved(p);
    let first = dir.join(name);
    if !taken(&first) {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1u32..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .expect("unbounded search finds a free name")
}

/// Destinations of downloads running in this process: one destination, one download.
fn active() -> &'static Mutex<HashSet<PathBuf>> {
    static ACTIVE: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    ACTIVE.get_or_init(Default::default)
}

/// Whether a download in this process has `p` ([`reserve`]).
pub fn is_reserved(p: &Path) -> bool {
    active().lock().unwrap().contains(p)
}

/// Holds a destination for one download; released when dropped.
#[derive(Debug)]
pub struct Reservation(PathBuf);

impl Drop for Reservation {
    fn drop(&mut self) {
        active().lock().unwrap().remove(&self.0);
    }
}

/// Reserve `dest` for one download. None when another download in this process has it.
pub fn reserve(dest: &Path) -> Option<Reservation> {
    active()
        .lock()
        .unwrap()
        .insert(dest.to_owned())
        .then(|| Reservation(dest.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #32: a video's stem is free for every extension, on disk (any letter case) and among
    /// the other downloads.
    #[test]
    fn a_stem_is_free_for_every_extension() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let none = |_: &str| false;
        assert_eq!(stem_destination(d, "Song.mp3", none), d.join("Song.mp3"));
        std::fs::write(d.join("song.M4A"), b"the user's").unwrap();
        assert_eq!(
            stem_destination(d, "Song.mp3", none),
            d.join("Song (1).mp3")
        );
        std::fs::write(d.join("Song (1).webm.part"), b"").unwrap();
        assert_eq!(
            stem_destination(d, "Song.mp3", none),
            d.join("Song (2).mp3")
        );
        // Another download in the list already has "Song (2)".
        assert_eq!(
            stem_destination(d, "Song.mp3", |s| s == "Song (2)"),
            d.join("Song (3).mp3")
        );
        // "Song extra.mp3" or "Songs.mp3" don't take "Song".
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("Song extra.mp3"), b"").unwrap();
        std::fs::write(other.path().join("Songs.m4a"), b"").unwrap();
        assert_eq!(
            stem_destination(other.path(), "Song.mp3", none),
            other.path().join("Song.mp3")
        );
    }

    /// #743: the folder read on its own (`names_in`, beside the window), then the stem picked
    /// from what it held without the disk: the same answers as `stem_destination`; a folder that
    /// isn't there holds nothing.
    #[test]
    fn a_stem_is_picked_from_a_folder_read_before() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("song.M4A"), b"the user's").unwrap();
        std::fs::write(d.join("Song (1).webm.part"), b"").unwrap();
        let there = names_in(d);
        // Written after the read: not seen, the answer is the folder as it was read.
        std::fs::write(d.join("Song (2).mp4"), b"").unwrap();
        let none = |_: &str| false;
        assert_eq!(
            stem_destination_among(d, "Song.mp3", &there, none),
            d.join("Song (2).mp3")
        );
        assert_eq!(
            stem_destination(d, "Song.mp3", none),
            d.join("Song (3).mp3")
        );
        assert_eq!(
            stem_destination_among(d, "Song.mp3", &there, |s| s == "Song (2)"),
            d.join("Song (3).mp3")
        );
        assert!(names_in(&d.join("not there")).is_empty());
        assert_eq!(
            stem_destination_among(&d.join("not there"), "Song.mp3", &[], none),
            d.join("not there").join("Song.mp3")
        );
    }

    /// #69: a playlist's names, the folder read once: the same rule as `stem_destination`, each
    /// name handed out taken for the next, and thousands quickly.
    #[test]
    fn many_stems_into_one_folder() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("song.M4A"), b"the user's").unwrap();
        std::fs::write(d.join("Song (1).webm.part"), b"").unwrap();
        std::fs::write(d.join("Songs.m4a"), b"").unwrap();
        let mut stems = Stems::new(d, ["Song (2)".to_owned()]);
        assert_eq!(stems.pick("Song.mp4"), d.join("Song (3).mp4"));
        assert_eq!(stems.pick("Song.mp4"), d.join("Song (4).mp4"));
        assert_eq!(stems.pick("Songs.mp3"), d.join("Songs (1).mp3"));
        assert_eq!(stems.pick("Song extra.mp4"), d.join("Song extra.mp4"));
        let t = std::time::Instant::now();
        for i in 0..5000 {
            stems.pick(&format!("Video {}.mp4", i % 2500));
        }
        assert_eq!(stems.pick("Video 7.mp4"), d.join("Video 7 (2).mp4"));
        assert!(
            t.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            t.elapsed()
        );
    }

    /// #743: a playlist's folder read where a wait holds nothing up (`names_in`), its names then
    /// picked without the disk (`Stems::among`): the same names as `Stems::new` gives, and a
    /// folder that isn't there (nothing read) numbers on only for the other downloads.
    #[test]
    fn many_stems_from_a_folder_read_before() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("song.M4A"), b"the user's").unwrap();
        std::fs::write(d.join("Song (1).webm.part"), b"").unwrap();
        let in_use = || ["Song (2)".to_owned()];
        let names = names_in(d);
        let (mut read, mut there) = (Stems::among(d, &names, in_use()), Stems::new(d, in_use()));
        for name in ["Song.mp4", "Song.mp4", "Other.mp3"] {
            assert_eq!(read.pick(name), there.pick(name));
        }
        // Written after the read: not known to it (the window picks from what was read).
        std::fs::write(d.join("Late.mp4"), b"").unwrap();
        assert_eq!(read.pick("Late.mp4"), d.join("Late.mp4"));
        let nowhere = d.join("not there");
        let mut none = Stems::among(&nowhere, &names_in(&nowhere), in_use());
        assert_eq!(none.pick("Song.mp4"), nowhere.join("Song.mp4"));
        assert_eq!(none.pick("Song (2).mp4"), nowhere.join("Song (2) (1).mp4"));
    }

    #[test]
    fn names_shrink_to_fit_a_deep_folder() {
        let deep = PathBuf::from(format!(r"C:\{}", "d".repeat(200)));
        let name = fit_name(&deep, &format!("{}.zip", "n".repeat(100))).unwrap();
        assert!(name.ends_with(".zip"), "{name}");
        let dest = deep.join(&name);
        assert!(path_fits(&dest));
        // Room for the duplicate's number too.
        assert!(utf16_len(dest.as_os_str()) + SIDECAR + DUPLICATE <= MAX_PATH_LEN);
        assert_eq!(
            fit_name(Path::new(r"C:\dl"), "a.zip").as_deref(),
            Some("a.zip")
        );
    }

    /// #28: a file host's address ends in a token of hundreds of characters; the download's
    /// path still fits Windows' limit, extension kept.
    #[test]
    fn a_token_named_download_fits_its_folder() {
        let dir = PathBuf::from(r"C:\Users\someone\Downloads");
        let token = format!("ag1.{}", "eyJhcyI6MTMzMTY5LCJjIjoiQU41WUMybVpz".repeat(12));
        let dest = destination(&dir, &sanitize(&token));
        assert!(path_fits(&dest), "{}", dest.display());
        assert_eq!(dest.parent(), Some(dir.as_path()));
        let named = destination(&dir, &format!("{}.zip", "x".repeat(300)));
        assert!(path_fits(&named) && named.extension().is_some_and(|e| e == "zip"));
        // A name the system takes no file of, in however short a folder.
        assert!(!path_fits(&Path::new("/").join("x".repeat(247))));
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_too_deep_for_any_name_is_refused() {
        let deeper = PathBuf::from(format!(r"C:\{}", "d".repeat(240)));
        assert_eq!(fit_name(&deeper, "a.zip"), None);
        assert!(!path_fits(&deeper.join("a-longer-file-name.zip")));
    }

    #[test]
    fn long_names_are_clamped_keeping_the_extension() {
        let long = format!("{}.mp4", "a".repeat(400));
        let s = sanitize(&long);
        assert!(s.encode_utf16().count() <= MAX_NAME);
        assert!(s.ends_with(".mp4"));
    }

    /// A long title is cut where a word ends; one without spaces anywhere.
    #[test]
    fn a_long_title_is_cut_at_a_word() {
        let title = format!("{}.mp4", "A walk through Lisbon at night ".repeat(12));
        let s = sanitize(&title);
        let stem = s.strip_suffix(".mp4").unwrap();
        assert!(units(&s) <= MAX_NAME && units(&s) > MAX_NAME - 20, "{s}");
        assert!(title.starts_with(&format!("{stem} ")), "{s}");
        assert_eq!(units(&sanitize(&"x".repeat(400))), MAX_NAME);
        // In the system's own units: 255 bytes on Linux, whatever the script.
        let name = sanitize(&format!("{}.mkv", "\u{6620}\u{753b}".repeat(200)));
        assert!(units(&name) <= MAX_NAME && name.ends_with(".mkv"));
    }

    /// Shortening can leave nothing, or a device's name: never a file's name.
    #[test]
    fn a_shortened_name_is_still_one() {
        let dir = Path::new("/d");
        let long = |start: &str| format!("{start}{}x.txt", ". ".repeat(200));
        assert_eq!(fit_name(dir, &long("con")).unwrap(), "_con.txt");
        assert_eq!(fit_name(dir, &long("")).unwrap(), "download.txt");
        assert_eq!(sanitize(&long("nul")), "_nul.txt");
        assert_eq!(sanitize(" . "), "download");
        assert_eq!(sanitize(".gitignore"), ".gitignore");
    }

    /// A video's pieces are named after it, with more added than DDM's own files get.
    #[test]
    fn a_videos_name_leaves_room_for_its_pieces() {
        let dir = PathBuf::from(r"C:\Users\someone\Downloads\Video");
        let title = format!("{}.mp4", "Full concert, remastered ".repeat(20));
        let picked = [
            stem_destination_among(&dir, &title, &[], |_| false),
            Stems::among(&dir, &[], []).pick(&title),
        ];
        for dest in picked {
            let piece = dest.with_extension("fhls-audio-english-160k.webm.part-Frag10000.part");
            assert!(utf16_len(piece.as_os_str()) <= MAX_PATH_LEN, "{piece:?}");
            assert!(units(&piece.file_name().unwrap().to_string_lossy()) <= 255);
            assert_eq!(dest.extension().unwrap(), "mp4");
        }
        let short = stem_destination_among(&dir, "Clip.mp4", &[], |_| false);
        assert_eq!(short, dir.join("Clip.mp4"));
    }

    #[test]
    fn fit_name_never_leaves_trailing_space_or_dot() {
        let dir = Path::new("/tmp/downloads");
        for raw in [
            "Folder. ".to_owned(),
            format!("{}   ...", "Folder ".repeat(40)),
            format!("{}. Vol 2 ", "Episode ".repeat(35)),
            format!("{}.", "Archive".repeat(40)),
            format!("{} .mp4", "Video ".repeat(40)),
        ] {
            let fitted = fit_name(dir, &raw).unwrap();
            assert!(
                !fitted.ends_with(['.', ' ']),
                "shortened name {fitted:?} ended with a dot or space"
            );
        }
    }

    #[test]
    fn all_reserved_device_names() {
        for n in [
            "CONIN$.txt",
            "conout$",
            "COM¹.log",
            "LPT³",
            "com9.txt",
            "nul",
        ] {
            assert!(sanitize(n).starts_with('_'), "{n}");
        }
        assert_eq!(sanitize("COMPUTER.txt"), "COMPUTER.txt");
    }

    #[test]
    fn one_destination_one_download() {
        let p = std::env::temp_dir().join("mdm-reserve-test.bin");
        let a = reserve(&p).expect("free");
        assert!(reserve(&p).is_none(), "second download refused");
        let other = unique_path(&std::env::temp_dir(), "mdm-reserve-test.bin");
        assert_ne!(other, p, "unique_path skips reserved names");
        drop(a);
        assert!(reserve(&p).is_some(), "released when dropped");
    }

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn header_wins_over_url() {
        let u = url("http://x/a/b.zip");
        assert_eq!(
            file_name(Some("attachment; filename=\"movie.mp4\""), &u),
            "movie.mp4"
        );
        assert_eq!(
            file_name(
                Some("attachment; filename*=UTF-8''na%C3%AFve%20file.txt"),
                &u
            ),
            "naïve file.txt"
        );
        assert_eq!(file_name(None, &u), "b.zip");
        assert_eq!(file_name(Some("inline"), &u), "b.zip");
    }

    #[test]
    fn the_encoded_name_wins_over_its_ascii_fallback() {
        let u = url("http://x/get?id=7");
        let name = "تقرير-été-日本.zip";
        let encoded: String =
            percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        // Either order, any case, quoted or not, with a language tag.
        for cd in [
            format!("attachment; filename=\"report.zip\"; filename*=UTF-8''{encoded}"),
            format!("attachment; filename*=utf-8''{encoded}; filename=report.zip"),
            format!("attachment; FILENAME*=UTF-8'ar'{encoded}; Filename=\"report.zip\""),
            format!("attachment; filename*=\"UTF-8''{encoded}\""),
        ] {
            assert_eq!(file_name(Some(&cd), &u), name, "{cd}");
            assert_eq!(disposition_name(&cd).as_deref(), Some(name), "{cd}");
        }
        assert_eq!(
            file_name(
                Some("attachment; filename*=ISO-8859-1''caf%E9%20cr%E8me.txt"),
                &u
            ),
            "café crème.txt"
        );
        // An encoding it can't read, or bytes that aren't UTF-8: the plain name.
        for cd in [
            "attachment; filename=\"plain.txt\"; filename*=KOI8-R''%C1%C2.txt",
            "attachment; filename=\"plain.txt\"; filename*=UTF-8''%FF%FE.txt",
            "attachment; filename=\"plain.txt\"; filename*=broken",
        ] {
            assert_eq!(file_name(Some(cd), &u), "plain.txt", "{cd}");
        }
    }

    #[test]
    fn plain_names_are_unquoted_and_decoded() {
        let u = url("http://x/a.bin");
        let n = |cd: &str| file_name(Some(cd), &u);
        assert_eq!(n("attachment; filename=\"a; b.zip\"; size=3"), "a; b.zip");
        assert_eq!(
            n(r#"attachment; filename="say \"hi\".txt""#),
            "say _hi_.txt"
        );
        assert_eq!(n("attachment; filename=  spaced.txt  ; x=1"), "spaced.txt");
        assert_eq!(n("filename=no-type.pdf"), "no-type.pdf");
        // Percent-encoded UTF-8 in the plain name, as Chrome and Firefox decode it; not a name
        // with another "%" in it, nor one that isn't UTF-8 once decoded.
        assert_eq!(
            n("attachment; filename=\"%E6%97%A5%E6%9C%AC.txt\""),
            "日本.txt"
        );
        assert_eq!(
            n("attachment; filename=\"My%20Report%20%281%29.pdf\""),
            "My Report (1).pdf"
        );
        assert_eq!(n("attachment; filename=\"100%25.txt\""), "100%.txt");
        for as_sent in ["50% off.zip", "100%.txt", "20%de.txt", "a%2.txt"] {
            assert_eq!(n(&format!("attachment; filename=\"{as_sent}\"")), as_sent);
        }
        // Raw UTF-8 in the header (the download reads its bytes as UTF-8).
        assert_eq!(n("attachment; filename=\"été.mp3\""), "été.mp3");
        // Nothing usable: the URL's name.
        assert_eq!(n("attachment; filename=\"\""), "a.bin");
        assert_eq!(n("attachment"), "a.bin");
    }

    #[test]
    fn format_characters_are_removed() {
        // A right-to-left override would show this as "invoiceexe.pdf".
        assert_eq!(sanitize("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        for c in [
            '\u{200E}',
            '\u{200F}',
            '\u{202A}',
            '\u{202B}',
            '\u{202C}',
            '\u{202D}',
            '\u{2066}',
            '\u{2067}',
            '\u{2068}',
            '\u{2069}',
            '\u{200B}',
            '\u{200C}',
            '\u{200D}',
            '\u{FEFF}',
            '\u{061C}',
            '\u{00AD}',
            '\u{E0041}',
        ] {
            assert_eq!(
                sanitize(&format!("a{c}b.txt")),
                "ab.txt",
                "U+{:04X}",
                c as u32
            );
        }
        // Only invisible characters: nothing is left.
        assert_eq!(sanitize("\u{202E}\u{200B}"), "download");
        // From a header too.
        assert_eq!(
            file_name(
                Some("attachment; filename*=UTF-8''photo%E2%80%AEgnp.scr"),
                &url("http://x/")
            ),
            "photognp.scr"
        );
        // Visible text in any script is kept.
        assert_eq!(sanitize("تقرير-été-日本.zip"), "تقرير-été-日本.zip");
    }

    #[test]
    fn url_fallbacks() {
        assert_eq!(
            file_name(None, &url("http://x/dir/my%20file.iso?x=1")),
            "my file.iso"
        );
        assert_eq!(file_name(None, &url("http://x/")), "download");
    }

    #[test]
    fn sanitizes() {
        assert_eq!(
            file_name(
                Some("attachment; filename=\"../../evil.exe\""),
                &url("http://x/")
            ),
            "evil.exe"
        );
        assert_eq!(sanitize("a<b>c:d?.txt"), "a_b_c_d_.txt");
        assert_eq!(sanitize("con.txt"), "_con.txt");
        assert_eq!(sanitize("COM1"), "_COM1");
        assert_eq!(sanitize("compact.txt"), "compact.txt");
        assert_eq!(sanitize("name. . "), "name");
        assert_eq!(sanitize("..."), "download");
    }

    /// #743: the guess a window shows before the disk answers is `destination`'s name, fitted
    /// the same way, never numbered (and never looked up).
    #[test]
    fn the_guess_is_the_destination_before_numbering() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(guess(d.path(), "a.zip"), destination(d.path(), "a.zip"));
        std::fs::write(d.path().join("a.zip"), b"").unwrap();
        assert_eq!(guess(d.path(), "a.zip"), d.path().join("a.zip"));
        assert_eq!(destination(d.path(), "a.zip"), d.path().join("a (1).zip"));
        let long = format!("{}.zip", "x".repeat(400));
        assert_eq!(
            guess(d.path(), &long),
            d.path().join(fit_name(d.path(), &long).unwrap())
        );
        // A folder that isn't there: nothing to look up, the same name.
        let gone = d.path().join("gone");
        assert_eq!(guess(&gone, "a.zip"), gone.join("a.zip"));
    }

    #[test]
    fn numbered_duplicates() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(unique_path(d.path(), "a.zip"), d.path().join("a.zip"));
        std::fs::write(d.path().join("a.zip"), b"").unwrap();
        assert_eq!(unique_path(d.path(), "a.zip"), d.path().join("a (1).zip"));
        std::fs::write(part_path(&d.path().join("a (1).zip")), b"").unwrap();
        assert_eq!(unique_path(d.path(), "a.zip"), d.path().join("a (2).zip"));
        // A part file under its former name (`.mdm.part`, Dannex up to 0.6.5) holds its name too.
        std::fs::write(d.path().join("a (2).zip.mdm.part"), b"").unwrap();
        assert_eq!(unique_path(d.path(), "a.zip"), d.path().join("a (3).zip"));
        std::fs::write(d.path().join("README"), b"").unwrap();
        assert_eq!(unique_path(d.path(), "README"), d.path().join("README (1)"));
    }

    #[test]
    fn part_files_are_ddm_and_the_former_name_is_known() {
        let dest = Path::new("dl").join("a.zip");
        assert_eq!(part_path(&dest), Path::new("dl").join("a.zip.ddm.part"));
        assert_eq!(
            legacy_part_path(&dest),
            Path::new("dl").join("a.zip.mdm.part")
        );
    }
}
