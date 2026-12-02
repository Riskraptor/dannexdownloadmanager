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

mod episode;
mod picks;
mod subtitles;
#[cfg(test)]
mod tests;

pub use episode::{Episode, episode, season};
pub use picks::{Contents, Label, Pick, contents, label, pick};
use subtitles::subtitle_episode;
pub use subtitles::{subtitle_language, subtitles_for};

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
pub(super) fn words(s: &str) -> Vec<String> {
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
pub(super) fn stem(path: &Path) -> String {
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

/// A file's place in [`file_order`], read from its path once: sorting by it orders as
/// `file_order` does, without reading each name again at every comparison (a torrent of tens of
/// thousands of files took seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderKey {
    extra: bool,
    episode: Option<(u32, u32, u32)>,
    not_video: bool,
    name: String,
}

impl OrderKey {
    pub fn of(path: &Path) -> OrderKey {
        let k = kind(path);
        let ep = if k == Kind::Subtitle {
            subtitle_episode(path)
        } else {
            episode(path)
        };
        OrderKey {
            extra: is_extra(path),
            episode: ep.map(episode_key),
            not_video: k != Kind::Video,
            name: path.to_string_lossy().into_owned(),
        }
    }
}

impl Ord for OrderKey {
    fn cmp(&self, o: &Self) -> Ordering {
        self.extra
            .cmp(&o.extra)
            .then_with(|| match (self.episode, o.episode) {
                (Some(x), Some(y)) => x
                    .cmp(&y)
                    .then_with(|| self.not_video.cmp(&o.not_video))
                    .then_with(|| natural_cmp(&self.name, &o.name)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => natural_cmp(&self.name, &o.name),
            })
    }
}

impl PartialOrd for OrderKey {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// `a` before `b` among a torrent's files (their paths in it): episodes in order (specials
/// last), before the names without one, those as people sort them; samples and extras after
/// the rest ("Show.S01E01.sample.mkv" after the episodes); a subtitle right after its episode's
/// video, its folder naming the episode ("Subs/Show.S01E01/2_English.srt"). Sorting many:
/// [`OrderKey`].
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
