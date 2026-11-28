//! A series' episode read from a file's name and folders: "S01E02" and its doubles, "1x02",
//! the words of other languages ("Staffel 2", "Cap.201", "第01話"), fansub numbering ("[Group]
//! Show - 07v2"), a season's folder ("Season 2/05 - Title", "Specials").

use super::*;

/// A series' episode: its season (1 when the name gives none) and episode, and the last episode
/// of a double ("S01E01E02", "S01E01-E02"; the same as `episode` for one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Episode {
    pub season: u32,
    pub episode: u32,
    pub last: u32,
}

impl Episode {
    pub(super) fn new(season: u32, episode: u32) -> Episode {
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
