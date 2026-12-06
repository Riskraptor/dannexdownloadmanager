//! A post's videos as yt-dlp reads them (`-J --flat-playlist`): one video, or a list of them
//! (several in one post).

use super::*;

/// What yt-dlp says of a post: its videos, who posted it and its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Videos {
    pub items: Vec<Item>,
    pub author: Option<String>,
    pub title: Option<String>,
    /// The day it was posted (`2026-11-28`).
    pub date: Option<String>,
    /// What yt-dlp said instead of a video, when it found none (Facebook's "No video found.
    /// Check if this post is accessible in your browser without being logged-in"): why the post
    /// gave nothing, when nothing else read it either.
    pub said: Option<String>,
}

/// The videos in yt-dlp's `-J --flat-playlist` answer for the post at `page`: the video itself,
/// or each entry of a list (an entry with a page of its own is looked up from it, the others
/// from the post with their place in it, [`item_page`]). An entry the site lists as gone (private,
/// deleted) is left out.
pub fn videos_of(page: &str, json: &[u8]) -> Videos {
    let Ok(v) = serde_json::from_slice::<Value>(json) else {
        return Videos::default();
    };
    let author = author_of(&v);
    // Its words: the caption, else its title, each cleaned of what isn't the post's own words
    // (Facebook's counts before a title and the page's name after it).
    let title = ["description", "title"]
        .iter()
        .filter_map(|k| text(&v, &[*k]))
        .find_map(|t| clean_title(first_line(&t), author.as_deref(), Some(page)));
    let items = match v.get("entries").and_then(Value::as_array) {
        Some(entries) => entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_object() && !gone(e))
            .map(|(i, e)| {
                let place = e
                    .get("playlist_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(i as u64 + 1);
                let url = own_page(page, e).unwrap_or_else(|| item_page(page, place));
                video_item(&url, e)
            })
            .collect(),
        None if is_video(&v) => vec![video_item(page, &v)],
        None => Vec::new(),
    };
    let date = text(&v, &["upload_date"]).and_then(|d| day_of(&d));
    Videos {
        items,
        author,
        title,
        date,
        said: None,
    }
}

/// Whether yt-dlp's answer is a video it can download (formats, or a file's address).
fn is_video(v: &Value) -> bool {
    v.get("formats")
        .and_then(Value::as_array)
        .is_some_and(|f| !f.is_empty())
        || v.get("url").and_then(Value::as_str).is_some()
}

/// An entry the site lists but won't give (`availability`, or YouTube's own titles for them).
fn gone(e: &Value) -> bool {
    matches!(
        e.get("availability").and_then(Value::as_str),
        Some("private" | "premium_only" | "subscriber_only" | "needs_auth")
    ) || matches!(
        e.get("title").and_then(Value::as_str),
        Some("[Private video]" | "[Deleted video]" | "[Unavailable video]")
    )
}

/// An entry's own page, when it has one that isn't the post's (a Facebook post's video at its
/// own `watch?v=`): yt-dlp looks it up from there. None for an entry that only the post holds.
fn own_page(page: &str, e: &Value) -> Option<String> {
    let own = e.get("webpage_url").and_then(Value::as_str).or_else(|| {
        (e.get("_type").and_then(Value::as_str) == Some("url"))
            .then(|| e.get("url").and_then(Value::as_str))
            .flatten()
    })?;
    let bare = |s: &str| -> String {
        let s = s.split(['#', '?']).next().unwrap_or(s);
        s.trim_end_matches('/').to_ascii_lowercase()
    };
    let web = own.starts_with("http://") || own.starts_with("https://");
    (web && bare(own) != bare(page)).then(|| own.to_owned())
}

fn video_item(url: &str, e: &Value) -> Item {
    let mut it = Item::video(url);
    it.title = text(e, &["title"])
        .and_then(|t| clean_title(&t, None, Some(url)))
        .unwrap_or_default();
    it.duration = e
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d >= 0.0);
    it.thumbnail = e
        .get("thumbnail")
        .and_then(Value::as_str)
        .or_else(|| {
            e.get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|t| t.iter().rev().find_map(|t| t.get("url")?.as_str()))
        })
        .filter(|t| t.starts_with("https://") || t.starts_with("http://"))
        .map(str::to_owned);
    let exact = e.get("filesize").and_then(Value::as_u64);
    let approx = e.get("filesize_approx").and_then(Value::as_u64);
    it.size = exact.or(approx).filter(|s| *s > 0);
    it.approx = exact.is_none() && it.size.is_some();
    it
}

/// The first of `keys` that holds words, trimmed.
pub(super) fn text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|k| v.get(*k)?.as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Who posted it, as yt-dlp names them.
fn author_of(v: &Value) -> Option<String> {
    text(v, &["uploader", "channel", "creator", "uploader_id"]).or_else(|| {
        v.get("entries")
            .and_then(Value::as_array)
            .and_then(|e| e.iter().find_map(|e| text(e, &["uploader", "channel"])))
    })
}
