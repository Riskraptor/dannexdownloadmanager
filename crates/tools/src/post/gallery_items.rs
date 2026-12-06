//! A post's photos (and the videos it reads as files) as gallery-dl lists them (`-j`: every file
//! with its metadata, nothing downloaded).

use super::*;

/// What gallery-dl says of a post: its files, who posted it, its words, and the error it gave
/// instead (its own words: `AuthorizationError: …`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub items: Vec<Item>,
    pub author: Option<String>,
    pub title: Option<String>,
    /// The day it was posted (`2026-12-03`).
    pub date: Option<String>,
    pub errors: Vec<String>,
}

/// Where gallery-dl's readers keep a post's words, the likeliest first.
const TITLE_KEYS: &[&str] = &["content", "post_text", "description", "caption", "title"];

/// File types read as sound (a TikTok photo slideshow's music).
const AUDIO_TYPES: [&str; 7] = ["mp3", "m4a", "aac", "ogg", "opus", "wav", "flac"];

/// File types read as videos; every other file is a photo (a GIF too: it shows as a picture).
const VIDEO_TYPES: [&str; 9] = [
    "mp4", "webm", "mov", "m4v", "mkv", "avi", "flv", "3gp", "m3u8",
];

/// The files in gallery-dl's `-j` answer: each `[3, url, metadata]` (a file) in its order, a
/// `ytdl:` address as a video for yt-dlp, each address once; `[-1, {error, message}]` as the error
/// it gave. At most `MAX_ITEMS`.
pub fn files_of(json: &[u8]) -> Files {
    let mut out = Files::default();
    let Ok(Value::Array(messages)) = serde_json::from_slice::<Value>(json) else {
        return out;
    };
    let mut seen = std::collections::HashSet::new();
    // How likely the words taken are the post's (their key's place in TITLE_KEYS): a file's
    // caption is taken over an album's title read before it (Facebook: "Photos").
    let mut rank = usize::MAX;
    let mut take_title = |out: &mut Files, meta: &Value| {
        if let Some((r, t)) = title_of(meta)
            && r < rank
        {
            rank = r;
            out.title = Some(t);
        }
    };
    for m in &messages {
        let Some(m) = m.as_array() else { continue };
        match m.first().and_then(Value::as_i64) {
            // A file (3), or an address handed to another reader (6): a video's for yt-dlp.
            Some(code @ (3 | 6)) => {
                let (Some(url), meta) = (m.get(1).and_then(Value::as_str), m.get(2)) else {
                    continue;
                };
                let meta = meta.cloned().unwrap_or(Value::Null);
                if out.author.is_none() {
                    out.author = author_of(&meta);
                }
                if out.date.is_none() {
                    out.date = text(&meta, &["date"]).and_then(|d| day_of(&d));
                }
                take_title(&mut out, &meta);
                let Some(item) = item_of(url, &meta, code == 6) else {
                    continue;
                };
                if out.items.len() < MAX_ITEMS && seen.insert(item.url.clone()) {
                    out.items.push(item);
                }
            }
            // The post's own metadata (a directory): who and what, before its files.
            Some(2) => {
                if let Some(meta) = m.get(1) {
                    if out.author.is_none() {
                        out.author = author_of(meta);
                    }
                    if out.date.is_none() {
                        out.date = text(meta, &["date"]).and_then(|d| day_of(&d));
                    }
                    take_title(&mut out, meta);
                }
            }
            Some(-1) => {
                if let Some(e) = m.get(1) {
                    let kind = e.get("error").and_then(Value::as_str).unwrap_or("Error");
                    let msg = e.get("message").and_then(Value::as_str).unwrap_or("");
                    out.errors.push(format!("{kind}: {msg}"));
                }
            }
            _ => {}
        }
    }
    out
}

/// A post's words in a file's or the post's metadata, and their key's place in [`TITLE_KEYS`]
/// (the likeliest first): none that only name an album or a site ("Photos", [`is_generic`]).
fn title_of(meta: &Value) -> Option<(usize, String)> {
    TITLE_KEYS.iter().enumerate().find_map(|(r, k)| {
        let t = meta.get(*k)?.as_str()?.trim();
        (!t.is_empty() && !is_generic(first_line(t))).then(|| (r, t.to_owned()))
    })
}

/// The most items a post is taken with: a post is a few dozen at most; an address that lists far
/// more (a profile) is not one.
pub const MAX_ITEMS: usize = 500;

/// A file gallery-dl lists, as an item: a `ytdl:` address is a video yt-dlp looks up; a web
/// address is a file, a video when its type is one. `queued`: an address gallery-dl hands to
/// another of its readers (only a video's for yt-dlp is taken).
fn item_of(url: &str, meta: &Value, queued: bool) -> Option<Item> {
    if let Some(page) = url.strip_prefix("ytdl:") {
        let page = page.trim();
        if !(page.starts_with("https://") || page.starts_with("http://")) {
            return None;
        }
        let mut it = Item::video(page);
        it.title = text(meta, &["title"]).unwrap_or_default();
        return Some(it);
    }
    if queued || !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let ext = meta
        .get("extension")
        .and_then(Value::as_str)
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .or_else(|| ext_in(url))
        .unwrap_or_else(|| "jpg".to_owned());
    let mut it = Item::photo(url, &ext);
    if AUDIO_TYPES.contains(&ext.as_str()) {
        it.kind = Kind::Audio;
    } else if VIDEO_TYPES.contains(&ext.as_str()) {
        it.kind = Kind::Video;
        if ext == "m3u8" {
            // A stream's list, not a file: yt-dlp reads it.
            it.how = How::Video;
            it.ext = "mp4".into();
        }
    } else {
        it.thumbnail = Some(url.to_owned());
    }
    if let Some(Value::Object(h)) = meta.get("_http_headers") {
        it.headers = h
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect();
    }
    it.size = meta
        .get("filesize")
        .or_else(|| meta.get("size"))
        .and_then(Value::as_u64)
        .filter(|s| *s > 0);
    it.duration = meta
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d > 0.0);
    Some(it)
}

/// An address's file type, from its path (`…/a.jpg?x=1`: `jpg`).
fn ext_in(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let last = path.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    (!ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .then_some(ext)
}

/// Who posted it, as gallery-dl's readers name them (each site its own way).
fn author_of(meta: &Value) -> Option<String> {
    for key in [
        "author", "user", "owner", "uploader", "blog", "pinner", "creator",
    ] {
        match meta.get(key) {
            Some(Value::String(s)) if !s.trim().is_empty() => return Some(s.trim().to_owned()),
            Some(o @ Value::Object(_)) => {
                if let Some(n) = text(o, &["name", "nick", "full_name", "username", "nickname"]) {
                    return Some(n);
                }
            }
            _ => {}
        }
    }
    text(
        meta,
        &["fullname", "username", "nick", "subreddit", "blog_name"],
    )
}
