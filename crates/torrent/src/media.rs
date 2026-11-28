//! What a torrent's files are, read from their names: videos, sounds, subtitles, samples and
//! extras, and a series' episodes ("S01E02", "1x02", "Season 1/Episode 2", "Show - 02"). The
//! player plays a torrent's videos in this order and finds each one's subtitles; Add torrent
//! groups and picks files with it (`label`, `pick`). Names only: nothing here reads a file.
//!
//! The names are the shapes releases have: season packs ("Show.S01.1080p/Show.S01E01...",
//! "Season 1/", "Specials/"), doubles ("S01E01E02", "S01E01-E02", "1x01-02"), the words of other
//! languages ("Staffel", "Temporada" and "Cap.201", "第01話"), fansub anime ("[Group] Show -
//! 07v2 [1080p][ABCD1234]", "[Group]_Show_07_(720p)", "Show #957"), subtitle folders
//! ("Subs/Show.S01E01/2_English.srt") and the extras that come with them (samples, featurettes,
//! creditless openings, screens).

use std::cmp::Ordering;
use std::path::Path;

use crate::FileEntry;

/// What a file is, by its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Video,
    Audio,
    Subtitle,
    Image,
    /// Release notes and checksums (.nfo, .txt, .sfv...).
    Text,
    Archive,
    Other,
}

const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "vob",
    "flv", "ogv", "3gp", "rmvb", "divx", "f4v", "asf", "mk3d",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "wma", "alac", "ape", "dts", "ac3",
    "eac3", "mka", "m4b", "aiff", "aif", "wv", "dsf",
];
const SUBTITLE: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "smi"];
const IMAGE: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff"];
const TEXT: &[&str] = &[
    "nfo", "txt", "url", "sfv", "md5", "sha1", "sha256", "md", "html", "htm", "srr", "log", "cue",
];
const ARCHIVE: &[&str] = &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso"];

/// What `path` is, by its extension (a multi-part archive's `.r00`, `.001`, `.z01` too).
pub fn kind(path: &Path) -> Kind {
    let Some(ext) = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    else {
        return Kind::Other;
    };
    let is = |list: &[&str]| list.contains(&ext.as_str());
    if is(VIDEO) {
        Kind::Video
    } else if is(AUDIO) {
        Kind::Audio
    } else if is(SUBTITLE) {
        Kind::Subtitle
    } else if is(IMAGE) {
        Kind::Image
    } else if is(TEXT) {
        Kind::Text
    } else if is(ARCHIVE)
        || (ext.len() == 3
            && (ext.starts_with('r') || ext.starts_with('0') || ext.starts_with('z'))
            && ext[1..].bytes().all(|b| b.is_ascii_digit()))
    {
        Kind::Archive
    } else {
        Kind::Other
    }
}

/// A video or a sound: what a player plays.
pub fn playable(path: &Path) -> bool {
    matches!(kind(path), Kind::Video | Kind::Audio)
}

/// The words of `s`, lowercase: letters and digits, split at anything else.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The folders a release's extras come in (Plex's names, and the scene's).
const EXTRA_FOLDERS: &[&str] = &[
    "sample",
    "samples",
    "extras",
    "extra",
    "featurettes",
    "featurette",
    "trailers",
    "trailer",
    "bonus",
    "bonus features",
    "behind the scenes",
    "deleted scenes",
    "interviews",
    "scenes",
    "shorts",
    "making of",
    "bloopers",
    "promos",
    "proof",
    "screens",
    "screenshots",
    "covers",
    "scans",
    "artwork",
    "menus",
    "nc",
    "ncop",
    "nced",
    "creditless",
    "nc op ed",
];

/// The file's name without its folders and extension, lowercase.
fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// A sample: the few seconds a release comes with to show its quality ("Sample/", ".sample.").
pub fn is_sample(path: &Path) -> bool {
    let in_folder = path.parent().is_some_and(|p| {
        p.iter().any(|f| {
            let f = f.to_string_lossy().to_lowercase();
            f == "sample" || f == "samples"
        })
    });
    in_folder || words(&stem(path)).iter().any(|w| w == "sample")
}

/// Not the release itself but a preview or a bonus: a sample, a trailer, a featurette, a
/// creditless opening, or anything in a "Sample", "Extras", "Featurettes"... folder. A name
/// with an episode in it is an episode ("Show.S01E05.The.Trailer"), unless it says "sample".
pub fn is_extra(path: &Path) -> bool {
    let folders: Vec<String> = path
        .parent()
        .map(|p| {
            p.iter()
                .map(|f| f.to_string_lossy().trim().to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    if folders.iter().any(|f| EXTRA_FOLDERS.contains(&f.as_str())) || is_sample(path) {
        return true;
    }
    let w = words(&stem(path));
    let said = w.iter().any(|w| {
        matches!(
            w.as_str(),
            "trailer" | "featurette" | "teaser" | "promo" | "bloopers" | "creditless"
        ) || ["ncop", "nced"].iter().any(|nc| {
            w.strip_prefix(nc)
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
    }) || w.windows(2).any(|p| {
        matches!(
            (p[0].as_str(), p[1].as_str()),
            ("making", "of") | ("deleted", "scene" | "scenes") | ("gag", "reel")
        )
    }) || w
        .windows(3)
        .any(|p| p[0] == "behind" && p[1] == "the" && p[2] == "scenes");
    said && episode(path).is_none()
}

/// A series' episode: its season (1 when the name gives none) and episode, and the last episode
/// of a double ("S01E01E02", "S01E01-E02"; the same as `episode` for one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Episode {
    pub season: u32,
    pub episode: u32,
    pub last: u32,
}

impl Episode {
    fn new(season: u32, episode: u32) -> Episode {
        Episode {
            season,
            episode,
            last: episode,
        }
    }
}

/// The digits at `i` (at most `max`): their value and where they end. None when there are none,
/// or more than `max` in a row.
fn digits(b: &[u8], i: usize, max: usize) -> Option<(u32, usize)> {
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    if j == i || j - i > max {
        return None;
    }
    std::str::from_utf8(&b[i..j])
        .ok()?
        .parse()
        .ok()
        .map(|n| (n, j))
}

fn boundary(b: &[u8], i: usize) -> bool {
    i == 0 || !b[i - 1].is_ascii_alphanumeric()
}

/// Whether a number ending at `i` ends a word (its version, "02v2", allowed).
fn ends_word(b: &[u8], i: usize) -> bool {
    match b.get(i) {
        None => true,
        Some(b'v') => b.get(i + 1).is_some_and(u8::is_ascii_digit),
        Some(c) => !c.is_ascii_alphanumeric(),
    }
}

/// An episode marker at `j`: "e", "ep", "e." or "ep." (then the number). Where its number starts.
fn episode_mark(b: &[u8], j: usize) -> Option<usize> {
    if b.get(j) != Some(&b'e') {
        return None;
    }
    let mut k = j + 1;
    if b.get(k) == Some(&b'p') {
        k += 1;
    }
    if matches!(b.get(k), Some(b'.' | b' ')) && b.get(k + 1).is_some_and(u8::is_ascii_digit) {
        k += 1;
    }
    b.get(k).is_some_and(u8::is_ascii_digit).then_some(k)
}

/// The rest of a double after its first episode, which ends at `k`: "e03", "-e03", "-03",
/// ".e03", " e03", "&e03", "+e03", ".s01e03", chained ("-04-05"). The last episode named.
fn double_after(b: &[u8], mut k: usize, season: u32, first: u32) -> u32 {
    let mut last = first;
    loop {
        let mut j = k;
        let sep = b.get(j).copied();
        if matches!(sep, Some(b'-' | b'.' | b' ' | b'_' | b'&' | b'+')) {
            j += 1;
            // "& e03", "- e03".
            if b.get(j) == Some(&b' ') {
                j += 1;
            }
        }
        // The same season named again: "S03E01.S03E02".
        if b.get(j) == Some(&b's')
            && let Some((s, after)) = digits(b, j + 1, 4)
            && s == season
        {
            j = after;
        }
        let (n, end, marked) = if let Some(d) = episode_mark(b, j) {
            match digits(b, d, 4) {
                Some((n, end)) => (n, end, true),
                None => break,
            }
        } else if sep == Some(b'-') && j == k + 1 {
            // "-03": a bare number only after a dash, and close to the one before.
            match digits(b, j, 3) {
                Some((n, end)) => (n, end, false),
                None => break,
            }
        } else {
            break;
        };
        let near = if marked { 99 } else { 10 };
        if n <= last || n - last > near || !ends_word(b, end) && b.get(end) != Some(&b'-') {
            break;
        }
        last = n;
        k = end;
    }
    last
}

/// "s01e02", "s1 e2", "s01.e02", "s01ep02", "s01.ep.02", "s2016e231", then a double's rest.
fn season_episode(b: &[u8]) -> Option<Episode> {
    for i in 0..b.len() {
        if b[i] != b's' || !boundary(b, i) {
            continue;
        }
        let Some((season, mut j)) = digits(b, i + 1, 4) else {
            continue;
        };
        if j < b.len() && matches!(b[j], b' ' | b'.' | b'_' | b'-') {
            j += 1;
        }
        let Some(d) = episode_mark(b, j) else {
            continue;
        };
        let Some((episode, k)) = digits(b, d, 4) else {
            continue;
        };
        let mut ep = Episode::new(season, episode);
        ep.last = double_after(b, k, season, episode);
        return Some(ep);
    }
    None
}

/// "1x02", "0x01" (a special), "1x01-02", "2x04x05", "2x04.2x05", "1x01-x03"; never a size
/// such as "1920x1080" nor a codec such as "x264".
fn cross(b: &[u8]) -> Option<Episode> {
    for x in 1..b.len().saturating_sub(1) {
        if b[x] != b'x' || !b[x - 1].is_ascii_digit() || !b[x + 1].is_ascii_digit() {
            continue;
        }
        let mut start = x;
        while start > 0 && b[start - 1].is_ascii_digit() {
            start -= 1;
        }
        if x - start > 2 || !boundary(b, start) {
            continue;
        }
        let Some((season, _)) = digits(b, start, 2) else {
            continue;
        };
        let Some((episode, end)) = digits(b, x + 1, 3) else {
            continue;
        };
        if end < b.len() && b[end].is_ascii_alphanumeric() && b[end] != b'x' {
            continue;
        }
        let mut ep = Episode::new(season, episode);
        // The rest of a double: "x05", "-02", "-x03", ".2x05".
        let mut k = end;
        loop {
            let mut j = k;
            let dash = b.get(j) == Some(&b'-');
            if matches!(b.get(j), Some(b'-' | b'.' | b' ')) {
                j += 1;
            }
            if let Some((s, after)) = digits(b, j, 2)
                && b.get(after) == Some(&b'x')
                && s == season
            {
                j = after;
            }
            let marked = b.get(j) == Some(&b'x');
            if marked {
                j += 1;
            } else if !dash || j != k + 1 {
                break;
            }
            let Some((n, end)) = digits(b, j, 3) else {
                break;
            };
            if n <= ep.last || n - ep.last > 10 || !ends_word(b, end) && b.get(end) != Some(&b'x') {
                break;
            }
            ep.last = n;
            k = end;
        }
        return Some(ep);
    }
    None
}

/// The words before a season's number, in the languages releases are named in.
const SEASON_WORDS: &[&str] = &[
    "season",
    "series",
    "saison",
    "temporada",
    "staffel",
    "stagione",
    "seizoen",
    "sezon",
    "sezona",
    "säsong",
    "sæson",
    "sesong",
    "kausi",
    "сезон",
];

/// The words before an episode's number.
const EPISODE_WORDS: &[&str] = &[
    "episode",
    "episodes",
    "ep",
    "e",
    "episodio",
    "episódio",
    "épisode",
    "capitulo",
    "capítulo",
    "folge",
    "aflevering",
    "afsnit",
    "avsnitt",
    "jakso",
    "odcinek",
    "epizoda",
    "bölüm",
    "серия",
    "эпизод",
    "part",
];

/// The number after a word ("season 2", "episode 03", "ep.3", "e05"), as a whole word.
fn after_word(w: &[String], names: &[&str]) -> Option<u32> {
    for (i, word) in w.iter().enumerate() {
        if names.contains(&word.as_str())
            && let Some(n) = w.get(i + 1).and_then(|n| n.parse().ok())
        {
            return Some(n);
        }
        // Joined: "season2", "ep03", "e05".
        for name in names {
            if let Some(rest) = word.strip_prefix(name)
                && !rest.is_empty()
                && rest.len() <= 4
                && rest.bytes().all(|b| b.is_ascii_digit())
            {
                return rest.parse().ok();
            }
        }
    }
    None
}

/// Spanish releases' chapter: "Cap.201" is season 2's first episode, "Cap.1901" season 19's.
fn chapter(w: &[String]) -> Option<Episode> {
    let i = w.iter().position(|x| x == "cap")?;
    let n = w.get(i + 1)?;
    if !(3..=4).contains(&n.len()) || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = n.parse().ok()?;
    (!n.is_multiple_of(100)).then(|| Episode::new(n / 100, n % 100))
}

/// "第01話", "第12集" (Japanese and Chinese): the episode; "第2季": the season.
fn cjk(name: &str, after: char) -> Option<u32> {
    for (i, c) in name.char_indices() {
        if c != '第' {
            continue;
        }
        let rest = &name[i + c.len_utf8()..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if end > 0 && rest[end..].starts_with(after) {
            return rest[..end].parse().ok();
        }
    }
    None
}

/// "Show #957": a number after "#".
fn hash_number(name: &str) -> Option<u32> {
    let b = name.as_bytes();
    let at = name.find(" #")? + 2;
    let (n, end) = digits(b, at, 4)?;
    ends_word(b, end).then_some(n)
}

/// "Show - 02", "Show - 02 [1080p]", "[Group] Show - 102v2", "Show - 001 - Title",
/// "[Group].Show.-.09.720p": an anime-style number after " - ", never a year, a resolution, a
/// batch's range ("01-12", "01~10") nor a recap ("10.5").
fn dash_number(s: &str) -> Option<u32> {
    let s = s.replace(".-.", " - ").replace("_-_", " - ");
    let mut from = 0;
    while let Some(at) = s[from..].find(" - ").map(|a| a + from) {
        from = at + 3;
        let rest = &s[at + 3..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if !(2..=4).contains(&end) {
            continue;
        }
        let n: u32 = match rest[..end].parse() {
            Ok(n) => n,
            Err(_) => continue,
        };
        // 4 digits: a long anime's episode ("- 1004"), not a year.
        if end == 4 && (1900..2100).contains(&n) {
            continue;
        }
        let tail = rest[end..]
            .strip_prefix('v')
            .map(|t| t.trim_start_matches(|c: char| c.is_ascii_digit()))
            .unwrap_or(&rest[end..]);
        // "10.5": one digit after a point (a resolution's "09.1280x720" is a number of its own).
        let t = tail.as_bytes();
        let recap = t.first() == Some(&b'.')
            && t.get(1).is_some_and(u8::is_ascii_digit)
            && !t.get(2).is_some_and(u8::is_ascii_alphanumeric);
        if !recap && (tail.is_empty() || tail.starts_with([' ', '[', '(', '.', '_'])) {
            return Some(n);
        }
    }
    None
}

/// A fansub release's bare number: "[Group] Show 07 [720p]", "[Group]_Show_07_(1280x720)",
/// "[Group] Show [01] [WEB]". Only after a group in brackets at the start, and never in a
/// name with a year (a film: "[Group] Film 2 (2019)").
fn fansub_number(name: &str) -> Option<u32> {
    let mut s = name.trim_start();
    if !s.starts_with('[') {
        return None;
    }
    while s.starts_with('[') {
        let close = s.find(']')?;
        s = s[close + 1..].trim_start_matches([' ', '_', '.']);
    }
    let s = s.replace('_', " ");
    let w = words(&s);
    if w.iter()
        .any(|x| x.len() == 4 && x.parse::<u32>().is_ok_and(|n| (1900..2100).contains(&n)))
    {
        return None;
    }
    let number = |x: &str| -> Option<u32> {
        let x = x.split('v').next()?;
        ((2..=4).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit()))
            .then(|| x.parse().ok())
            .flatten()
    };
    // "[01]": a number alone in brackets.
    for part in s.split('[').skip(1) {
        if let Some(n) = part.split(']').next().and_then(number) {
            return Some(n);
        }
    }
    // The title's last word, before the first bracket; never a batch's range ("01~10", "01-12").
    let title = s.split(['[', '(']).next()?;
    let b = title.as_bytes();
    let range = (1..b.len().saturating_sub(1)).any(|i| {
        matches!(b[i], b'~' | b'-') && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit()
    });
    if range {
        return None;
    }
    words(title).last().and_then(|x| number(x))
}

/// The season a folder (or a name) names: "Season 2", "S02", "Series 2", "Staffel 2",
/// "第2季"; "Specials" is season 0.
fn folder_season(folder: &str) -> Option<u32> {
    let w = words(folder);
    if let Some(n) = after_word(&w, SEASON_WORDS) {
        return Some(n);
    }
    if w.iter().any(|x| x == "specials" || x == "special") && w.len() <= 2 {
        return Some(0);
    }
    if let Some(n) = cjk(folder, '季') {
        return Some(n);
    }
    w.iter().find_map(|word| {
        let rest = word.strip_prefix('s')?;
        (!rest.is_empty() && rest.len() <= 2 && rest.bytes().all(|b| b.is_ascii_digit()))
            .then(|| rest.parse().ok())
            .flatten()
    })
}

/// "05 - Title", "05. Title", "05": the number a name starts with (in a season's folder).
fn leading_number(name: &str) -> Option<u32> {
    let b = name.as_bytes();
    let (n, end) = digits(b, 0, 3)?;
    (end == b.len() || matches!(b[end], b' ' | b'.' | b'_' | b'-')).then_some(n)
}

/// `path`'s episode, read from its file name, its folders giving the season when the name has
/// only the episode. None for a file that names none.
pub fn episode(path: &Path) -> Option<Episode> {
    let name = path.file_stem()?.to_string_lossy().to_lowercase();
    let b = name.as_bytes();
    if let Some(e) = season_episode(b).or_else(|| cross(b)) {
        return Some(e);
    }
    let w = words(&name);
    if let Some(e) = chapter(&w) {
        return Some(e);
    }
    let folders: Vec<String> = path
        .parent()
        .map(|p| p.iter().map(|f| f.to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let in_folder = || folders.iter().rev().find_map(|f| folder_season(f));
    let season = after_word(&w, SEASON_WORDS)
        .or_else(|| cjk(&name, '季'))
        .or_else(in_folder)
        .or_else(|| folder_season(&name));
    let mut episode = after_word(&w, EPISODE_WORDS)
        .or_else(|| cjk(&name, '話'))
        .or_else(|| cjk(&name, '话'))
        .or_else(|| cjk(&name, '集'))
        .or_else(|| hash_number(&name))
        .or_else(|| dash_number(&name))
        .or_else(|| fansub_number(&name));
    // A video in a season's own folder: "Season 2/05 - Title.mkv".
    let in_season_folder = folders.last().and_then(|f| folder_season(f)).is_some();
    if episode.is_none() && in_season_folder && kind(path) == Kind::Video {
        episode = leading_number(&name);
    }
    let mut ep = Episode::new(season.unwrap_or(1), episode?);
    // "Season 1 Episode 05-06", "Episodes 1-2".
    if let Some(at) = w.iter().position(|x| x.parse() == Ok(ep.episode))
        && let Some(next) = w.get(at + 1).and_then(|x| x.parse::<u32>().ok())
        && next > ep.episode
        && next - ep.episode <= 10
        && name.contains(&format!("{}-{}", w[at], w[at + 1]))
    {
        ep.last = next;
    }
    Some(ep)
}

/// The season `path` belongs to: its episode's, else the one its folders name ("Season 2/").
pub fn season(path: &Path) -> Option<u32> {
    episode(path).map(|e| e.season).or_else(|| {
        path.parent()?
            .iter()
            .rev()
            .find_map(|f| folder_season(&f.to_string_lossy()))
    })
}

/// `a` before `b` as people sort names: numbers by value ("Part 2" before "Part 10"), letters
/// without regard to case.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// How episodes sort: by season (the specials, season 0, after the others), then episode.
fn episode_key(e: Episode) -> (u32, u32, u32) {
    (
        if e.season == 0 { u32::MAX } else { e.season },
        e.episode,
        e.last,
    )
}

/// `a` before `b` among a torrent's files (their paths in it): episodes in order (specials
/// last), before the names without one, those as people sort them; samples and extras after
/// the rest ("Show.S01E01.sample.mkv" after the episodes); a subtitle right after its episode's
/// video, its folder naming the episode ("Subs/Show.S01E01/2_English.srt").
pub fn file_order(a: &Path, b: &Path) -> Ordering {
    let extra = is_extra(a).cmp(&is_extra(b));
    if extra != Ordering::Equal {
        return extra;
    }
    let ep = |p: &Path| {
        if kind(p) == Kind::Subtitle {
            subtitle_episode(p)
        } else {
            episode(p)
        }
    };
    // An episode's video before its subtitles.
    let video_first = || (kind(a) != Kind::Video).cmp(&(kind(b) != Kind::Video));
    match (ep(a), ep(b)) {
        (Some(x), Some(y)) => episode_key(x)
            .cmp(&episode_key(y))
            .then_with(video_first)
            .then_with(|| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy())),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()),
    }
}

/// The files a player plays, in order (indexes into `files`): the videos (the sounds when there
/// are no videos), no padding, samples or extras (unless there's nothing else), by season and
/// episode when they name one (the specials after the seasons), the rest by name.
pub fn play_order(files: &[FileEntry]) -> Vec<usize> {
    let of = |k: Kind| -> Vec<usize> {
        (0..files.len())
            .filter(|&i| !files[i].padding && kind(&files[i].path) == k)
            .collect()
    };
    let mut list = of(Kind::Video);
    if list.is_empty() {
        list = of(Kind::Audio);
    }
    let main: Vec<usize> = list
        .iter()
        .copied()
        .filter(|&i| !is_extra(&files[i].path))
        .collect();
    if !main.is_empty() {
        list = main;
    }
    list.sort_by(|&a, &b| file_order(&files[a].path, &files[b].path));
    list
}

/// A subtitle file's language, from its name ("Movie.en.srt", "2_English.srt", "Show.S01E01.FR.srt",
/// "Movie.pt-BR.forced.srt"): an ISO 639-1 code such as "en". None when the name gives none.
pub fn subtitle_language(path: &Path) -> Option<&'static str> {
    const LANGS: &[(&str, &[&str])] = &[
        ("en", &["en", "eng", "english"]),
        (
            "fr",
            &[
                "fr",
                "fre",
                "fra",
                "french",
                "francais",
                "français",
                "vff",
                "vf",
            ],
        ),
        (
            "es",
            &[
                "es",
                "spa",
                "spanish",
                "espanol",
                "español",
                "castellano",
                "latino",
            ],
        ),
        (
            "pt",
            &["pt", "por", "portuguese", "ptbr", "brazilian", "português"],
        ),
        ("de", &["de", "ger", "deu", "german", "deutsch"]),
        ("it", &["it", "ita", "italian", "italiano"]),
        ("nl", &["nl", "dut", "nld", "dutch", "nederlands"]),
        ("ru", &["ru", "rus", "russian", "русский"]),
        ("ar", &["ar", "ara", "arabic", "العربية"]),
        (
            "zh",
            &["zh", "chi", "zho", "chinese", "chs", "cht", "简体", "繁體"],
        ),
        ("ja", &["ja", "jpn", "japanese", "日本語"]),
        ("ko", &["ko", "kor", "korean"]),
        ("tr", &["tr", "tur", "turkish"]),
        ("pl", &["pl", "pol", "polish"]),
        ("sv", &["sv", "swe", "swedish"]),
        ("da", &["da", "dan", "danish"]),
        ("fi", &["fi", "fin", "finnish"]),
        ("no", &["no", "nor", "norwegian", "nob"]),
        ("hi", &["hi", "hin", "hindi"]),
        ("id", &["id", "ind", "indonesian"]),
        ("vi", &["vi", "vie", "vietnamese"]),
        ("he", &["he", "heb", "hebrew"]),
        ("el", &["el", "gre", "ell", "greek"]),
        ("cs", &["cs", "cze", "ces", "czech"]),
        ("hu", &["hu", "hun", "hungarian"]),
        ("ro", &["ro", "rum", "ron", "romanian"]),
        ("uk", &["uk", "ukr", "ukrainian"]),
        ("fa", &["fa", "per", "fas", "persian", "farsi"]),
        ("th", &["th", "tha", "thai"]),
        ("ms", &["ms", "may", "msa", "malay"]),
        ("bn", &["bn", "ben", "bengali"]),
        ("sw", &["sw", "swa", "swahili"]),
    ];
    // Words that follow a language and say what kind of subtitle it is.
    const FLAGS: &[&str] = &[
        "forced", "sdh", "hi", "cc", "full", "signs", "songs", "default",
    ];
    let stem = path.file_stem()?.to_string_lossy();
    let w = words(&stem);
    // The language is usually the name's last words: "Movie.2019.1080p.en.srt",
    // "3_English.srt", "Movie.en.forced.srt", "Movie.pt-BR.srt".
    let lang = |word: &str| {
        LANGS
            .iter()
            .find(|(_, names)| names.contains(&word))
            .map(|(code, _)| *code)
    };
    let last = w.len().saturating_sub(4);
    for k in (last..w.len()).rev() {
        // A word saying what kind of subtitle it is, after the language ("en.hi": hearing
        // impaired, not Hindi; "en.forced").
        if FLAGS.contains(&w[k].as_str()) && k > 0 && lang(&w[k - 1]).is_some() {
            continue;
        }
        // "pt-BR": "br" isn't a language, "pt" is.
        if let Some(code) = lang(&w[k]) {
            return Some(code);
        }
    }
    None
}

/// The episode a subtitle names, by its name or its folder ("Subs/Show.S01E01/2_English.srt",
/// "Subs/S01E01/English.srt").
fn subtitle_episode(path: &Path) -> Option<Episode> {
    episode(path).or_else(|| {
        let folder = path.parent()?.file_name()?.to_string_lossy();
        episode(Path::new(&format!("{folder}.srt")))
    })
}

/// The subtitle files that go with the video `video` (indexes into `files`): beside it with its
/// name ("Movie.mkv", "Movie.en.srt"), in a "Subs" folder named after it, or naming its episode;
/// for a torrent of one video, every subtitle in it. English first, then by name.
pub fn subtitles_for(video: usize, files: &[FileEntry]) -> Vec<usize> {
    let Some(v) = files.get(video) else {
        return Vec::new();
    };
    let stem = v
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let ep = episode(&v.path);
    let videos = files
        .iter()
        .filter(|f| !f.padding && kind(&f.path) == Kind::Video && !is_extra(&f.path))
        .count();
    let mut subs: Vec<usize> = (0..files.len())
        .filter(|&i| !files[i].padding && kind(&files[i].path) == Kind::Subtitle)
        .filter(|&i| {
            let p = &files[i].path;
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let in_named_folder = p
                .parent()
                .is_some_and(|f| f.iter().any(|c| c.to_string_lossy().to_lowercase() == stem));
            (!stem.is_empty() && name.starts_with(&stem))
                || in_named_folder
                || (ep.is_some() && subtitle_episode(p) == ep)
                || videos <= 1
        })
        .collect();
    subs.sort_by(|&a, &b| {
        let la = subtitle_language(&files[a].path) != Some("en");
        let lb = subtitle_language(&files[b].path) != Some("en");
        la.cmp(&lb).then_with(|| {
            natural_cmp(
                &files[a].path.to_string_lossy(),
                &files[b].path.to_string_lossy(),
            )
        })
    });
    subs
}

/// What a file is, said plainly for a list of a torrent's files (Add torrent, the Files tab).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// A video of a series, its episode named.
    Episode(Episode),
    Video,
    Sample,
    /// A trailer, a featurette, a creditless opening, screens...
    Extra,
    /// A subtitle, its language when the name gives it.
    Subtitle(Option<&'static str>),
    Audio,
    Image,
    Text,
    Archive,
    Other,
}

/// What `path` is, for a list of a torrent's files.
pub fn label(path: &Path) -> Label {
    if is_sample(path) && !matches!(kind(path), Kind::Subtitle | Kind::Text) {
        return Label::Sample;
    }
    match kind(path) {
        Kind::Subtitle => Label::Subtitle(subtitle_language(path)),
        _ if is_extra(path) && !matches!(kind(path), Kind::Text | Kind::Archive) => Label::Extra,
        Kind::Video => episode(path).map_or(Label::Video, Label::Episode),
        Kind::Audio => Label::Audio,
        Kind::Image => Label::Image,
        Kind::Text => Label::Text,
        Kind::Archive => Label::Archive,
        Kind::Other => Label::Other,
    }
}

/// A quick choice of a torrent's files (Add torrent's and the Files tab's "Select" menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    All,
    None,
    /// The videos (the sounds of a torrent without videos), not the samples nor the extras.
    Videos,
    /// The videos and the subtitles that go with them.
    VideosAndSubtitles,
    /// What is chosen, without the samples and extras.
    NoExtras,
    /// One season's episodes and their subtitles.
    Season(u32),
    /// Everything not chosen, and nothing that was.
    Invert,
}

/// What a torrent holds, for its quick choices: which make sense.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    /// Videos (not samples or extras).
    pub videos: usize,
    pub audio: usize,
    pub subtitles: usize,
    /// Samples and extras.
    pub extras: usize,
    /// The seasons its episodes are in, in order (the specials, 0, last).
    pub seasons: Vec<u32>,
}

/// The main videos (or sounds, without videos): what "Videos only" chooses.
fn main_media(files: &[FileEntry]) -> Vec<usize> {
    let of = |k: Kind| -> Vec<usize> {
        (0..files.len())
            .filter(|&i| {
                !files[i].padding && kind(&files[i].path) == k && !is_extra(&files[i].path)
            })
            .collect()
    };
    let videos = of(Kind::Video);
    if videos.is_empty() {
        of(Kind::Audio)
    } else {
        videos
    }
}

/// What `files` hold, for their quick choices.
pub fn contents(files: &[FileEntry]) -> Contents {
    let mut c = Contents::default();
    let mut seasons = std::collections::BTreeSet::new();
    for f in files.iter().filter(|f| !f.padding) {
        let extra = is_extra(&f.path);
        match kind(&f.path) {
            Kind::Video if !extra => {
                c.videos += 1;
                if let Some(s) = season(&f.path) {
                    seasons.insert(s);
                }
            }
            Kind::Audio if !extra => c.audio += 1,
            Kind::Subtitle => c.subtitles += 1,
            _ => {}
        }
        if extra && playable(&f.path) {
            c.extras += 1;
        }
    }
    c.seasons = seasons.into_iter().collect();
    c.seasons
        .sort_by_key(|s| if *s == 0 { u32::MAX } else { *s });
    c
}

/// `files` chosen as `pick` says, from `chosen` now (one per file; padding never chosen).
pub fn pick(files: &[FileEntry], chosen: &[bool], pick: Pick) -> Vec<bool> {
    let n = files.len();
    let real = |i: usize| !files[i].padding;
    let mut out = vec![false; n];
    let with_subtitles = |out: &mut Vec<bool>, videos: &[usize]| {
        for &v in videos {
            out[v] = true;
            if kind(&files[v].path) == Kind::Video {
                for s in subtitles_for(v, files) {
                    out[s] = true;
                }
            }
        }
    };
    match pick {
        Pick::All => (0..n).for_each(|i| out[i] = real(i)),
        Pick::None => {}
        Pick::Videos => main_media(files).into_iter().for_each(|i| out[i] = true),
        Pick::VideosAndSubtitles => with_subtitles(&mut out, &main_media(files)),
        Pick::NoExtras => {
            for i in (0..n).filter(|i| real(*i)) {
                out[i] = chosen.get(i).copied().unwrap_or(false) && !is_extra(&files[i].path);
            }
        }
        Pick::Season(s) => {
            let videos: Vec<usize> = main_media(files)
                .into_iter()
                .filter(|&i| season(&files[i].path) == Some(s))
                .collect();
            with_subtitles(&mut out, &videos);
        }
        Pick::Invert => {
            for i in (0..n).filter(|i| real(*i)) {
                out[i] = !chosen.get(i).copied().unwrap_or(false);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn e(s: u32, ep: u32) -> Option<Episode> {
        Some(Episode::new(s, ep))
    }
    fn d(s: u32, ep: u32, last: u32) -> Option<Episode> {
        Some(Episode {
            season: s,
            episode: ep,
            last,
        })
    }
    fn ep(p: &str) -> Option<Episode> {
        episode(Path::new(p))
    }
    fn files(names: &[(&str, u64)]) -> Vec<FileEntry> {
        names
            .iter()
            .map(|(n, s)| FileEntry {
                path: PathBuf::from(n),
                size: *s,
                padding: false,
            })
            .collect()
    }

    #[test]
    fn episodes_are_read_as_releases_name_them() {
        assert_eq!(ep("Show.Name.S01E02.1080p.WEB.x264.mkv"), e(1, 2));
        assert_eq!(ep("show name s2e10 720p.mp4"), e(2, 10));
        assert_eq!(ep("Show S03 E04.mkv"), e(3, 4));
        assert_eq!(ep("Show.S01.E05.mkv"), e(1, 5));
        assert_eq!(ep("Show.S01E01E02.mkv"), d(1, 1, 2));
        assert_eq!(ep("Show.S01E01-E02.mkv"), d(1, 1, 2));
        assert_eq!(ep("Show 1x02 Title.avi"), e(1, 2));
        assert_eq!(ep("Show - 2x13 - Title.mkv"), e(2, 13));
        assert_eq!(ep("Season 2/Episode 3.mkv"), e(2, 3));
        assert_eq!(ep("Show/Season 04/Show Ep 07.mp4"), e(4, 7));
        assert_eq!(ep("Show/S02/E05 - Title.mkv"), e(2, 5));
        assert_eq!(ep("[Group] Anime Name - 07 [1080p].mkv"), e(1, 7));
        assert_eq!(ep("[Group] Anime Name - 112v2 [720p].mkv"), e(1, 112));
        assert_eq!(ep("Documentary Part 3.mp4"), e(1, 3));
        // Not episodes: a size, a codec, a year, a film.
        assert_eq!(ep("Movie.2019.1920x1080.x264.mkv"), None);
        assert_eq!(ep("Movie (2021) 1080p.mkv"), None);
        assert_eq!(ep("Movie - 2160p.mkv"), None);
        assert_eq!(ep("Big Buck Bunny.mp4"), None);
    }

    /// The shapes of real releases (Sonarr's public parser cases, with invented names).
    #[test]
    fn the_shapes_of_real_releases() {
        // Season and episode, however written.
        assert_eq!(
            ep("Lantern.Hollow.S010E16.720p.HDTV.X264-GRP.mkv"),
            e(10, 16)
        );
        assert_eq!(
            ep("Lantern Hollow s12 e43 1080p HDTV AAC H264.mkv"),
            e(12, 43)
        );
        assert_eq!(ep("Lantern.Hollow.S15.E06.City.Lights.mkv"), e(15, 6));
        assert_eq!(
            ep("Lantern.Hollow.S01.E.01.English.1080p.BluRay.mkv"),
            e(1, 1)
        );
        assert_eq!(ep("Lantern Hollow S1-E1-WEB-DL-1080p.mkv"), e(1, 1));
        assert_eq!(
            ep("Lantern.Hollow.S01.Ep06.1080p.BluRay.DTS.x264.mkv"),
            e(1, 6)
        );
        assert_eq!(ep("Lantern.Hollow.S01EP01.English.1080p.mkv"), e(1, 1));
        assert_eq!(ep("Lantern Hollow Season 01 Episode 05 720p.mkv"), e(1, 5));
        assert_eq!(
            ep("Lantern Hollow - Season 1 - Episode 01 (1080p).avi"),
            e(1, 1)
        );
        assert_eq!(ep("Lantern Hollow [1x05] Episode Title.mkv"), e(1, 5));
        assert_eq!(ep("Lantern Hollow [S01E05] Episode Title.mkv"), e(1, 5));
        assert_eq!(ep("Lantern Hollow - S2016E231.mkv"), e(2016, 231));
        assert_eq!(ep("[Group] Lantern Hollow - 0x01 [720p].mkv"), e(0, 1));
        assert_eq!(
            ep("[Group] Lantern Hollow - S02E01v2 (WEB 1080p).mkv"),
            e(2, 1)
        );
        // Numbers after the episode aren't episodes.
        assert_eq!(ep("Lantern Hollow S02E01 1920x910.mkv"), e(2, 1));
        assert_eq!(ep("Lantern Hollow - S01E09 - Debate 109.mkv"), e(1, 9));
        assert_eq!(ep("Lantern Hollow - S01E01 - Day 100 [SDTV].mkv"), e(1, 1));
        assert_eq!(ep("Lantern.Hollow.S05E01.720p.5.1Ch.BluRay.mkv"), e(5, 1));
        assert_eq!(ep("Lantern.Hollow.S01E01.1080p.WEB.H264-GRP.mkv"), e(1, 1));
        assert_eq!(ep("Lantern.Hollow.S01E01-1080p.WEB.mkv"), e(1, 1));
        // Doubles and ranges.
        assert_eq!(ep("S02E04E05.720p.BluRay-GRP.mkv"), d(2, 4, 5));
        assert_eq!(ep("S03E01.S03E02.720p.HDTV.X264-GRP.mkv"), d(3, 1, 2));
        assert_eq!(ep("Lantern Hollow S01e01 e02 1080i DD5 1.mkv"), d(1, 1, 2));
        assert_eq!(ep("Lantern.Hollow.S05E01-02.720p.BluRay.mkv"), d(5, 1, 2));
        assert_eq!(ep("S01E01-E03 - Episode Title.HDTV-720p.mkv"), d(1, 1, 3));
        assert_eq!(ep("S02E03-04-05.720p.BluRay-GRP.mkv"), d(2, 3, 5));
        assert_eq!(ep("Lantern.Hollow.S01E91-E100.mkv"), d(1, 91, 100));
        assert_eq!(
            ep("Lantern Hollow.S6.E1.E2.Episode Name.1080p.mkv"),
            d(6, 1, 2)
        );
        assert_eq!(
            ep("Lantern Hollow Season 01 Episode 05-06 720p.mkv"),
            d(1, 5, 6)
        );
        assert_eq!(ep("1x01-x03 - Episode Title.HDTV-720p.mkv"), d(1, 1, 3));
        assert_eq!(ep("Lantern.Hollow.2x04.2x05.720p.BluRay.mkv"), d(2, 4, 5));
        assert_eq!(ep("2x04x05.720p.BluRay-GRP.mkv"), d(2, 4, 5));
        assert_eq!(
            ep("Lantern Hollow - [02x01-02] - Episode 1.mkv"),
            d(2, 1, 2)
        );
        // Other languages.
        assert_eq!(
            ep("Lantern Hollow - Temporada 2 [HDTV 720p][Cap.201][AC3 5.1].mkv"),
            e(2, 1)
        );
        assert_eq!(
            ep("Lantern Hollow - Temporada 1 [HDTV][Cap.1901].mkv"),
            e(19, 1)
        );
        assert_eq!(ep("Lantern Hollow/Staffel 3/Folge 7.mkv"), e(3, 7));
        assert_eq!(ep("Lantern Hollow/Saison 2/Épisode 4.mkv"), e(2, 4));
        assert_eq!(ep("Lantern Hollow/Сезон 2/Серия 05.mkv"), e(2, 5));
        assert_eq!(ep("[字幕组] 灯笼谷 第2季 第05集 [1080p].mp4"), e(2, 5));
        assert_eq!(ep("[字幕組] ランタン 第12話 [1080p].mkv"), e(1, 12));
        // Fansub anime.
        assert_eq!(ep("[SubGroup] Lantern Hollow - 33 [720p].mkv"), e(1, 33));
        assert_eq!(ep("[Group] Lantern Hollow - 23 [5396CA24].mkv"), e(1, 23));
        assert_eq!(
            ep("[Group]_Lantern_Hollow_07_(1280x720_x264-AAC)_[6B7FD717].mkv"),
            e(1, 7)
        );
        assert_eq!(
            ep("[Group].Lantern.Hollow.-.09.1280x720.10bit.AAC.[24CCE81D].mkv"),
            e(1, 9)
        );
        assert_eq!(
            ep("[Group]Lantern_Hollow-01[1280x720][122E6EF8].mkv"),
            e(1, 1)
        );
        assert_eq!(ep("Lantern Hollow - 001 - The First Lantern.mkv"), e(1, 1));
        assert_eq!(
            ep("Lantern Hollow - 031 - The Resolution [Group].avi"),
            e(1, 31)
        );
        assert_eq!(ep("[Group] Lantern Hollow Ep01 (D2201EC5).mkv"), e(1, 1));
        assert_eq!(
            ep("Lantern Hollow Episode 56 [VOSTFR V2][720p][AAC].mkv"),
            e(1, 56)
        );
        assert_eq!(
            ep("[Group] Lantern Hollow #957 (1280x720 x264 AAC).mp4"),
            e(1, 957)
        );
        assert_eq!(ep("[Group] Lantern Hollow - 09v2 [720p][AAC].mkv"), e(1, 9));
        assert_eq!(
            ep("Lantern_Hollow_2_[01]_[GroupTV]_[WEBRip_1080p].mkv"),
            None
        );
        assert_eq!(
            ep("[GroupTV] Lantern_Hollow_2_[01]_[WEBRip_1080p].mkv"),
            e(1, 1)
        );
        assert_eq!(ep("[Group] Lantern Hollow 1004 [E63F2984].mkv"), e(1, 1004));
        assert_eq!(
            ep("[Group] Lantern Hollow - 1004 [E63F2984].mkv"),
            e(1, 1004)
        );
        assert_eq!(ep("Lantern Hollow S3 - 01 (1080p) [5A493522].mkv"), e(3, 1));
        assert_eq!(
            ep("[Group] Lantern Hollow - 12 (S01E12) - (WEB 1080p HEVC) [1ADD8F6D].mkv"),
            e(1, 12)
        );
        // Not episodes: a recap, a creditless opening, a batch's name, a fansub's film.
        assert_eq!(ep("[Group] Lantern Hollow - 10.5 [1080p].mkv"), None);
        assert_eq!(
            ep("[Group] Lantern Hollow - NCOP [BD 1080p FLAC] [BBC3BC68].mkv"),
            None
        );
        assert_eq!(ep("[Group] Lantern Hollow - 01~10 [1080p]"), None);
        assert_eq!(ep("[Group] Lantern Film 2 (2019) [1080p].mkv"), None);
        assert_eq!(ep("[Group] Lantern Film (2019) [1080p].mkv"), None);
        // A season's folder and a name starting with the episode.
        assert_eq!(ep("Lantern Hollow/Season 2/05 - The Bridge.mkv"), e(2, 5));
        assert_eq!(ep("Lantern Hollow/Season 2/05. The Bridge.mkv"), e(2, 5));
        assert_eq!(
            ep("Lantern Hollow/Specials/Lantern Hollow - Pilot Ep 1.mkv"),
            e(0, 1)
        );
        // An album's tracks aren't episodes.
        assert_eq!(ep("Artist - Album (2019)/01 - Song.flac"), None);
        assert_eq!(ep("Film (2019)/Film.2019.1080p.BluRay.x264.mkv"), None);
    }

    #[test]
    fn kinds_samples_and_extras() {
        assert_eq!(kind(Path::new("a.MKV")), Kind::Video);
        assert_eq!(kind(Path::new("a.flac")), Kind::Audio);
        assert_eq!(kind(Path::new("a.en.srt")), Kind::Subtitle);
        assert_eq!(kind(Path::new("a.nfo")), Kind::Text);
        assert_eq!(kind(Path::new("a.r01")), Kind::Archive);
        assert_eq!(kind(Path::new("a.001")), Kind::Archive);
        assert_eq!(kind(Path::new("a.part01.rar")), Kind::Archive);
        assert_eq!(kind(Path::new("a.z02")), Kind::Archive);
        assert_eq!(kind(Path::new("README")), Kind::Other);
        assert!(is_extra(Path::new("Movie/Sample/movie-sample.mkv")));
        assert!(is_extra(Path::new("Movie/movie.sample.mkv")));
        assert!(is_extra(Path::new("Show.S01/show.s01e01.sample.mkv")));
        assert!(is_extra(Path::new("Movie/Featurettes/Making Of.mkv")));
        assert!(is_extra(Path::new("Movie/Movie.Trailer.mp4")));
        assert!(is_extra(Path::new("Movie/Movie.Making.Of.mkv")));
        assert!(is_extra(Path::new("Show/Behind The Scenes/Day 1.mkv")));
        assert!(is_extra(Path::new(
            "[Grp] Show (BD)/NC/[Grp] Show - NCOP1 [1080p].mkv"
        )));
        assert!(is_extra(Path::new("[Grp] Show - NCED2 [1080p].mkv")));
        assert!(is_extra(Path::new("Movie/Screens/screen1.jpg")));
        assert!(!is_extra(Path::new("Movie/Movie.2019.1080p.mkv")));
        assert!(!is_extra(Path::new("Samples of Life (2019).mkv")));
        assert!(!is_extra(Path::new("Show.S01E05.The.Trailer.1080p.mkv")));
        assert!(!is_extra(Path::new("Show/Specials/Show.S00E01.mkv")));
        assert!(is_sample(Path::new("Movie/Sample/x.mkv")));
        assert!(!is_sample(Path::new("Movie/Featurettes/x.mkv")));
    }

    #[test]
    fn a_series_plays_in_episode_order_without_its_extras() {
        let f = files(&[
            ("Show/Season 1/Show.S01E10.mkv", 900),
            ("Show/Season 1/Show.S01E02.mkv", 900),
            ("Show/Season 2/Show.S02E01.mkv", 900),
            ("Show/Season 1/Show.S01E01.mkv", 900),
            ("Show/Sample/sample.mkv", 10),
            ("Show/Show.nfo", 1),
        ]);
        assert_eq!(play_order(&f), vec![3, 1, 0, 2]);
        // Names without episodes: as people sort them.
        let g = files(&[("Part 10.mp4", 1), ("Part 2.mp4", 1), ("Part 1.mp4", 1)]);
        assert_eq!(play_order(&g), vec![2, 1, 0]);
        // An album: its sounds, by track.
        let a = files(&[("02 B.flac", 1), ("01 A.flac", 1), ("cover.jpg", 1)]);
        assert_eq!(play_order(&a), vec![1, 0]);
        // Only a sample: still something to play.
        let s = files(&[("sample.mkv", 1)]);
        assert_eq!(play_order(&s), vec![0]);
        // A complete series: the specials after the seasons.
        let c = files(&[
            ("Show/Specials/Show.S00E01.Christmas.mkv", 1),
            ("Show/Season 2/Show.S02E01.mkv", 1),
            ("Show/Season 1/Show.S01E01.mkv", 1),
        ]);
        assert_eq!(play_order(&c), vec![2, 1, 0]);
    }

    #[test]
    fn each_video_finds_its_subtitles() {
        let f = files(&[
            ("Movie/Movie.2019.1080p.mkv", 900),
            ("Movie/Subs/2_English.srt", 1),
            ("Movie/Subs/3_French.srt", 1),
            ("Movie/Movie.2019.1080p.es.srt", 1),
        ]);
        // One video: every subtitle, English first, then the one beside it, then the folder.
        assert_eq!(subtitles_for(0, &f), vec![1, 3, 2]);
        let s = files(&[
            ("Show/Show.S01E01.mkv", 900),
            ("Show/Show.S01E02.mkv", 900),
            ("Show/Subs/Show.S01E01/2_English.srt", 1),
            ("Show/Subs/Show.S01E02/2_English.srt", 1),
            ("Show/Show.S01E02.fr.srt", 1),
        ]);
        assert_eq!(subtitles_for(0, &s), vec![2]);
        assert_eq!(subtitles_for(1, &s), vec![3, 4]);
        // A subtitles' folder named by the episode alone, the video named otherwise.
        let t = files(&[
            ("Pack/Lantern.Hollow.S01E01.1080p.WEB.mkv", 900),
            ("Pack/Lantern.Hollow.S01E02.1080p.WEB.mkv", 900),
            ("Pack/Subs/S01E02/English.srt", 1),
        ]);
        assert_eq!(subtitles_for(1, &t), vec![2]);
        assert!(subtitles_for(0, &t).is_empty());
        assert_eq!(
            subtitle_language(Path::new("Subs/2_English.srt")),
            Some("en")
        );
        assert_eq!(
            subtitle_language(Path::new("Show.S01E02.fr.srt")),
            Some("fr")
        );
        assert_eq!(
            subtitle_language(Path::new("Movie.en.forced.srt")),
            Some("en")
        );
        assert_eq!(subtitle_language(Path::new("Movie.pt-BR.srt")), Some("pt"));
        assert_eq!(
            subtitle_language(Path::new("Movie.eng.SDH.srt")),
            Some("en")
        );
        assert_eq!(subtitle_language(Path::new("Movie.en.hi.srt")), Some("en"));
        assert_eq!(subtitle_language(Path::new("Movie.hi.srt")), Some("hi"));
        assert_eq!(subtitle_language(Path::new("Movie.srt")), None);
    }

    #[test]
    fn natural_order() {
        assert_eq!(natural_cmp("Part 2", "Part 10"), Ordering::Less);
        assert_eq!(natural_cmp("a", "B"), Ordering::Less);
        assert_eq!(natural_cmp("ep01", "ep1"), Ordering::Equal);
    }

    /// A season pack as releases lay it out, labelled and picked from in one click.
    #[test]
    fn a_pack_is_labelled_and_picked_from() {
        let f = files(&[
            (
                "Lantern.Hollow.S01-S02/Season 1/Lantern.Hollow.S01E01.mkv",
                900,
            ), // 0
            (
                "Lantern.Hollow.S01-S02/Season 1/Lantern.Hollow.S01E02.mkv",
                900,
            ), // 1
            (
                "Lantern.Hollow.S01-S02/Season 2/Lantern.Hollow.S02E01.mkv",
                900,
            ), // 2
            (
                "Lantern.Hollow.S01-S02/Subs/Lantern.Hollow.S01E01/2_English.srt",
                1,
            ), // 3
            (
                "Lantern.Hollow.S01-S02/Subs/Lantern.Hollow.S02E01/2_English.srt",
                1,
            ), // 4
            ("Lantern.Hollow.S01-S02/Sample/sample.mkv", 10), // 5
            ("Lantern.Hollow.S01-S02/Featurettes/Making Of.mkv", 50), // 6
            ("Lantern.Hollow.S01-S02/Lantern.Hollow.nfo", 1), // 7
            (
                "Lantern.Hollow.S01-S02/Specials/Lantern.Hollow.S00E01.mkv",
                900,
            ), // 8
        ]);
        assert_eq!(label(&f[0].path), Label::Episode(Episode::new(1, 1)));
        assert_eq!(label(&f[3].path), Label::Subtitle(Some("en")));
        assert_eq!(label(&f[5].path), Label::Sample);
        assert_eq!(label(&f[6].path), Label::Extra);
        assert_eq!(label(&f[7].path), Label::Text);
        assert_eq!(label(&f[8].path), Label::Episode(Episode::new(0, 1)));
        let c = contents(&f);
        assert_eq!(c.videos, 4);
        assert_eq!(c.subtitles, 2);
        assert_eq!(c.extras, 2);
        assert_eq!(c.seasons, vec![1, 2, 0]);
        let on = |v: Vec<bool>| -> Vec<usize> { (0..v.len()).filter(|i| v[*i]).collect() };
        let all = vec![true; f.len()];
        assert_eq!(on(pick(&f, &all, Pick::Videos)), vec![0, 1, 2, 8]);
        assert_eq!(
            on(pick(&f, &all, Pick::VideosAndSubtitles)),
            vec![0, 1, 2, 3, 4, 8]
        );
        assert_eq!(
            on(pick(&f, &all, Pick::NoExtras)),
            vec![0, 1, 2, 3, 4, 7, 8]
        );
        assert_eq!(on(pick(&f, &all, Pick::Season(2))), vec![2, 4]);
        assert_eq!(on(pick(&f, &all, Pick::Season(0))), vec![8]);
        let some = pick(&f, &all, Pick::Season(1));
        assert_eq!(on(some.clone()), vec![0, 1, 3]);
        assert_eq!(on(pick(&f, &some, Pick::Invert)), vec![2, 4, 5, 6, 7, 8]);
        assert_eq!(on(pick(&f, &some, Pick::None)), Vec::<usize>::new());
        assert_eq!(on(pick(&f, &some, Pick::All)).len(), f.len());
        // Padding is never chosen.
        let mut padded = f.clone();
        padded[7].padding = true;
        assert!(!pick(&padded, &all, Pick::All)[7]);
        assert!(!pick(&padded, &vec![false; f.len()], Pick::Invert)[7]);
        // Listed: the episodes in order (the special after the seasons), the rest by name, the
        // sample and the extras last.
        let mut order: Vec<usize> = (0..f.len()).collect();
        order.sort_by(|a, b| file_order(&f[*a].path, &f[*b].path));
        assert_eq!(order, vec![0, 3, 1, 2, 4, 8, 7, 6, 5]);
        // An album: "videos only" is its sounds.
        let a = files(&[("01 A.flac", 1), ("02 B.flac", 1), ("cover.jpg", 1)]);
        assert_eq!(on(pick(&a, &[true; 3], Pick::Videos)), vec![0, 1]);
    }
}
