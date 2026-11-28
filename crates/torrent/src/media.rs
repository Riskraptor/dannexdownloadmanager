//! What a torrent's files are, read from their names: videos, sounds, subtitles, samples and
//! extras, and a series' episodes ("S01E02", "1x02", "Season 1/Episode 2", "Show - 02"). The
//! player plays a torrent's videos in this order and finds each one's subtitles; Add torrent
//! groups and picks files with it. Names only: nothing here reads a file.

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
    "flv", "ogv", "3gp", "rmvb", "divx", "f4v", "asf",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "oga", "opus", "wav", "wma", "alac", "ape", "dts", "ac3",
    "eac3", "mka", "m4b", "aiff", "aif", "wv", "dsf",
];
const SUBTITLE: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "smi"];
const IMAGE: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp"];
const TEXT: &[&str] = &[
    "nfo", "txt", "url", "sfv", "md5", "sha1", "sha256", "md", "html", "htm",
];
const ARCHIVE: &[&str] = &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso"];

/// What `path` is, by its extension (a multi-part archive's `.r00`, `.001` too).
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
            && (ext.starts_with('r') || ext.starts_with('0'))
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

/// Not the release itself but a preview or a bonus: a sample, a trailer, a featurette, or
/// anything in a "Sample", "Extras", "Featurettes"... folder.
pub fn is_extra(path: &Path) -> bool {
    const FOLDERS: &[&str] = &[
        "sample",
        "samples",
        "extras",
        "extra",
        "featurettes",
        "featurette",
        "trailers",
        "trailer",
        "bonus",
        "behind the scenes",
        "deleted scenes",
        "interviews",
        "proof",
        "screens",
    ];
    let mut parts: Vec<String> = path
        .iter()
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect();
    let file = parts.pop().unwrap_or_default();
    if parts.iter().any(|p| FOLDERS.contains(&p.trim())) {
        return true;
    }
    let stem = Path::new(&file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    words(&stem)
        .iter()
        .any(|w| matches!(w.as_str(), "sample" | "trailer" | "featurette" | "teaser"))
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

/// "s01e02", "s1 e2", "s01.e02", with "e03" or "-e03" or "-03" after for a double.
fn season_episode(b: &[u8]) -> Option<Episode> {
    for i in 0..b.len() {
        if b[i] != b's' || !boundary(b, i) {
            continue;
        }
        let Some((season, mut j)) = digits(b, i + 1, 2) else {
            continue;
        };
        if j < b.len() && matches!(b[j], b' ' | b'.' | b'_' | b'-') {
            j += 1;
        }
        if j >= b.len() || b[j] != b'e' {
            continue;
        }
        let Some((episode, mut k)) = digits(b, j + 1, 4) else {
            continue;
        };
        let mut ep = Episode::new(season, episode);
        // A double: "e02e03", "e02-e03", "e02-03".
        if k < b.len() && b[k] == b'-' {
            k += 1;
        }
        if k < b.len() && b[k] == b'e' {
            k += 1;
        }
        if let Some((last, _)) = digits(b, k, 4)
            && last > episode
            && last - episode <= 10
        {
            ep.last = last;
        }
        return Some(ep);
    }
    None
}

/// "1x02", never a size such as "1920x1080" nor a codec such as "x264".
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
        if end < b.len() && b[end].is_ascii_alphanumeric() {
            continue;
        }
        if season > 0 {
            return Some(Episode::new(season, episode));
        }
    }
    None
}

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

/// "Show - 02", "Show - 02 [1080p]", "[Group] Show - 102v2": an anime-style number after " - ",
/// never a year nor a resolution.
fn dash_number(s: &str) -> Option<u32> {
    let at = s.rfind(" - ")?;
    let rest = &s[at + 3..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if !(2..=3).contains(&end) {
        return None;
    }
    let tail = rest[end..]
        .trim_start_matches('v')
        .trim_start_matches(char::is_numeric);
    if !(tail.is_empty() || tail.starts_with([' ', '[', '(', '.', '_'])) {
        return None;
    }
    rest[..end].parse().ok()
}

/// The season a folder names: "Season 2", "S02", "Series 2".
fn folder_season(folder: &str) -> Option<u32> {
    let w = words(folder);
    if let Some(n) = after_word(&w, &["season", "series", "saison", "temporada", "staffel"]) {
        return Some(n);
    }
    w.iter().find_map(|word| {
        let rest = word.strip_prefix('s')?;
        (!rest.is_empty() && rest.len() <= 2 && rest.bytes().all(|b| b.is_ascii_digit()))
            .then(|| rest.parse().ok())
            .flatten()
    })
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
    let folders: Vec<String> = path
        .parent()
        .map(|p| p.iter().map(|f| f.to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    let season = after_word(&w, &["season", "series", "saison", "temporada", "staffel"])
        .or_else(|| folders.iter().rev().find_map(|f| folder_season(f)));
    let episode = after_word(&w, &["episode", "ep", "e", "episodio", "folge", "part"])
        .or_else(|| dash_number(&name));
    episode.map(|e| Episode::new(season.unwrap_or(1), e))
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

/// The files a player plays, in order (indexes into `files`): the videos (the sounds when there
/// are no videos), no padding, samples or extras (unless there's nothing else), by season and
/// episode when they name one, the rest by name.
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
    let key = |i: usize| {
        (
            episode(&files[i].path),
            files[i].path.to_string_lossy().into_owned(),
        )
    };
    list.sort_by(|&a, &b| {
        let ((ea, na), (eb, nb)) = (key(a), key(b));
        match (ea, eb) {
            (Some(x), Some(y)) => x.cmp(&y).then_with(|| natural_cmp(&na, &nb)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => natural_cmp(&na, &nb),
        }
    });
    list
}

/// A subtitle file's language, from its name ("Movie.en.srt", "2_English.srt", "Show.S01E01.FR.srt"):
/// an ISO 639-1 code such as "en". None when the name gives none.
pub fn subtitle_language(path: &Path) -> Option<&'static str> {
    const LANGS: &[(&str, &[&str])] = &[
        ("en", &["en", "eng", "english"]),
        ("fr", &["fr", "fre", "fra", "french", "francais"]),
        (
            "es",
            &["es", "spa", "spanish", "espanol", "castellano", "latino"],
        ),
        ("pt", &["pt", "por", "portuguese", "ptbr", "brazilian"]),
        ("de", &["de", "ger", "deu", "german", "deutsch"]),
        ("it", &["it", "ita", "italian", "italiano"]),
        ("nl", &["nl", "dut", "nld", "dutch"]),
        ("ru", &["ru", "rus", "russian"]),
        ("ar", &["ar", "ara", "arabic"]),
        ("zh", &["zh", "chi", "zho", "chinese", "chs", "cht"]),
        ("ja", &["ja", "jpn", "japanese"]),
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
    let stem = path.file_stem()?.to_string_lossy();
    // The language is usually the name's last words: "Movie.2019.1080p.en.srt", "3_English.srt".
    words(&stem).iter().rev().take(3).find_map(|w| {
        LANGS
            .iter()
            .find(|(_, names)| names.contains(&w.as_str()))
            .map(|(code, _)| *code)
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
                || (ep.is_some() && episode(p) == ep)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn e(s: u32, ep: u32) -> Option<Episode> {
        Some(Episode::new(s, ep))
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
        assert_eq!(
            ep("Show.S01E01E02.mkv"),
            Some(Episode {
                season: 1,
                episode: 1,
                last: 2
            })
        );
        assert_eq!(
            ep("Show.S01E01-E02.mkv"),
            Some(Episode {
                season: 1,
                episode: 1,
                last: 2
            })
        );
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

    #[test]
    fn kinds_samples_and_extras() {
        assert_eq!(kind(Path::new("a.MKV")), Kind::Video);
        assert_eq!(kind(Path::new("a.flac")), Kind::Audio);
        assert_eq!(kind(Path::new("a.en.srt")), Kind::Subtitle);
        assert_eq!(kind(Path::new("a.nfo")), Kind::Text);
        assert_eq!(kind(Path::new("a.r01")), Kind::Archive);
        assert_eq!(kind(Path::new("a.001")), Kind::Archive);
        assert_eq!(kind(Path::new("README")), Kind::Other);
        assert!(is_extra(Path::new("Movie/Sample/movie-sample.mkv")));
        assert!(is_extra(Path::new("Movie/movie.sample.mkv")));
        assert!(is_extra(Path::new("Movie/Featurettes/Making Of.mkv")));
        assert!(is_extra(Path::new("Movie/Movie.Trailer.mp4")));
        assert!(!is_extra(Path::new("Movie/Movie.2019.1080p.mkv")));
        assert!(!is_extra(Path::new("Samples of Life (2019).mkv")));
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
        assert_eq!(
            subtitle_language(Path::new("Subs/2_English.srt")),
            Some("en")
        );
        assert_eq!(
            subtitle_language(Path::new("Show.S01E02.fr.srt")),
            Some("fr")
        );
        assert_eq!(subtitle_language(Path::new("Movie.srt")), None);
    }

    #[test]
    fn natural_order() {
        assert_eq!(natural_cmp("Part 2", "Part 10"), Ordering::Less);
        assert_eq!(natural_cmp("a", "B"), Ordering::Less);
        assert_eq!(natural_cmp("ep01", "ep1"), Ordering::Equal);
    }
}
