//! Whether a title names anything a person knows a file by, and the best of several that do:
//! a video found in the browser (or shared from the phone) is named after its real title, never
//! after a bare number ("1459196862990387.mp4"), a server's word for its stream
//! ("videoplayback", "master", "index") or a page title that is only the site's name
//! ("(3) Facebook"), when a better one is known.

use super::nice_title;
use super::titles::{letters, names_only_site};

/// What servers and players call a stream, a file or a page, not what it shows.
const STREAM_WORDS: [&str; 26] = [
    "videoplayback",
    "playback",
    "master",
    "index",
    "playlist",
    "manifest",
    "chunklist",
    "media",
    "video",
    "audio",
    "stream",
    "live",
    "file",
    "download",
    "output",
    "default",
    "source",
    "embed",
    "player",
    "watch",
    "play",
    "hls",
    "dash",
    "untitled",
    "unknown",
    "blob",
];

/// `title` without a page's count of unread items before it ("(3) Facebook", "(99+) Inbox").
pub fn without_count(title: &str) -> &str {
    let t = title.trim_start();
    if let Some(rest) = t.strip_prefix('(')
        && let Some(close) = rest.find(')')
    {
        let n = &rest[..close];
        let digits = n.trim_end_matches('+');
        if (1..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
            let after = rest[close + 1..].trim_start();
            if !after.is_empty() {
                return after;
            }
        }
    }
    t
}

/// Whether `word` (one token, no spaces) is an id, not a name: a number of five digits or more
/// ("1459196862990387"), or a long run of letters and digits mixed with no vowel pattern a word
/// has ("a9f3c2e1b7d4", "dQw4w9WgXcQ"): at least eight characters, at least three of them
/// digits, or a long hexadecimal hash.
fn is_id(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    if w.is_empty()
        || !w
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return false;
    }
    let digits = w.chars().filter(char::is_ascii_digit).count();
    let alnum = w.chars().filter(char::is_ascii_alphanumeric).count();
    if digits == alnum {
        return digits >= 5;
    }
    let hex = w.len() >= 16 && w.chars().all(|c| c.is_ascii_hexdigit());
    hex || (alnum >= 8 && digits >= 3)
}

/// The parts of `address` a server may name its stream by: its path's segments and its query's
/// values, decoded, without an extension.
fn address_parts(address: &str) -> Vec<String> {
    let Ok(u) = url::Url::parse(address) else {
        return Vec::new();
    };
    let decode = |s: &str| {
        percent_encoding::percent_decode_str(s)
            .decode_utf8_lossy()
            .into_owned()
    };
    let stem = |s: String| match s.rfind('.') {
        Some(dot) if dot > 0 => s[..dot].to_owned(),
        _ => s,
    };
    let mut out: Vec<String> = u
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .map(|s| stem(decode(s)))
        .collect();
    out.extend(u.query_pairs().map(|(_, v)| stem(v.into_owned())));
    out.retain(|s| !s.trim().is_empty());
    out
}

/// Whether `title` names nothing a person would know the file by, for a file found on `page` (a
/// page's or a stream's address, or several: `addresses`): empty; only the site's name ("(3)
/// Facebook", "YouTube"); a server's word for a stream ("videoplayback", "master.m3u8"); a bare
/// id or number, alone or with such words ("1459196862990387", "video_1459196862990387",
/// "1459196862990387_n"); or a part of one of `addresses` as it stands (what a stream known only
/// by its address is called).
pub fn says_nothing(title: &str, addresses: &[&str]) -> bool {
    let t = without_count(&title.split_whitespace().collect::<Vec<_>>().join(" ")).to_owned();
    if letters(&t).is_empty() {
        return true;
    }
    let page = addresses.first().copied();
    if names_only_site(&t, page) {
        return true;
    }
    let stem = match t.rfind('.') {
        Some(dot) if dot > 0 && t.len() - dot <= 5 && !t[dot + 1..].contains(' ') => &t[..dot],
        _ => t.as_str(),
    };
    // Its words: ids and a stream's words only.
    let words: Vec<&str> = stem
        .split(|c: char| c.is_whitespace() || "_-.+".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let says = |w: &&str| {
        let l = w.to_ascii_lowercase();
        !(is_id(w) || STREAM_WORDS.contains(&l.as_str()) || l.chars().count() <= 1)
    };
    if !words.iter().any(says) {
        return true;
    }
    let lowered = stem.trim().to_lowercase();
    addresses
        .iter()
        .flat_map(|a| address_parts(a))
        .any(|p| p.trim().to_lowercase() == lowered)
}

/// The file name stem (no extension) for a video found on `page`, from the titles known for it
/// in the order they are trusted (`titles`: the player's, the page's, the site's…): the first
/// that says something (`says_nothing`, checked against `page` and `addresses`), made readable
/// and safe (`nice_title`). None when none does: the caller keeps what it had.
pub fn title_stem<'a>(
    titles: impl IntoIterator<Item = &'a str>,
    page: Option<&str>,
    addresses: &[&str],
) -> Option<String> {
    let mut all: Vec<&str> = page.into_iter().collect();
    all.extend_from_slice(addresses);
    titles
        .into_iter()
        .map(|t| without_count(t.trim()))
        .filter(|t| !says_nothing(t, &all))
        .map(|t| nice_title(t, page))
        .find(|stem| !says_nothing(stem, &all))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FB: &str = "https://www.facebook.com/watch/?v=1459196862990387";

    #[test]
    fn a_number_or_a_streams_word_says_nothing() {
        for t in [
            "",
            "   ",
            "1459196862990387",
            "1459196862990387.mp4",
            "1459196862990387_n",
            "video_1459196862990387",
            "videoplayback",
            "master",
            "index.m3u8",
            "playlist",
            "manifest",
            "chunklist_b2000000",
            "a9f3c2e1b7d4e5f6a9f3c2e1",
            "Facebook",
            "(3) Facebook",
            "YouTube",
            "untitled",
            "--",
        ] {
            assert!(says_nothing(t, &[FB]), "{t:?}");
        }
    }

    #[test]
    fn a_real_title_says_something() {
        for t in [
            "Sunset over the lake",
            "(3) Sunset over the lake | Facebook",
            "Episode 12",
            "Big Buck Bunny 60fps 4K",
            "2026 Highlights",
            "Live at Wembley 1986",
            "Jeje",
            "Master of Puppets",
            "Video by Jane Doe",
            "4K",
            "Daft Punk - One More Time",
        ] {
            assert!(!says_nothing(t, &[FB]), "{t:?}");
        }
    }

    #[test]
    fn a_part_of_the_address_says_nothing() {
        let page = "https://media.test/v/ep05-final.mp4";
        assert!(says_nothing("ep05-final", &[page]));
        assert!(!says_nothing("ep05-final", &["https://media.test/other"]));
        // A query's value too (a player's page known by its id).
        assert!(says_nothing("x8k2", &["https://player.test/embed?id=x8k2"]));
    }

    #[test]
    fn the_first_title_that_says_something_names_the_file() {
        assert_eq!(
            title_stem(
                [
                    "1459196862990387",
                    "(3) Facebook",
                    "Sunset over the lake | Facebook"
                ],
                Some(FB),
                &[]
            )
            .as_deref(),
            Some("Sunset over the lake")
        );
        assert_eq!(
            title_stem(["videoplayback", "Facebook"], Some(FB), &[]),
            None
        );
        // Safe on Windows.
        assert_eq!(
            title_stem(["What? A: \"film\" <cut>"], None, &[]).as_deref(),
            Some("What A - 'film' cut")
        );
        assert_eq!(title_stem(["CON"], None, &[]).as_deref(), Some("_CON"));
        // A stream's address: its own last part is no title.
        let stream = "https://cdn.test/hls/abc123/master.m3u8";
        assert_eq!(
            title_stem(
                ["master", "Episode 5 - Show"],
                Some("https://anime.test/show/5"),
                &[stream]
            )
            .as_deref(),
            Some("Episode 5 - Show")
        );
    }

    #[test]
    fn a_count_of_unread_items_comes_off() {
        assert_eq!(without_count("(3) Song"), "Song");
        assert_eq!(without_count("(99+) Song"), "Song");
        assert_eq!(without_count("(1984) Film"), "(1984) Film");
        assert_eq!(without_count("(3)"), "(3)");
    }
}
