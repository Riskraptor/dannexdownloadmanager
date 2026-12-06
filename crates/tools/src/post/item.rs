//! A post's media items, the post they come from, and the way back from an item to the video it
//! is when a post holds several ([`item_page`]).

use super::*;

/// What an item is, as the person sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Photo,
    Video,
    /// A sound that comes with the post (a TikTok photo slideshow's music).
    Audio,
}

/// How an item downloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// As a file, from its own address (a photo; a video gallery-dl found as a file and yt-dlp
    /// didn't find).
    File,
    /// As a video, looked up by yt-dlp from its page ([`Item::url`]) when it downloads.
    Video,
}

/// One photo or video of a post.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub how: How,
    /// A file's own address, or the page yt-dlp looks the video up from: the video's own page,
    /// else the post's with the video's place in it ([`item_page`]).
    pub url: String,
    /// The HTTP headers the site wants for a file (gallery-dl's: a Referer, a User-Agent).
    pub headers: Vec<(String, String)>,
    /// Its file type (`jpg`, `png`, `mp4`): a video's is the one its download makes.
    pub ext: String,
    /// Its own words, when the site gives an item some (a video's title in a post of several).
    pub title: String,
    /// Bytes, when known; `approx` when it is yt-dlp's estimate.
    pub size: Option<u64>,
    pub approx: bool,
    /// Seconds, for a video when the site says.
    pub duration: Option<f64>,
    /// A small picture of it, when the site gives one (a video's), else a photo's own address.
    pub thumbnail: Option<String>,
}

impl Item {
    pub fn photo(url: &str, ext: &str) -> Item {
        Item {
            kind: Kind::Photo,
            how: How::File,
            url: url.to_owned(),
            headers: Vec::new(),
            ext: ext.to_owned(),
            title: String::new(),
            size: None,
            approx: false,
            duration: None,
            thumbnail: None,
        }
    }

    pub fn video(page: &str) -> Item {
        Item {
            kind: Kind::Video,
            how: How::Video,
            ext: "mp4".to_owned(),
            ..Item::photo(page, "")
        }
    }

    /// A header's value the site wants for it, by name (letter case aside).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A post, looked up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Post {
    /// The address looked up (a share link followed to the post it leads to).
    pub page: String,
    /// Who posted it, when a helper says.
    pub author: Option<String>,
    /// Its words (the caption's first line), when a helper says.
    pub title: Option<String>,
    /// The day it was posted (`2026-11-28`), when a helper says: its name with who posted it
    /// when it has no words.
    pub date: Option<String>,
    pub items: Vec<Item>,
    /// A helper said the post needs signing in (or isn't public): nothing more can be read
    /// without the browser's cookies.
    pub sign_in: bool,
    /// What the helpers said, for the log (English, as their own lines).
    pub notes: Vec<String>,
    /// What they failed with (English, as they said it): why nothing was found
    /// ([`Post::why_nothing`]).
    pub errors: Vec<String>,
}

/// What the app does with a post looked up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice<'a> {
    /// Nothing to download: said plainly (with the sign-in's words when `Post::sign_in`).
    Nothing,
    /// One video: the usual video window, for its page.
    OneVideo(&'a Item),
    /// One file (a photo, or a video only gallery-dl found): the usual Download File Info.
    OneFile(&'a Item),
    /// Several: the post's list.
    Several,
}

impl Post {
    pub fn choice(&self) -> Choice<'_> {
        match self.items.as_slice() {
            [] => Choice::Nothing,
            [one] if one.how == How::Video => Choice::OneVideo(one),
            [one] => Choice::OneFile(one),
            _ => Choice::Several,
        }
    }

    /// How many photos and how many videos (a sound counted with neither).
    pub fn counts(&self) -> (usize, usize) {
        let of = |k: Kind| self.items.iter().filter(|i| i.kind == k).count();
        (of(Kind::Photo), of(Kind::Video))
    }

    /// The post's name, for its folder and its files: who posted it and its words
    /// ("NASA - Webb's new picture"), the words cleaned of what isn't the post's own
    /// ([`clean_title`]: a count before them, a site's name after them) and not repeating who
    /// posted it, else what it has of them, else its site and its id in the address
    /// ("instagram.com - DAbc123"); safe as a file name, not too long.
    pub fn name(&self) -> String {
        let author = self
            .author
            .as_deref()
            .and_then(|a| clean_title(a, None, None))
            .filter(|a| !a.is_empty());
        let words = self
            .title
            .as_deref()
            .and_then(|t| clean_title(first_line(t), author.as_deref(), Some(&self.page)))
            .map(|t| first_words(&t))
            .filter(|w| !w.is_empty() && !is_generic(w));
        let name = match (author, words) {
            // Its words begin with who posted it: said once.
            (Some(a), Some(w)) if w.to_lowercase().starts_with(&a.to_lowercase()) => w,
            (Some(a), Some(w)) => format!("{a} - {w}"),
            // No words: who posted it and the day; the address's id only when nothing else
            // names it.
            (Some(a), None) => match &self.date {
                Some(d) => format!("{a} {d}"),
                None => a,
            },
            (None, Some(w)) => w,
            (None, None) => match &self.date {
                Some(d) => format!("{} {d}", site_of(&self.page)),
                None => format!("{} - {}", site_of(&self.page), page_id(&self.page)),
            },
        };
        mdm_engine::naming::sanitize(&name)
    }

    /// Item `i`'s file name (from 0): the post's name, its place when the post has several
    /// ("…-2"), its type.
    pub fn file_name(&self, i: usize) -> String {
        let place = (self.items.len() > 1).then_some(i + 1);
        self.file_name_at(i, place)
    }

    /// Item `i`'s file name with its place in the post given (`place`: "…-3"; none: the post's
    /// name alone): a post whose items come in turns numbers them as they come.
    pub fn file_name_at(&self, i: usize, place: Option<usize>) -> String {
        let ext = self
            .items
            .get(i)
            .map(|it| it.ext.trim_start_matches('.'))
            .filter(|e| !e.is_empty())
            .unwrap_or("bin");
        let stem = match place {
            Some(n) => format!("{}-{n}", self.name()),
            None => self.name(),
        };
        mdm_engine::naming::sanitize(&format!("{stem}.{ext}"))
    }
}

/// A day as a name says it (`2026-11-28`), from a helper's (`20261128`, `2026-11-28 21:05:57`,
/// `2026-11-28T21:05:57Z`).
pub fn day_of(said: &str) -> Option<String> {
    let s = said.trim();
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() == 8 && s.len() == 8 {
        return Some(format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..8]));
    }
    let day = s.get(..10)?;
    let b = day.as_bytes();
    (b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && day
            .chars()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()))
    .then(|| day.to_owned())
}

/// A text's first line that holds words, trimmed.
pub(super) fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// A caption's first line, its links and tags off, cut at a word to about 60 letters.
pub(super) fn first_words(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let words: Vec<&str> = line
        .split_whitespace()
        .filter(|w| !w.starts_with("http://") && !w.starts_with("https://"))
        .filter(|w| !(w.starts_with('#') && w.len() > 1))
        .collect();
    let mut out = String::new();
    for w in words {
        if !out.is_empty() && out.chars().count() + 1 + w.chars().count() > 60 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > 60 {
        out = out.chars().take(60).collect();
    }
    out.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '|' | ':' | ','))
        .to_owned()
}

/// A page's site, as people say it (`instagram.com`).
fn site_of(page: &str) -> String {
    url::Url::parse(page)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .map(|h| {
            h.trim_start_matches("www.")
                .trim_start_matches("m.")
                .to_owned()
        })
        .unwrap_or_else(|| "post".to_owned())
}

/// The post's id in its address: the last part of its path that names it (not `p`, `status`,
/// `video`), else a query's id (`?v=`, `?fbid=`, `?story_fbid=`).
fn page_id(page: &str) -> String {
    let Ok(u) = url::Url::parse(page) else {
        return "post".into();
    };
    for k in ["v", "fbid", "story_fbid", "set"] {
        if let Some((_, v)) = u.query_pairs().find(|(key, _)| key == k) {
            return v.into_owned();
        }
    }
    u.path_segments()
        .and_then(|s| {
            s.filter(|s| !s.is_empty())
                .rfind(|s| {
                    !matches!(
                        *s,
                        "p" | "reel"
                            | "reels"
                            | "tv"
                            | "status"
                            | "video"
                            | "videos"
                            | "photo"
                            | "photos"
                            | "posts"
                            | "post"
                            | "comments"
                            | "share"
                            | "pin"
                    )
                })
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "post".into())
}

/// What marks one video of a post of several in its page's address (`#ddm-item=2`): yt-dlp is
/// given the post and that video's place in it (`--playlist-items`), so each video downloads on
/// its own, looked up afresh each run (the links in a looked-up page expire).
pub const ITEM_MARK: &str = "ddm-item=";

/// Video `n` (from 1) of the post at `page`: the post's address with the mark (any fragment it
/// had is left out: a site never sees one).
pub fn item_page(page: &str, n: u64) -> String {
    let base = page.split_once('#').map_or(page, |(b, _)| b);
    format!("{base}#{ITEM_MARK}{n}")
}

/// An address and the post's video it marks ([`item_page`]); the address as it is when it has no
/// mark.
pub fn split_item(url: &str) -> (&str, Option<u64>) {
    if let Some((base, frag)) = url.rsplit_once('#')
        && let Some(n) = frag.strip_prefix(ITEM_MARK)
        && let Ok(n) = n.parse::<u64>()
        && n > 0
    {
        return (base, Some(n));
    }
    (url, None)
}

/// yt-dlp's look-up of one video of a post (`-J --playlist-items N`): the list it gives with that
/// one entry is the entry itself, for the run to download as any video. Anything else as it is.
pub fn only_item(info: Value) -> Value {
    match info {
        Value::Object(ref o) if o.get("_type").and_then(Value::as_str) == Some("playlist") => o
            .get("entries")
            .and_then(Value::as_array)
            .and_then(|e| e.iter().find(|v| v.is_object()).cloned())
            .unwrap_or(info),
        _ => info,
    }
}

/// [`only_item`] for yt-dlp's answer as bytes, when `url` marks a post's video.
pub fn only_item_json(url: &str, json: Vec<u8>) -> Vec<u8> {
    if split_item(url).1.is_none() {
        return json;
    }
    match serde_json::from_slice::<Value>(&json) {
        Ok(v) => serde_json::to_vec(&only_item(v)).unwrap_or(json),
        Err(_) => json,
    }
}
