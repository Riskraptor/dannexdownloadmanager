//! Whole playlists as a video site has them, made up here so that DDM's lists and subtitles are
//! never tested against a real one:
//! - `GET /lists/channel?playlists=K&videos=N` a channel: a feed whose entries are its K
//!   playlists (3; at most 100);
//! - `GET /lists/playlist?id=P&videos=N` a playlist: a feed of its N videos (6; at most 5000),
//!   "Film 1 of list P" and so on, in order;
//! - `GET /lists/watch?v=P-I` a video's page: a `<video>` (a file the lab makes) with its
//!   captions, the French ones spoken in it and their translations into Croatian and English;
//! - `GET /lists/captions.vtt?v=P-I&lang=fr[&tlang=hr]` those captions (WebVTT; SubRip as
//!   `captions.srt`, which the pages name with `subs=srt`, or with `fmt=srt`). A translation
//!   (`tlang=`) is refused at first, as YouTube refuses its own: 429 the first `refuse=R` times
//!   it is asked for (1; `refuse=always`), then given. `player=1`: refused always, but to a
//!   request with the page's player's token (`pot=lab-player`), as the player itself asks.
//!
//! Each page passes `refuse=`, `player=` and `subs=` on to the addresses it names.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{LazyLock, Mutex};

use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

/// The token the page's own player asks for its captions with.
pub const PLAYER_TOKEN: &str = "lab-player";

/// The languages a video's captions are translated into.
const INTO: [&str; 2] = ["hr", "en"];

/// How often each translation was asked for.
static ASKED: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Mutex::default);

fn query(q: Option<String>) -> HashMap<String, String> {
    q.and_then(|q| serde_urlencoded::from_str(&q).ok())
        .unwrap_or_default()
}

/// The number the query gives for `key`, `usual` without one, at most `most`.
fn number(q: &HashMap<String, String>, key: &str, usual: u32, most: u32) -> u32 {
    q.get(key)
        .and_then(|v| v.parse().ok())
        .unwrap_or(usual)
        .clamp(1, most)
}

fn text<'a>(q: &'a HashMap<String, String>, key: &str, usual: &'a str) -> &'a str {
    q.get(key).map_or(usual, String::as_str)
}

/// A name that may go into an address and a page as it is.
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What a page hands on to the addresses it names.
fn passed_on(q: &HashMap<String, String>) -> String {
    ["refuse", "player", "subs"]
        .iter()
        .filter_map(|k| {
            q.get(*k)
                .filter(|v| safe(v))
                .map(|v| format!("&amp;{k}={v}"))
        })
        .collect()
}

/// A feed named `title`, its entries (title, address) in order.
fn feed(title: &str, entries: impl Iterator<Item = (String, String)>) -> Response {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss version=\"2.0\"><channel>\n<title>{title}</title>\n"
    );
    for (title, link) in entries {
        let _ = writeln!(s, "<item><title>{title}</title><link>{link}</link></item>");
    }
    s.push_str("</channel></rss>\n");
    (
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        s,
    )
        .into_response()
}

fn not_found() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

fn origin(headers: &HeaderMap) -> String {
    let host = (headers.get(header::HOST))
        .and_then(|h| h.to_str().ok())
        .filter(|h| {
            h.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".:-[]".contains(&b))
        })
        .unwrap_or("127.0.0.1");
    format!("http://{host}/lists")
}

/// `GET /lists/channel`.
pub(crate) async fn channel(RawQuery(q): RawQuery, headers: HeaderMap) -> Response {
    let q = query(q);
    let (lists, videos) = (
        number(&q, "playlists", 3, 100),
        number(&q, "videos", 6, 5000),
    );
    let (at, more) = (origin(&headers), passed_on(&q));
    feed(
        "Lab Channel",
        (1..=lists).map(|p| {
            (
                format!("List {p}"),
                format!("{at}/playlist?id={p}&amp;videos={videos}{more}"),
            )
        }),
    )
}

/// `GET /lists/playlist`.
pub(crate) async fn playlist(RawQuery(q): RawQuery, headers: HeaderMap) -> Response {
    let q = query(q);
    let id = text(&q, "id", "1");
    if !safe(id) {
        return not_found();
    }
    let (at, more) = (origin(&headers), passed_on(&q));
    feed(
        &format!("List {id}"),
        (1..=number(&q, "videos", 6, 5000)).map(|i| {
            (
                format!("Film {i} of list {id}"),
                format!("{at}/watch?v={id}-{i}{more}"),
            )
        }),
    )
}

/// `GET /lists/watch`.
pub(crate) async fn watch(RawQuery(q): RawQuery) -> Response {
    let q = query(q);
    let v = text(&q, "v", "");
    let Some((list, i)) = v.rsplit_once('-').filter(|_| safe(v)) else {
        return not_found();
    };
    let more = passed_on(&q);
    let ext = match q.get("subs").map(String::as_str) {
        Some("srt") => "srt",
        _ => "vtt",
    };
    let mut tracks = format!(
        "<track kind=\"captions\" srclang=\"fr\" label=\"French\" src=\"/lists/captions.{ext}?v={v}&amp;lang=fr{more}\">"
    );
    for into in INTO {
        let _ = write!(
            tracks,
            "<track kind=\"captions\" srclang=\"{into}\" label=\"{into}\" src=\"/lists/captions.{ext}?v={v}&amp;lang=fr&amp;tlang={into}{more}\">"
        );
    }
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        format!(
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Film {i} of list {list}</title></head>\n\
             <body><video controls width=\"640\" height=\"360\"><source src=\"/media/clip.mp4?v={v}\" type=\"video/mp4\">{tracks}</video></body></html>\n"
        ),
    )
        .into_response()
}

/// `GET /lists/cover.png`: a video's picture, eight pixels square, all blue.
pub(crate) async fn cover() -> Response {
    const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x08\0\0\0\x08\x08\x02\0\0\0\x4bm)\xdc\
        \0\0\0\x11IDATx\xdac\xd0\xca\xdf\x8a\x151\x0c-\t\0}\xe8S\x81\xebh\x18\xe5\0\0\0\0IEND\xaeB`\x82";
    ([(header::CONTENT_TYPE, "image/png")], PICTURE).into_response()
}

/// `GET /lists/captions.vtt` and `/lists/captions.srt`.
pub(crate) async fn captions(uri: Uri, RawQuery(q): RawQuery) -> Response {
    let q = query(q);
    let (v, lang) = (text(&q, "v", ""), text(&q, "lang", ""));
    if !safe(v) || !safe(lang) {
        return not_found();
    }
    let into = q.get("tlang").map(String::as_str).filter(|t| safe(t));
    if let Some(into) = into {
        let of = format!("{v} {into}");
        let asked = {
            let mut all = ASKED.lock().unwrap_or_else(|e| e.into_inner());
            let n = all.entry(of).or_default();
            *n += 1;
            *n
        };
        let refused = if q.contains_key("player") {
            q.get("pot").map(String::as_str) != Some(PLAYER_TOKEN)
        } else {
            match q.get("refuse").map(String::as_str) {
                Some("always") => true,
                Some(n) => asked <= n.parse().unwrap_or(1),
                None => asked <= 1,
            }
        };
        if refused {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                "too many requests: the lab refuses its translations at first",
            )
                .into_response();
        }
    }
    let says = into.unwrap_or(lang);
    let srt = uri.path().ends_with(".srt") || q.get("fmt").is_some_and(|f| f == "srt");
    let (kind, head, dot) = if srt {
        ("application/x-subrip", "1\n", ',')
    } else {
        ("text/vtt; charset=utf-8", "WEBVTT\n\n", '.')
    };
    (
        [(header::CONTENT_TYPE, kind)],
        format!("{head}00:00:01{dot}000 --> 00:00:04{dot}000\nFilm {v}, in {says}\n"),
    )
        .into_response()
}
