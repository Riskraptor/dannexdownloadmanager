//! A page's or a player's title made a file name people like to read, on any site: the site's
//! own name at either end comes off ("Jeje | Boomplay Music", "Song - YouTube"), and the page's
//! words ("Search: …", "… MP3 Download & Lyrics"); characters a file system refuses become
//! readable ("Artist: Song" is "Artist - Song", "AC/DC" is "AC-DC"), never `_`.

use super::sanitize;

/// What separates a title's parts, its site's name among them.
const SEPARATORS: [&str; 9] = [
    " | ", " - ", " – ", " — ", " · ", " • ", " :: ", " » ", " « ",
];

/// Sites often named in titles without their address at hand (a playlist's entries): their words.
const KNOWN_SITES: [&str; 18] = [
    "youtube",
    "soundcloud",
    "vimeo",
    "dailymotion",
    "facebook",
    "instagram",
    "tiktok",
    "twitter",
    "spotify",
    "audiomack",
    "boomplay",
    "mdundo",
    "deezer",
    "bandcamp",
    "twitch",
    "reddit",
    "rumble",
    "bilibili",
];

/// Words a page puts before what it shows ("Search: Samba Lazaro").
const PAGE_PREFIXES: [&str; 9] = [
    "search results for",
    "search:",
    "search -",
    "watch:",
    "listen:",
    "download:",
    "video:",
    "audio:",
    "now playing:",
];

/// The same, only taken off a title whose site's name came off too (a page's title, not a
/// song's that may start with them).
const PAGE_VERBS: [&str; 4] = ["listen to ", "stream ", "watch ", "download "];

/// Where a page's own words start, after what it shows ("… MP3 Download & Lyrics").
const PAGE_WORDS: [&str; 12] = [
    "mp3 download",
    "download mp3",
    "free mp3",
    "mp4 download",
    "video download",
    "audio download",
    "free download",
    "download free",
    "lyrics download",
    "songs download",
    "song download",
    "full album download",
];

/// Words left dangling at the end once a page's words came off ("Samba Lazaro Songs").
const DANGLING: [&str; 7] = ["songs", "song", "audio", "video", "new", "latest", "free"];

/// Letters and digits only, lowercase: how two spellings of a name compare ("Boomplay Music" is
/// "boomplaymusic").
pub(super) fn letters(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The site's own word in `page`'s host: `boomplay` for www.boomplay.com, `youtube` for
/// music.youtube.com, `bbc` for www.bbc.co.uk; None for an address or a name too short to tell.
fn site_word(page: &str) -> Option<String> {
    let host = url::Url::parse(page).ok()?.host_str()?.to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return None;
    }
    let mut labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    let tld = labels.pop()?;
    // A country's second level: co.uk, com.au, ac.ke, or.jp.
    if tld.len() == 2
        && labels.len() >= 2
        && matches!(
            *labels.last()?,
            "co" | "com" | "org" | "net" | "ac" | "gov" | "edu" | "or" | "ne" | "go"
        )
    {
        labels.pop();
    }
    let word = letters(labels.last()?);
    (word.len() >= 3).then_some(word)
}

/// Whether part `p` of a title names the site: a few words holding its name ("Boomplay Music",
/// "Free Listening on SoundCloud").
fn names_site(p: &str, site: Option<&str>) -> bool {
    if p.split_whitespace().count() > 6 {
        return false;
    }
    let l = letters(p);
    site.is_some_and(|s| l.contains(s)) || KNOWN_SITES.iter().any(|k| l.contains(k))
}

/// Whether `title` is only a site's name, in one part or several ("Facebook", "YouTube Music",
/// "Boomplay | Boomplay Music"): `page`'s site's, or a well-known one's.
pub(super) fn names_only_site(title: &str, page: Option<&str>) -> bool {
    let site = page.and_then(site_word);
    let names = |l: &str| {
        site.iter()
            .map(String::as_str)
            .chain(KNOWN_SITES)
            .any(|s| l.starts_with(s) && l.len() <= s.len() + 6)
    };
    let ps = parts(title);
    ps.iter().any(|(_, p)| !letters(p).is_empty())
        && ps.iter().all(|(_, p)| {
            let l = letters(p);
            l.is_empty() || names(&l)
        })
}

/// `title` cut at its separators: its parts, each with the separator before it.
fn parts(title: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let (mut rest, mut sep) = (title, "");
    loop {
        let next = SEPARATORS
            .iter()
            .filter_map(|s| rest.find(s).map(|at| (at, *s)))
            .min_by_key(|(at, _)| *at);
        match next {
            Some((at, s)) => {
                out.push((sep, &rest[..at]));
                sep = s;
                rest = &rest[at + s.len()..];
            }
            None => {
                out.push((sep, rest));
                return out;
            }
        }
    }
}

/// `s` without `prefix` (any case) and the punctuation after it, when something follows.
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = s[prefix.len()..].trim_start_matches([' ', ':', '-', '|', '–', '—']);
    (!rest.trim().is_empty()).then_some(rest)
}

/// `s` cut where a page's own words start, when something comes before them.
fn cut_page_words(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    let at = PAGE_WORDS
        .iter()
        .filter_map(|w| {
            lower.match_indices(w).map(|(i, _)| i).find(|&i| {
                let before = lower[..i].chars().next_back();
                let after = lower[i + w.len()..].chars().next();
                i > 0
                    && !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            })
        })
        .min();
    let Some(at) = at else { return s };
    let mut kept = s[..at].trim_end_matches(|c: char| c.is_whitespace() || ",-–—|:&+(".contains(c));
    // "Samba Lazaro Songs": the page's word left before them.
    while let Some((head, last)) = kept.rsplit_once(' ') {
        if !DANGLING.iter().any(|d| last.eq_ignore_ascii_case(d)) {
            break;
        }
        kept = head.trim_end_matches(|c: char| c.is_whitespace() || ",-–—|:&+".contains(c));
    }
    if kept.trim().is_empty() { s } else { kept }
}

/// The characters a file system refuses, made readable: `: ` and `|` a dash between words, `/`
/// and `\` a dash, `"` an apostrophe; `?`, `*`, `<` and `>` dropped.
fn readable(s: &str) -> String {
    let s = s
        .replace(": ", " - ")
        .replace(" / ", " - ")
        .replace(" \\ ", " - ")
        .replace('|', " - ");
    let s: String = s
        .chars()
        .filter(|c| !"?*<>".contains(*c))
        .map(|c| match c {
            ':' | '/' | '\\' => '-',
            '"' => '\'',
            c => c,
        })
        .collect();
    // One space, and one dash, between words.
    let mut out = s.split_whitespace().collect::<Vec<_>>().join(" ");
    while out.contains(" - - ") {
        out = out.replace(" - - ", " - ");
    }
    out.trim_matches(|c: char| c == '-' || c == '–' || c == '—' || c.is_whitespace())
        .to_owned()
}

/// `title` (a page's, a player's, a video site's) as a file name without its extension, for
/// a file found on `page`: the site's name and the page's words off, readable, safe on every
/// system (`sanitize`).
pub fn nice_title(title: &str, page: Option<&str>) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let site = page.and_then(site_word);
    let mut ps = parts(&title);
    let mut site_gone = false;
    while ps.len() > 1
        && ps
            .last()
            .is_some_and(|(_, p)| names_site(p, site.as_deref()))
    {
        ps.pop();
        site_gone = true;
    }
    while ps.len() > 1 && names_site(ps[0].1, site.as_deref()) {
        ps.remove(0);
        if let Some(first) = ps.first_mut() {
            first.0 = "";
        }
        site_gone = true;
    }
    let mut joined: String = ps.iter().map(|(sep, p)| format!("{sep}{p}")).collect();
    // "… on Spotify", "… on SoundCloud" inside the last part.
    if let Some(at) = joined.to_ascii_lowercase().rfind(" on ")
        && names_site(&joined[at + 4..], site.as_deref())
        && at > 0
    {
        joined.truncate(at);
        site_gone = true;
    }
    let mut s = joined.as_str();
    for p in PAGE_PREFIXES {
        if let Some(rest) = strip_prefix_ci(s, p) {
            s = rest;
        }
    }
    if site_gone {
        for p in PAGE_VERBS {
            if let Some(rest) = strip_prefix_ci(s, p) {
                s = rest;
            }
        }
    }
    let s = cut_page_words(s);
    sanitize(&readable(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOMPLAY: Option<&str> = Some("https://www.boomplay.com/search/default/SAMBA%20LAZARO");

    #[test]
    fn a_pages_words_and_its_sites_name_come_off() {
        assert_eq!(
            nice_title("Search: SAMBA LAZARO | Boomplay Music", BOOMPLAY),
            "SAMBA LAZARO"
        );
        assert_eq!(
            nice_title(
                "Samba Lazaro - Jiwe Limebingirishwa MP3 Download & Lyrics",
                BOOMPLAY
            ),
            "Samba Lazaro - Jiwe Limebingirishwa"
        );
        assert_eq!(
            nice_title(
                "Samba Lazaro Songs MP3 Download, New Songs & Albums | Boomplay",
                BOOMPLAY
            ),
            "Samba Lazaro"
        );
        let yt = Some("https://www.youtube.com/watch?v=x");
        assert_eq!(
            nice_title("Diamond Platnumz - Jeje (Official Video) - YouTube", yt),
            "Diamond Platnumz - Jeje (Official Video)"
        );
        let sc = Some("https://soundcloud.com/a/b");
        assert_eq!(
            nice_title(
                "Stream Jeje by Diamond | Listen online for free on SoundCloud",
                sc
            ),
            "Jeje by Diamond"
        );
        let bbc = Some("https://www.bbc.co.uk/news/x");
        assert_eq!(nice_title("News at Ten - BBC News", bbc), "News at Ten");
        // Without the page: a well-known site's name still comes off.
        assert_eq!(nice_title("Song | Audiomack", None), "Song");
    }

    #[test]
    fn a_title_is_kept_where_it_is_the_song() {
        assert_eq!(
            nice_title("Samba Lazaro - Jiwe", BOOMPLAY),
            "Samba Lazaro - Jiwe"
        );
        // Only the site's name: nothing else to name it by.
        assert_eq!(
            nice_title("YouTube", Some("https://youtube.com/")),
            "YouTube"
        );
        // A song that starts like a page's verb, its site not named: kept.
        assert_eq!(nice_title("Watch Me", BOOMPLAY), "Watch Me");
        assert_eq!(
            nice_title("Download Festival 2026 Live", None),
            "Download Festival 2026 Live"
        );
        assert_eq!(nice_title("Ngoma ya Kale", None), "Ngoma ya Kale");
    }

    #[test]
    fn refused_characters_become_readable() {
        assert_eq!(nice_title("Artist: Song", None), "Artist - Song");
        assert_eq!(
            nice_title("AC/DC - Thunderstruck", None),
            "AC-DC - Thunderstruck"
        );
        assert_eq!(nice_title("What? Why* <now>", None), "What Why now");
        assert_eq!(nice_title("He said \"hi\"", None), "He said 'hi'");
        assert_eq!(nice_title("Live at 12:30", None), "Live at 12-30");
        assert_eq!(nice_title("  ", None), "download");
    }
}
