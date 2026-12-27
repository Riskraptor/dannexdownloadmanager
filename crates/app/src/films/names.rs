//! The titles a torrent's name may mean, the likeliest first ([`readings`]). Names are written in
//! many ways: the site it is from before the title, the year before or after an "Extended Cut",
//! two titles with "AKA" or in two alphabets, a title that ends with a year of its own
//! ("Blade Runner 2049 2017"). Each way is one reading; which of them is a film's title is for
//! The Movie Database to say (`find`).

use std::sync::LazyLock;

use regex::Regex;

use crate::library::naming::{clean, untagged_start};

/// One title a name may mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub title: String,
    pub year: Option<u16>,
}

/// The most of them for one name.
const MOST: usize = 6;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// The site a name says it is from, before the title: "www.site.org - ", "Site.com - ".
static SITE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)^[\s\[(]*(?:https?://)?(?:www[ .][\w-]+[ .][a-z]{2,6}\b",
        r"|[\w-]+\.(?:com|org|net|info|io|cc|me|tv|to|ru|pl|in|lol|mx|ws|xyz|site|club)\b[\s\])]*[-–|])",
        r"[\s\-–|.\])]*"
    ))
});

/// What no title has in it: the picture's quality, where it is from, how it is packed.
static STRONG: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:\d{3,4}[pi]|4k|uhd|hdr(?:10)?(?:\+|\b)|web[-. ]?dl|web[-. ]?rip|blu[-. ]?ray|bdrip|brrip",
        r"|bd[-. ]?remux|remux|hdtv|pdtv|hd[-. ]?rip|dvd[-. ]?rip|dvd[-. ]?scr|dvd[59]|hd[-. ]?cam|cam[-. ]?rip",
        r"|hd[-. ]?ts|hd[-. ]?tc|telesync|telecine|vhs[-. ]?rip|[xh][. ]?26[45]|hevc|av1|xvid|divx",
        r"|aac(?:\d|\b)|e?ac3|ddp?\d(?:[ .]\d)?|dts|atmos|truehd|(?:8|10|12)[- ]?bits?)"
    ))
});

static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[ .\[({-])((?:19|20)\d{2})\b"));

/// Between two titles of one film.
static BETWEEN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:a\.?k\.?a\.?|/|\|)\s+"));

/// A studio's name before a title, which isn't in it.
static STUDIO: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:walt )?(?:disney pixar'?s?|disney'?s|marvel'?s|marvel studios'?|pixar'?s) ")
});

/// Words after a title that aren't in it, when nothing else follows them.
const AFTER: &[&str] = &[
    "extended",
    "cut",
    "directors",
    "director's",
    "theatrical",
    "unrated",
    "uncut",
    "uncensored",
    "remastered",
    "remaster",
    "restored",
    "imax",
    "proper",
    "repack",
    "rerip",
    "internal",
    "limited",
    "multi",
    "dual",
    "audio",
    "dubbed",
    "subbed",
    "dub",
    "sub",
    "subs",
    "esub",
    "esubs",
    "subtitles",
    "vostfr",
    "truefrench",
    "french",
    "german",
    "deutsch",
    "italian",
    "ita",
    "eng",
    "english",
    "spanish",
    "latino",
    "castellano",
    "hindi",
    "tamil",
    "telugu",
    "malayalam",
    "russian",
    "rus",
    "nf",
    "amzn",
    "dsnp",
    "hmax",
    "hulu",
    "atvp",
    "web",
    "hd",
    "fhd",
    "cam",
    "ts",
    "tc",
    "dvd",
    "scr",
    "screener",
    "bd",
    "3d",
    "hsbs",
    "sbs",
    "mp3",
    "complete",
    "edition",
    "anniversary",
    "collectors",
    "collector's",
    "criterion",
    "colorized",
    "hybrid",
    "hq",
    "org",
    "miniseries",
];

/// The same, only as these two together: alone each is a word of many titles ("The Final",
/// "Open Film").
const AFTER_TWO: &[(&str, &str)] = &[
    ("full", "movie"),
    ("full", "film"),
    ("open", "matte"),
    ("final", "cut"),
    ("special", "edition"),
    ("ultimate", "edition"),
    ("ultimate", "cut"),
    ("read", "nfo"),
    ("tv", "series"),
    ("tv", "movie"),
    ("complete", "series"),
];

/// The name has something only a release's has ("HDCAM", "DVDScr", "1080p").
pub fn tagged(name: &str) -> bool {
    STRONG.is_match(&name.replace('_', " "))
}

/// The year now, and the next one's: films are named before they come out.
fn latest() -> u16 {
    let years = crate::library::unix_now() / 31_556_952;
    u16::try_from(1970 + years + 1).unwrap_or(u16::MAX)
}

/// `name` without a video file's ending: a torrent of one file has its name.
pub fn without_ending(name: &str) -> &str {
    use mdm_torrent::media::{Kind, kind};
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() && kind(name.as_ref()) == Kind::Video => stem,
        _ => name,
    }
}

/// The titles `name` may mean.
pub fn readings(name: &str) -> Vec<Reading> {
    let name = without_ending(name).replace('_', " ");
    let name = SITE.replace(&name, "");
    let name = untagged_start(&name);
    let name = SITE.replace(name, "");
    let end = STRONG
        .find_iter(&name)
        .map(|m| m.start())
        .find(|at| *at > 0)
        .unwrap_or(name.len());
    let before = &name[..end];
    // A title may start with a year, or be one: "2012.2009.1080p".
    let years: Vec<(usize, usize, u16)> = YEAR
        .captures_iter(before)
        .filter_map(|c| c.get(1))
        .filter_map(|y| Some((y.start(), y.end(), y.as_str().parse().ok()?)))
        .filter(|(at, _, y)| *at > 0 && *y <= latest())
        .collect();
    let mut out = Vec::new();
    // The last year is the film's; one before it is usually in the title.
    for (at, after, year) in years.iter().rev() {
        let title = clean(&before[..*at]);
        if title.is_empty() {
            // "(2019) The Film".
            add(&mut out, &before[*after..], Some(*year));
        } else {
            add(&mut out, &before[..*at], Some(*year));
        }
    }
    // No year in it, or it is the title's own ("Wonder Woman 1984 1080p").
    add(&mut out, before, None);
    out.truncate(MOST);
    out
}

/// Adds every way to read `part`, a name's piece with its title in it.
fn add(out: &mut Vec<Reading>, part: &str, year: Option<u16>) {
    let whole = clean(part);
    let mut ways = vec![whole.clone()];
    ways.push(trimmed(&whole));
    // "The Film (Le Film)": the one before, the one inside.
    if let Some((first, rest)) = part.split_once('(') {
        ways.push(trimmed(&clean(first)));
        ways.push(clean(rest.split(')').next().unwrap_or(rest)));
    }
    ways.extend(BETWEEN.split(&whole).map(|t| trimmed(&clean(t))));
    ways.extend(alphabets(&whole));
    ways.push(STUDIO.replace(&whole, "").into_owned());
    for title in ways {
        let key = mdm_films::key(&title);
        let says = key.chars().count() >= 2 && !matches!(key.as_str(), "the" | "an" | "le" | "la");
        let known = |r: &Reading| r.year == year && mdm_films::key(&r.title) == key;
        if says && !out.iter().any(known) {
            out.push(Reading { title, year });
        }
    }
}

/// `title` without what a release adds after it: "The Film Extended Cut" → "The Film".
fn trimmed(title: &str) -> String {
    let plain = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let mut words: Vec<&str> = title.split(' ').collect();
    while let [.., before, last] = words[..] {
        let (before, last) = (plain(before), plain(last));
        let gone = if words.len() > 2 && AFTER_TWO.contains(&(&before, &last)) {
            2
        } else if last.is_empty() || AFTER.contains(&last.as_str()) || nth(&last) {
            1
        } else {
            break;
        };
        words.truncate(words.len() - gone);
    }
    clean(&words.join(" "))
}

/// "25th", of an anniversary.
fn nth(w: &str) -> bool {
    ["st", "nd", "rd", "th"].iter().any(|e| {
        w.strip_suffix(e)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// A title in two alphabets, one after the other ("七人の侍 Seven Samurai"): each by itself.
fn alphabets(title: &str) -> Vec<String> {
    // Latin letters with their marks end where Greek begins.
    let latin = |w: &str| {
        w.chars()
            .find(|c| c.is_alphabetic())
            .map(|c| c < '\u{370}' || ('\u{1e00}'..'\u{1f00}').contains(&c))
    };
    let of = |is: bool| -> String {
        let words = title
            .split(' ')
            .filter(|w| latin(w).is_none_or(|l| l == is))
            .collect::<Vec<_>>();
        clean(&words.join(" "))
    };
    let has = |is: bool| title.split(' ').any(|w| latin(w) == Some(is));
    if has(true) && has(false) {
        vec![of(true), of(false)]
    } else {
        Vec::new()
    }
}

/// The country a series' name ends with, taken off: "The Office US" → "The Office", "US".
pub fn country(show: &str) -> Option<(String, &'static str)> {
    let (title, last) = show.trim_end_matches(')').rsplit_once([' ', '('])?;
    let country = match last {
        "US" | "USA" => "US",
        "UK" | "GB" => "GB",
        "AU" => "AU",
        "NZ" => "NZ",
        "CA" => "CA",
        _ => return None,
    };
    let title = clean(title.trim_end_matches('('));
    (!title.is_empty()).then_some((title, country))
}

/// A name a camera, a phone or a recorder gives: nobody's film.
pub fn recorded(name: &str) -> bool {
    static OWN: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?i)^\W*(?:(?:img|vid|dsc|dscn|dscf|mov|mvi|gopr|gh|gx|pxl|wp|whatsapp|signal|dji|clip)[-_ ]?\d",
            r"|whatsapp|screen[-_ ]?(?:recording|capture|cast)|untitled|video\W*\d*$|movie\W*\d*$|\d+$",
            r"|\d{4}[-_. ]?\d{2}[-_. ]?\d{2})"
        ))
    });
    OWN.is_match(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(name: &str) -> Vec<(String, Option<u16>)> {
        readings(name)
            .into_iter()
            .map(|r| (r.title, r.year))
            .collect()
    }

    fn first(name: &str) -> (String, Option<u16>) {
        all(name).into_iter().next().unwrap_or_default()
    }

    #[test]
    fn the_first_reading_is_the_usual_one() {
        for (name, title, year) in [
            (
                "The.Open.Film.2019.1080p.BluRay.x264-GROUP",
                "The Open Film",
                Some(2019),
            ),
            (
                "The Open Film (2019) [1080p] [WEBRip] [5.1]",
                "The Open Film",
                Some(2019),
            ),
            ("The_Open_Film_2019_720p", "The Open Film", Some(2019)),
            (
                "www.site.org - The Open Film 2019 1080p",
                "The Open Film",
                Some(2019),
            ),
            (
                "www.Site.org    -    The.Open.Film.2019.HDCAM",
                "The Open Film",
                Some(2019),
            ),
            (
                "[ www.site.com ] The Open Film 2019 DVDScr",
                "The Open Film",
                Some(2019),
            ),
            (
                "Site.net - The Open Film (2019)",
                "The Open Film",
                Some(2019),
            ),
            (
                "[Group] The Open Film (2019) [BD 1080p]",
                "The Open Film",
                Some(2019),
            ),
            ("(2019) The Open Film 1080p", "The Open Film", Some(2019)),
            ("2012.2009.720p.mkv", "2012", Some(2009)),
            ("1917.2019.2160p.UHD", "1917", Some(2019)),
            (
                "Blade.Runner.2049.2017.1080p",
                "Blade Runner 2049",
                Some(2017),
            ),
            (
                "Wonder.Woman.1984.2020.1080p",
                "Wonder Woman 1984",
                Some(2020),
            ),
            ("The.Web.2013.1080p", "The Web", Some(2013)),
            ("Big Buck Bunny", "Big Buck Bunny", None),
            ("Big Buck Bunny.mp4", "Big Buck Bunny", None),
            ("Nosferatu.mp4", "Nosferatu", None),
            ("The.Open.Film.1080p.WEB-DL", "The Open Film", None),
        ] {
            assert_eq!(first(name), (title.into(), year), "{name}");
        }
    }

    #[test]
    fn the_others_are_there_too() {
        for (name, title, year) in [
            (
                "The.Open.Film.Extended.Cut.2003.1080p",
                "The Open Film",
                Some(2003),
            ),
            (
                "The.Open.Film.25th.Anniversary.Edition.1999.1080p",
                "The Open Film",
                Some(1999),
            ),
            ("Open Film HINDI DUBBED 720p", "Open Film", None),
            (
                "Le Film Ouvert AKA The Open Film 2010 1080p",
                "The Open Film",
                Some(2010),
            ),
            (
                "Le Film Ouvert AKA The Open Film 2010 1080p",
                "Le Film Ouvert",
                Some(2010),
            ),
            (
                "The Open Film (Le Film Ouvert) (2010) 1080p",
                "Le Film Ouvert",
                Some(2010),
            ),
            (
                "七人の侍 Seven Samurai 1954 1080p",
                "Seven Samurai",
                Some(1954),
            ),
            (
                "Семь самураев / Seven Samurai (1954) BDRip",
                "Seven Samurai",
                Some(1954),
            ),
            ("Wonder.Woman.1984.1080p", "Wonder Woman 1984", None),
            ("Blade.Runner.2049.1080p", "Blade Runner 2049", None),
            (
                "Marvels.The.Open.Film.2012.1080p",
                "The Open Film",
                Some(2012),
            ),
        ] {
            let all = all(name);
            assert!(all.contains(&(title.into(), year)), "{name}: {all:?}");
            assert!(all.len() <= MOST);
        }
    }

    #[test]
    fn a_word_inside_a_title_stays() {
        // Only what ends a title goes, and never all of it.
        assert_eq!(trimmed("The Italian Job"), "The Italian Job");
        assert_eq!(trimmed("Extended"), "Extended");
        assert_eq!(trimmed("The Open Film"), "The Open Film");
        assert_eq!(trimmed("The Final"), "The Final");
        assert_eq!(trimmed("Open Film Final Cut"), "Open Film");
        assert_eq!(
            first("The.French.2019.1080p"),
            ("The French".into(), Some(2019))
        );
        for name in [
            "", "...", "[tag]", "()", "1080p", "(2019)", "\u{202e}", "_-_",
        ] {
            let _ = readings(name);
        }
    }

    #[test]
    fn countries_and_cameras() {
        assert_eq!(country("The Office US"), Some(("The Office".into(), "US")));
        assert_eq!(
            country("The Office (UK)"),
            Some(("The Office".into(), "GB"))
        );
        // A word, not a country.
        assert_eq!(country("The Last of Us"), None);
        assert_eq!(country("US"), None);
        for own in [
            "IMG_1234",
            "VID-20190504",
            "2019-05-04 12.30",
            "Screen Recording 3",
            "video 2",
            "0001",
        ] {
            assert!(recorded(own), "{own}");
        }
        for film in [
            "Sintel",
            "Video Nasty",
            "Clip Show",
            "Movie Night",
            "2012 The End",
            "Ghost",
        ] {
            assert!(!recorded(film), "{film}");
        }
    }
}
