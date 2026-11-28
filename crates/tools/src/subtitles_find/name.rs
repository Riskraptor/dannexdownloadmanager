//! A video's name read as releases are named: the title, the year, a series' season and episode,
//! the release's group ("...x264-GRP", "[Group] Show - 07"), its source (WEB-DL, BluRay, HDTV,
//! DVD) and resolution, and its words. A file named without them ("abc123.mkv", "S01E02.mkv")
//! takes what its folder's name says.

use serde::{Deserialize, Serialize};

/// Where a release was taken from: subtitles made for one source are timed for its releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// WEB-DL, WEBRip, WEB (a streaming service's copy).
    Web,
    /// BluRay, BDRip, BRRip, Remux.
    BluRay,
    /// HDTV, PDTV.
    Tv,
    /// DVDRip, DVD.
    Dvd,
}

/// What a name says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// The film's title, or the series' name ("The Expanse").
    pub title: String,
    pub year: Option<u32>,
    /// A series' season and episode.
    pub episode: Option<(u32, u32)>,
    /// The release group ("NTb").
    pub group: Option<String>,
    pub source: Option<Source>,
    /// 2160, 1080, 720, 576, 480.
    pub resolution: Option<u32>,
    /// Every word of the name, lowercase (for comparing release names).
    pub words: Vec<String>,
}

const VIDEO_EXT: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "vob",
    "flv", "ogv", "3gp", "rmvb", "divx", "f4v", "asf", "mk3d",
];

/// Words that end a title (what follows is about the release).
const MARKERS: &[&str] = &[
    "proper",
    "repack",
    "internal",
    "extended",
    "unrated",
    "remastered",
    "directors",
    "dc",
    "imax",
    "multi",
    "dual",
    "dubbed",
    "subbed",
    "complete",
    "limited",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "av1",
    "xvid",
    "divx",
    "10bit",
    "8bit",
    "hdr",
    "hdr10",
    "dv",
    "aac",
    "ac3",
    "dts",
    "ddp",
    "dd5",
    "atmos",
    "uhd",
    "4k",
];

/// A source's words.
fn source_of(w: &str) -> Option<Source> {
    Some(match w {
        "webdl" | "webrip" | "web" | "amzn" | "nf" | "dsnp" | "hmax" | "atvp" | "hulu" => {
            Source::Web
        }
        "bluray" | "bdrip" | "brrip" | "bdremux" | "remux" | "bd" | "bdmv" => Source::BluRay,
        "hdtv" | "pdtv" | "sdtv" | "dvb" => Source::Tv,
        "dvdrip" | "dvd" | "dvdscr" | "dvd5" | "dvd9" => Source::Dvd,
        _ => return None,
    })
}

fn resolution_of(w: &str) -> Option<u32> {
    match w {
        "4k" | "uhd" => return Some(2160),
        _ => {}
    }
    let n = w
        .strip_suffix('p')
        .or_else(|| w.strip_suffix('i'))?
        .parse::<u32>()
        .ok()?;
    [2160, 1440, 1080, 720, 576, 480, 360]
        .contains(&n)
        .then_some(n)
}

fn year_of(w: &str) -> Option<u32> {
    let y: u32 = (w.len() == 4).then(|| w.parse().ok()).flatten()?;
    (1900..=2099).contains(&y).then_some(y)
}

/// "s01e02", "s1e2", "1x02": a season and an episode.
fn episode_of(w: &str) -> Option<(u32, u32)> {
    if let Some(rest) = w.strip_prefix('s') {
        let (s, e) = rest.split_once('e')?;
        let e: String = e.chars().take_while(char::is_ascii_digit).collect();
        if !s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()) && !e.is_empty() {
            return Some((s.parse().ok()?, e.parse().ok()?));
        }
        return None;
    }
    let (s, e) = w.split_once('x')?;
    if (1..=2).contains(&s.len())
        && (2..=3).contains(&e.len())
        && s.bytes().chain(e.bytes()).all(|b| b.is_ascii_digit())
    {
        return Some((s.parse().ok()?, e.parse().ok()?));
    }
    None
}

/// "s01" alone (a season pack's folder).
fn season_only(w: &str) -> bool {
    w.strip_prefix('s')
        .is_some_and(|n| (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The name without its video extension.
fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((s, ext)) if VIDEO_EXT.contains(&ext.to_ascii_lowercase().as_str()) => s,
        _ => name,
    }
}

/// Words split at anything but letters and digits, the source names that hold a hyphen kept
/// whole ("WEB-DL" → "webdl").
fn split(s: &str) -> Vec<String> {
    let lower = s.to_lowercase();
    let mut joined = lower.clone();
    for (from, to) in [
        ("web-dl", "webdl"),
        ("web-rip", "webrip"),
        ("web.dl", "webdl"),
        ("blu-ray", "bluray"),
        ("dvd-rip", "dvdrip"),
        ("hd-rip", "hdrip"),
        ("bd-rip", "bdrip"),
        ("br-rip", "brrip"),
        ("ddp5.1", "ddp"),
        ("dd5.1", "dd5"),
        ("h.264", "h264"),
        ("h.265", "h265"),
    ] {
        joined = joined.replace(from, to);
    }
    joined
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The same split, keeping each word's own case (for the title as shown).
fn split_cased(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '&')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The release group: "-GRP" at the end, or "[Group]" before the name (fansubs).
fn group_of(stem: &str) -> Option<String> {
    let trimmed = stem.trim();
    if let Some(rest) = trimmed.strip_prefix('[')
        && let Some((g, _)) = rest.split_once(']')
        && !g.trim().is_empty()
    {
        return Some(g.trim().to_owned());
    }
    // Trailing tags in brackets ("...-GRP[rarbg]", "...-GRP (1)") aren't the group.
    let mut s = trimmed;
    while let Some(open) = s.rfind(['[', '(']) {
        if s.ends_with([']', ')']) {
            s = s[..open].trim_end();
        } else {
            break;
        }
    }
    let (_, g) = s.rsplit_once('-')?;
    let g = g.trim();
    // "WEB-DL", "Blu-ray", "DVD-Rip" end a name without a group.
    let half = matches!(g.to_ascii_lowercase().as_str(), "dl" | "rip" | "ray");
    (!g.is_empty()
        && !half
        && g.len() <= 20
        && g.chars().all(|c| c.is_ascii_alphanumeric())
        && year_of(g).is_none()
        && resolution_of(&g.to_ascii_lowercase()).is_none()
        && source_of(&g.to_ascii_lowercase()).is_none())
    .then(|| g.to_owned())
}

/// Read `name` (a video's file name). `episode`: a series' season and episode found by a finer
/// reader (the app's `mdm_torrent::media::episode`), else read here ("S01E02", "1x02").
pub fn parse(name: &str, folder: Option<&str>, episode: Option<(u32, u32)>) -> Parsed {
    let mut p = parse_one(name);
    if episode.is_some() {
        p.episode = episode;
    }
    // A name that says nothing of the release: its folder's ("Movie.2010.1080p.BluRay-GRP/
    // grp-movie.mkv", "Show.S01.1080p.WEB-DL-GRP/S01E02.mkv").
    let thin = p.title.is_empty()
        || (p.year.is_none()
            && p.source.is_none()
            && p.resolution.is_none()
            && p.episode.is_none()
            && p.words.len() <= 2);
    if let Some(f) = folder.filter(|f| !f.trim().is_empty()) {
        let f = parse_one(f);
        if thin && !f.title.is_empty() {
            p.title = f.title;
        }
        p.year = p.year.or(f.year);
        p.source = p.source.or(f.source);
        p.resolution = p.resolution.or(f.resolution);
        if p.group.is_none() || thin {
            p.group = f.group.or(p.group);
        }
        for w in f.words {
            if !p.words.contains(&w) {
                p.words.push(w);
            }
        }
    }
    p
}

fn parse_one(name: &str) -> Parsed {
    let stem = stem(name);
    let group = group_of(stem);
    // A fansub's group goes before the title: left out of it.
    let body = match stem
        .trim()
        .strip_prefix('[')
        .and_then(|r| r.split_once(']'))
    {
        Some((_, rest)) => rest,
        None => stem,
    };
    let words = split(body);
    let cased = split_cased(body);
    let mut p = Parsed {
        group,
        words: split(stem),
        ..Default::default()
    };
    // Where the title ends: the first word about the release (a year that isn't the first word,
    // an episode, a resolution, a source, a codec...).
    let mut end = words.len();
    for (i, w) in words.iter().enumerate() {
        if let Some(e) = episode_of(w) {
            p.episode = p.episode.or(Some(e));
            end = end.min(i);
        } else if season_only(w) || w == "season" {
            end = end.min(i);
        } else if let Some(r) = resolution_of(w) {
            p.resolution = p.resolution.or(Some(r));
            end = end.min(i);
        } else if let Some(s) = source_of(w) {
            p.source = p.source.or(Some(s));
            end = end.min(i);
        } else if MARKERS.contains(&w.as_str()) {
            end = end.min(i);
        }
    }
    // The year: the last one before the release's words, never the title's only word ("1917").
    for i in (1..end.min(words.len())).rev() {
        if let Some(y) = year_of(&words[i]) {
            p.year = Some(y);
            end = i;
            break;
        }
    }
    // "Show - 07" (fansubs): the episode after a dash, the title before it.
    if p.episode.is_none()
        && let Some((left, right)) = body.rsplit_once(" - ")
    {
        let n: String = right
            .trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if (1..=4).contains(&n.len()) {
            p.episode = n.parse().ok().map(|e| (1, e));
            p.title = split_cased(left).join(" ");
            return p;
        }
    }
    // The title in its own case: the same words, as many as before the release's.
    let mut title: Vec<String> = Vec::new();
    let mut taken = 0;
    for c in &cased {
        if taken >= end {
            break;
        }
        // A cased word may hold several split ones ("O'Brien" is one, "WEB-DL" one).
        taken += split(c).len().max(1);
        title.push(c.clone());
    }
    p.title = title.join(" ");
    p
}

/// `a` and `b` as alike as titles go: the share of their words in common (0 to 1), "the", "a"
/// and punctuation aside.
pub(super) fn title_likeness(a: &str, b: &str) -> f32 {
    let key = |s: &str| -> Vec<String> {
        split(s)
            .into_iter()
            .filter(|w| !matches!(w.as_str(), "the" | "a" | "an" | "and" | "of"))
            .collect()
    };
    let (x, y) = (key(a), key(b));
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    let common = x.iter().filter(|w| y.contains(w)).count();
    (2 * common) as f32 / (x.len() + y.len()) as f32
}

/// The words of a release name, lowercase (for comparing).
pub(super) fn release_words(s: &str) -> Vec<String> {
    split(s)
}

/// A release name's source.
pub(super) fn release_source(words: &[String]) -> Option<Source> {
    words.iter().find_map(|w| source_of(w))
}

/// A release name's resolution.
pub(super) fn release_resolution(words: &[String]) -> Option<u32> {
    words.iter().find_map(|w| resolution_of(w))
}
