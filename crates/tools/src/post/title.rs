//! A post's or a video's name for its files, from the site's own words. The general rules are
//! the engine's (`mdm_engine::naming::title_stem`: a bare id, a stream's word or only the site's
//! name says nothing; the site's name off; safe on every system). What a post adds to them:
//! Facebook's count before a title ("141K views · 12K reactions |") and the page's name after it
//! ("| Flaming Channel") left out, an album's or a site's default title ("Photos", "Post by …")
//! taken as none, a word said twice in a row once, cut at a word. Then the caption's first
//! words, then who posted it and when ([`video_name`]); never the id.

use super::*;

/// The longest a name made of a title is (letters), cut at a word.
pub const NAME_MAX: usize = 80;

/// Titles that name no post: an album's (Facebook's "Photos", "Timeline photos"), a site's
/// default for a post with no words.
const GENERIC: [&str; 18] = [
    "photo",
    "photos",
    "videos",
    "reel",
    "reels",
    "post",
    "posts",
    "story",
    "timeline photos",
    "mobile uploads",
    "cover photos",
    "profile pictures",
    "untitled",
    "no title",
    "facebook watch",
    "facebook video",
    "instagram post",
    "tiktok video",
];

/// The words of a count before a Facebook title ("141K views · 12K reactions").
const COUNTED: [&str; 14] = [
    "view",
    "views",
    "reaction",
    "reactions",
    "like",
    "likes",
    "comment",
    "comments",
    "share",
    "shares",
    "play",
    "plays",
    "reply",
    "replies",
];

/// Whether `title` names no post: an album's or a site's default ([`GENERIC`]), a site's
/// "Post by …" (who posted it, said already), or what says nothing of anything
/// (`mdm_engine::naming::says_nothing`: empty, a bare id, the site's name).
pub fn is_generic(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    if GENERIC.contains(&t.as_str()) {
        return true;
    }
    if [
        "post by ",
        "photo by ",
        "reel by ",
        "photos from ",
        "video by ",
    ]
    .iter()
    .any(|p| t.starts_with(p))
    {
        return true;
    }
    mdm_engine::naming::says_nothing(&t, &[])
}

/// `raw` as a title for the files of the post or video at `page`: its links and tags off, a count
/// before it and its
/// uploader's name after it left out (`uploader`: who posted it), then the engine's rules
/// (`mdm_engine::naming::title_stem`: the site's name off, safe on every system), a word said
/// twice in a row once, cut at a word to [`NAME_MAX`]. None when nothing of its own is left
/// ([`is_generic`]).
pub fn clean_title(raw: &str, uploader: Option<&str>, page: Option<&str>) -> Option<String> {
    // Its words, without links and tags.
    let flat = raw
        .split_whitespace()
        .filter(|w| !w.starts_with("http://") && !w.starts_with("https://"))
        .filter(|w| !(w.starts_with('#') && w.len() > 1))
        .collect::<Vec<_>>()
        .join(" ");
    let uploader = uploader
        .map(|u| {
            u.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        })
        .filter(|u| !u.is_empty());
    // The parts sites join with " | " (Facebook: counts | the words | the page's name).
    let parts: Vec<&str> = flat
        .split(" | ")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let many = parts.len() > 1;
    let kept: Vec<&str> = parts
        .into_iter()
        .filter(|p| !is_count(p))
        // The uploader's name as a part of its own, after the words (not a title that is it).
        .filter(|p| !(many && uploader.as_deref() == Some(p.to_lowercase().as_str())))
        .collect();
    let joined = kept.join(" | ");
    let stem = mdm_engine::naming::title_stem([joined.as_str()], page, &[])?;
    let t = cut_at_word(&once_each(&stem), NAME_MAX);
    let t = t
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | ',' | '.' | '·'))
        .to_owned();
    (!is_generic(&t)).then_some(t)
}

/// Whether a part of a title is only a count ("141K views · 12K reactions", "3.2M plays").
fn is_count(part: &str) -> bool {
    let words: Vec<String> = part
        .split(|c: char| c.is_whitespace() || matches!(c, '·' | '•' | ','))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let number = |w: &str| {
        let w = w.trim_end_matches(['k', 'm', 'b']);
        !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    words.iter().any(|w| number(w))
        && words
            .iter()
            .all(|w| number(w) || COUNTED.contains(&w.as_str()))
}

/// A word said twice in a row (letter case aside) said once.
fn once_each(t: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for w in t.split_whitespace() {
        if out.last().is_some_and(|l| l.eq_ignore_ascii_case(w))
            && w.chars().any(char::is_alphanumeric)
        {
            continue;
        }
        out.push(w);
    }
    out.join(" ")
}

/// `t` cut at a word to at most `max` letters (a single longer word cut where it reaches it).
pub(super) fn cut_at_word(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        return t.to_owned();
    }
    let mut out = String::new();
    for w in t.split_whitespace() {
        let n = out.chars().count();
        if n > 0 && n + 1 + w.chars().count() > max {
            break;
        }
        if n > 0 {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.is_empty() || out.chars().count() > max {
        out = t.chars().take(max).collect();
    }
    out
}

/// A video's name for its file from yt-dlp's answer for it (`-J`): its title cleaned
/// ([`clean_title`]), else its caption's first words, else who posted it and the day ("Flaming
/// Channel 2026-11-28"); None when it says none of them (the app keeps the address's id then).
pub fn video_name(info: &Value) -> Option<String> {
    let s = |k: &str| {
        info.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let page = s("webpage_url");
    let uploader = s("uploader")
        .or_else(|| s("channel"))
        .or_else(|| s("creator"));
    let titled = ["fulltitle", "title", "alt_title"]
        .iter()
        .filter_map(|k| s(k))
        .find_map(|t| clean_title(first_line(t), uploader, page));
    let named = titled.or_else(|| {
        s("description")
            .map(first_words)
            .and_then(|w| clean_title(&w, uploader, page))
    });
    if let Some(n) = named {
        return Some(n);
    }
    let who = uploader.and_then(|u| clean_title(u, None, None))?;
    match s("upload_date").and_then(day_of) {
        Some(d) => Some(format!("{who} {d}")),
        None => Some(who),
    }
}

/// How long [`look_title`] may take.
const TITLE_TIMEOUT: Duration = Duration::from_secs(60);

/// The name of the video at `url` (one video's page: a Facebook watch or reel, a shared clip),
/// looked up with yt-dlp (`exe`) as the browser asked (`browser`): [`video_name`] of its answer.
/// None when it can't be told (the app keeps the name it has).
pub fn look_title(
    exe: &Path,
    url: &str,
    browser: &FromBrowser,
    stop: &std::sync::atomic::AtomicBool,
) -> Option<String> {
    let mut args: Vec<String> = ["-J", "--no-playlist", "--no-warnings"]
        .map(String::from)
        .to_vec();
    let (theirs, _cookies) = browser.args(url).ok()?;
    args.extend(theirs);
    let out = proc::look_up_until(exe, &args, url, TITLE_TIMEOUT, Some(stop)).ok()?;
    let info: Value = serde_json::from_slice(&out.json).ok()?;
    video_name(&only_item(info))
}
