//! The names people say, read from a file's name and folders: a series' show
//! ("Show.Name.S01E02.1080p.WEB" → "Show Name"; its season's or release's folder when the name
//! has only the episode), an episode's own title, a film's title and year
//! ("The.Film.2019.1080p.BluRay" → "The Film", 2019), an album (its folder) and a track (its
//! number taken off). Names only: nothing here reads a file.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// Where an episode's marker starts: "S01E02", "s1 e2", "S01.E02", "1x02", "Season 2",
/// "Episode 5", " - 07" (fansubs), " #957", "第01話".
static EPISODE_MARK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)(?:\bs\d{1,4}\s?[._ -]?\s?ep?\.?\s?\d{1,4}",
        r"|\b\d{1,2}x\d{2,3}\b",
        r"|\b(?:season|series|staffel|temporada|saison|stagione|seizoen)[\s._-]*\d{1,4}",
        r"|\b(?:episode|episodio|épisode|folge|ep|cap(?:itulo)?)\.?[\s._-]*\d{1,4}",
        r"|\s-\s#?\d{1,4}(?:v\d)?(?:\s|$|\[|\()",
        r"|\s#\d{1,4}\b",
        r"|第\s*\d+\s*[話话集])"
    ))
});

/// A season alone in a release folder's name ("Show.S01.1080p").
static SEASON_MARK: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bs\d{1,2}\b"));

/// What a release's name says after its title: its quality, source and encoding.
static QUALITY: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:2160p|1080p|1080i|720p|576p|480p|4k|uhd|hdr10|hdr|web[-. ]?dl|web[-. ]?rip",
        r"|blu[-. ]?ray|bdrip|brrip|bdremux|remux|hdtv|hdrip|dvdrip|x264|x265|h[ .]?264",
        r"|h[ .]?265|hevc|av1|xvid|divx|aac\d?|e?ac3|ddp?\d(?:[ .]\d)?|dts|atmos|10bit|8bit)\b"
    ))
});

/// A year where a release's name puts it ("The.Film.2019.1080p", "The Film (2019)"). Its end is
/// a word's (`\b`), not a separator taken: the next year's separator stays for it.
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[ ._\[(-])((?:19|20)\d{2})\b"));

/// A year in brackets at the end of a plain title ("The Film (2019)").
static YEAR_END: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\(((?:19|20)\d{2})\)\s*$"));

/// A tag in brackets: "[Group]", "[1080p]", "{x265}".
static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"\[[^\]]*\]|\{[^}]*\}"));

/// yt-dlp's video id at the end of its file names ("Title [dQw4w9WgXcQ]"; its underscores are
/// spaces by then).
static VIDEO_ID: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\[[A-Za-z0-9 _-]{11}\]$"));

/// A season's own folder: "Season 2", "S02", "Staffel 2", "Specials".
static SEASON_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^\s*(?:(?:season|series|staffel|temporada|saison|stagione|seizoen|s)[\s._-]*\d{1,4}\b|specials?\s*$)",
    )
});

/// A track's number before its title: "01 - ", "01. ", "1-02 ".
static TRACK_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*(?:\d{1,2}-)?\d{1,3}\s*(?:[-._)]\s*|\s+)"));

/// Folders a release keeps beside its videos: passed over on the way to the show's.
const BESIDE: &[&str] = &[
    "subs",
    "subtitles",
    "sample",
    "samples",
    "extras",
    "featurettes",
];

/// Folders that say nothing of what is in them (where downloads go): a show isn't looked for
/// above them.
const GENERIC: &[&str] = &[
    "video",
    "videos",
    "movies",
    "films",
    "tv",
    "tv shows",
    "shows",
    "series",
    "downloads",
    "download",
    "torrents",
    "music",
    "desktop",
    "documents",
];

/// `s` as a title: tags in brackets left out, dots and underscores as the spaces they stand
/// for, its ends trimmed of separators, its spaces single.
pub fn clean(s: &str) -> String {
    let s = TAG.replace_all(s, " ");
    let s = s.replace('_', " ");
    let dots = s.matches('.').count();
    let spaces = s.matches(' ').count();
    let s = if dots > spaces {
        s.replace('.', " ")
    } else {
        s
    };
    let mut out = s.split_whitespace().collect::<Vec<_>>().join(" ");
    out = out.replace("()", "");
    // A bracket whose other half was cut off goes too: "The Film (".
    out.trim_start_matches(|c: char| c.is_whitespace() || " -._,:;+)]}".contains(c))
        .trim_end_matches(|c: char| c.is_whitespace() || " -._,:;+([{".contains(c))
        .to_owned()
}

/// What a show is grouped by: its name's letters and digits, lowercase.
pub fn key(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// `s` up to the first of `marks` found in it (where it is cut), else whole.
fn before<'a>(s: &'a str, marks: &[&Regex]) -> (&'a str, bool) {
    let at = marks
        .iter()
        .filter_map(|m| m.find(s).map(|f| f.start()))
        .min();
    match at {
        Some(at) => (&s[..at], true),
        None => (s, false),
    }
}

/// The file's name without its folders and extension, its underscores as the spaces they stand
/// for (a word's edge is then found: "show_name_1x02").
fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().replace('_', " "))
        .unwrap_or_default()
}

/// Leading tags off: "[Group] Show - 07" → "Show - 07".
pub fn untagged_start(s: &str) -> &str {
    let mut s = s.trim_start();
    while s.starts_with('[') || s.starts_with('{') {
        let close = if s.starts_with('[') { ']' } else { '}' };
        match s.find(close) {
            Some(end) => s = s[end + 1..].trim_start(),
            None => break,
        }
    }
    s
}

/// A series' show, from the name before its episode ("Show.Name.S01E02" → "Show Name"), else
/// from its folders (a season's folder skipped: "Show/Season 1/05 - Title.mkv" → "Show"; a
/// release folder cut at its season or quality: "Show.S01.1080p/..." → "Show"). None when
/// neither says.
pub fn show_name(path: &Path) -> Option<String> {
    let stem = stem(path);
    let name = untagged_start(&stem);
    let (prefix, marked) = before(name, &[&EPISODE_MARK]);
    if marked {
        let (prefix, _) = before(prefix, &[&QUALITY]);
        let show = clean(prefix);
        if !show.is_empty() {
            return Some(show);
        }
    }
    for folder in path.ancestors().skip(1).take(3) {
        let Some(name) = folder.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            break;
        };
        let lower = name.trim().to_lowercase();
        if SEASON_FOLDER.is_match(&name) || BESIDE.contains(&lower.as_str()) {
            continue;
        }
        if GENERIC.contains(&lower.as_str()) {
            return None;
        }
        let (prefix, _) = before(
            untagged_start(&name),
            &[&EPISODE_MARK, &SEASON_MARK, &QUALITY],
        );
        let show = clean(prefix);
        if !show.is_empty() {
            return Some(show);
        }
    }
    None
}

/// An episode's own title, after its marker ("Show.S01E02.The.Title.1080p" → "The Title").
pub fn episode_title(path: &Path) -> Option<String> {
    let stem = stem(path);
    let m = EPISODE_MARK.find(&stem)?;
    let rest = &stem[m.end()..];
    // The rest of the marker: more digits, a version, a double's other episodes ("E01E02",
    // "E01-E02", "-02").
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    static DOUBLE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?i)(?:v\d|[-.]?e\d{1,4}|-\d{1,3})*"));
    let rest = &rest[DOUBLE.find(rest).map_or(0, |d| d.end())..];
    let (title, _) = before(rest, &[&QUALITY, &TAG]);
    let title = clean(title);
    (!title.is_empty() && !title.chars().all(|c| c.is_ascii_digit())).then_some(title)
}

/// The name says that it is a series', an episode or a whole season ("Show.S01.1080p").
pub fn series_like(name: &str) -> bool {
    let name = name.replace('_', " ");
    EPISODE_MARK.is_match(&name) || SEASON_MARK.is_match(&name)
}

/// A film's title and year: a release's name cut at its year or quality
/// ("The.Film.2019.1080p" → "The Film", 2019), a plain title with its year in brackets taken off
/// ("The Film (2019)"), yt-dlp's video id taken off ("Title [dQw4w9WgXcQ]").
pub fn movie_title(path: &Path) -> (String, Option<u32>) {
    let stem = stem(path);
    let stem = VIDEO_ID.replace(&stem, "").into_owned();
    let name = untagged_start(&stem).to_owned();
    let release = !name.contains(' ') || QUALITY.is_match(&name);
    if release {
        // The first year past the start (a title may be a year: "2012.2009.1080p").
        let year = YEAR
            .captures_iter(&name)
            .filter_map(|c| c.get(1))
            .find(|y| y.start() > 0);
        let quality = QUALITY.find(&name).map(|q| q.start());
        let (cut, year) = match (year, quality) {
            (Some(y), Some(q)) if q < y.start() => (Some(q), None),
            (Some(y), _) => (Some(y.start()), y.as_str().parse().ok()),
            (None, q) => (q, None),
        };
        let title = clean(&name[..cut.unwrap_or(name.len())]);
        if !title.is_empty() {
            return (title, year);
        }
        return (clean(&name), None);
    }
    if let Some(c) = YEAR_END.captures(&name) {
        let title = clean(&name[..c.get(0).map_or(name.len(), |m| m.start())]);
        if !title.is_empty() {
            return (title, c.get(1).and_then(|y| y.as_str().parse().ok()));
        }
    }
    let title = clean(&name);
    if title.is_empty() {
        (stem.clone(), None)
    } else {
        (title, None)
    }
}

/// `folder` says nothing of what is in it (a downloads folder, DDM's Music or Video): its songs
/// aren't an album.
pub fn generic(folder: &Path) -> bool {
    folder.file_name().is_some_and(|n| {
        let n = n.to_string_lossy().to_lowercase();
        GENERIC.contains(&n.as_str()) || n == "audio"
    })
}

/// The name reads as a film's release: a release's tags ("1080p", "BluRay", "x265") or a year
/// where a film's name puts it ("The.Film.2019", "The Film (2019)").
pub fn film_like(path: &Path) -> bool {
    QUALITY.is_match(&stem(path)) || movie_title(path).1.is_some()
}

/// A clip's title: its name, yt-dlp's video id taken off ("Paper Crane [dQw4w9WgXcQ]" →
/// "Paper Crane").
pub fn clip_title(path: &Path) -> String {
    let stem = stem(path);
    let title = clean(&VIDEO_ID.replace(&stem, ""));
    if title.is_empty() { stem } else { title }
}

/// An album: the folder its track is in ("Artist - Album (2019) [FLAC]" → "Artist - Album
/// (2019)").
pub fn album_name(path: &Path) -> String {
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = clean(&folder);
    if name.is_empty() { folder } else { name }
}

/// A track's title: its number taken off ("01 - First Song" → "First Song").
pub fn track_title(path: &Path) -> String {
    let stem = stem(path);
    let rest = TRACK_NUMBER.replace(&stem, "");
    let title = clean(&rest);
    if title.is_empty() {
        clean(&stem)
    } else {
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(p: &str) -> Option<String> {
        show_name(Path::new(p))
    }

    #[test]
    fn shows_from_names_and_folders() {
        assert_eq!(
            show("Show.Name.S01E02.1080p.WEB.mkv").as_deref(),
            Some("Show Name")
        );
        assert_eq!(
            show("Show Name - S01E02 - Pilot.mkv").as_deref(),
            Some("Show Name")
        );
        assert_eq!(
            show("show_name_1x02_title.avi").as_deref(),
            Some("show name")
        );
        assert_eq!(
            show("[Group] Anime Title - 07v2 [1080p][ABCD1234].mkv").as_deref(),
            Some("Anime Title")
        );
        assert_eq!(
            show("Doctor Who (2005) S01E01.mkv").as_deref(),
            Some("Doctor Who (2005)")
        );
        // The name has only the episode: the show's folder, the season's skipped.
        assert_eq!(
            show("D:/TV/The Show/Season 1/05 - Title.mkv").as_deref(),
            Some("The Show")
        );
        assert_eq!(
            show("D:/T/Show.Name.S01.1080p.WEB/E05.mkv").as_deref(),
            Some("Show Name")
        );
        // Where downloads go says nothing: no show.
        assert_eq!(show("C:/Users/x/Downloads/Episode 5.mp4"), None);
        assert_eq!(key("Show Name"), key("show.name"));
        assert_eq!(key("Show: Name!"), "show name");
    }

    #[test]
    fn episode_titles_after_their_marker() {
        let title = |p: &str| episode_title(Path::new(p));
        assert_eq!(
            title("Show.S01E02.The.Title.1080p.WEB.mkv").as_deref(),
            Some("The Title")
        );
        assert_eq!(
            title("Show - S01E01E02 - Two Parts.mkv").as_deref(),
            Some("Two Parts")
        );
        assert_eq!(title("Show.S01E03.mkv"), None);
        assert_eq!(title("[G] Show - 07 [1080p].mkv"), None);
    }

    #[test]
    fn films_titles_and_years() {
        let m = |p: &str| movie_title(Path::new(p));
        assert_eq!(
            m("The.Film.2019.1080p.BluRay.x264.mkv"),
            ("The Film".into(), Some(2019))
        );
        assert_eq!(
            m("The Film (2019) [1080p].mkv"),
            ("The Film".into(), Some(2019))
        );
        assert_eq!(m("2012.2009.720p.mkv"), ("2012".into(), Some(2009)));
        assert_eq!(m("The Film (2019).mp4"), ("The Film".into(), Some(2019)));
        assert_eq!(m("Big Buck Bunny.mp4"), ("Big Buck Bunny".into(), None));
        assert_eq!(
            m("A talk about Rust [dQw4w9WgXcQ].webm"),
            ("A talk about Rust".into(), None)
        );
        assert_eq!(
            m("My Trip 2019 Vlog.mp4"),
            ("My Trip 2019 Vlog".into(), None)
        );
        assert_eq!(m("Film.1080p.mkv"), ("Film".into(), None));
    }

    #[test]
    fn albums_and_tracks() {
        assert_eq!(
            album_name(Path::new("M/Artist - Album (2019) [FLAC]/01 - Song.flac")),
            "Artist - Album (2019)"
        );
        assert_eq!(track_title(Path::new("01 - First Song.mp3")), "First Song");
        assert_eq!(track_title(Path::new("1-02 Second.flac")), "Second");
        assert_eq!(track_title(Path::new("07. Seven.ogg")), "Seven");
        assert_eq!(
            track_title(Path::new("Podcast_Episode.mp3")),
            "Podcast Episode"
        );
        assert_eq!(clean("Some.Release.Name"), "Some Release Name");
        assert_eq!(clean("  - Name -  "), "Name");
    }
}
