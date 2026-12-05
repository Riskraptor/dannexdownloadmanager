//! A social site's post, for the extension's reading of a page's own API answers
//! (tools/extension/e2e.mjs, the `pagedata` case). The extension reads the lab's answers only
//! when its native host runs with `MDM_PAGE_DATA_LAB` (`mdm_ipc::page::lab_site`).
//! - `GET /page-data/post?id=ID`: the post. Its player plays from a `blob:` (a MediaSource, as a
//!   site's player does) and has no address of its own. Its script (`/assets/pagedata.js`) asks
//!   the site's API for the post (fetch) and for the feed's next post (XMLHttpRequest).
//! - `GET|POST /page-data/api/graphql?id=ID`: the post as the API answers it, JSON behind
//!   Facebook's guard (`for (;;);`). It names the post's two files (`/media/clip.mp4`,
//!   `/media/clip.webm`) and its HLS stream (`/hls/master.m3u8`) by absolute address.
//! - `GET /page-data/api/feed?after=ID`: the feed's next post, another video (`5151515151`), as
//!   plain JSON.
//!
//! `ID` is 5 to 20 digits.

use std::collections::HashMap;

use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The feed's other post: what a click on the first one must not take.
pub const OTHER_POST: &str = "5151515151";

/// The query's `name`, when it is a post's id.
fn id_of(q: Option<String>, name: &str) -> Option<String> {
    let m: HashMap<String, String> = q
        .and_then(|q| serde_urlencoded::from_str(&q).ok())
        .unwrap_or_default();
    m.get(name)
        .filter(|v| (5..=20).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
        .cloned()
}

/// This server's origin as the browser asked for it (its Host header), else 127.0.0.1's.
fn origin(headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .filter(|h| {
            !h.is_empty()
                && h.len() <= 100
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".:-[]".contains(&b))
        })
        .unwrap_or("127.0.0.1");
    format!("http://{host}")
}

fn json(body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

/// `GET /page-data/post?id=ID`.
pub(crate) async fn post(RawQuery(q): RawQuery) -> Response {
    let Some(id) = id_of(q, "id") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        format!(
            "<!doctype html><meta charset=utf-8><title>Lab post {id}</title>\
             <link rel=stylesheet href=/assets/page.css><body>\
             <article id=post data-post={id}><h1>Lab post {id}</h1>\
             <video id=player width=640 height=360 controls></video></article>\
             <script src=/assets/pagedata.js data-id={id} data-api=/page-data/api/graphql \
             data-feed=/page-data/api/feed></script>"
        ),
    )
        .into_response()
}

/// `GET|POST /page-data/api/graphql?id=ID`: the post, behind Facebook's guard.
pub(crate) async fn graphql(headers: HeaderMap, RawQuery(q): RawQuery) -> Response {
    let Some(id) = id_of(q, "id") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let o = origin(&headers);
    json(format!(
        "for (;;);{{\"data\":{{\"video\":{{\"id\":\"{id}\",\"name\":\"Lab post {id}\",\
         \"playable_duration_in_ms\":2000,\
         \"video_versions\":[\
         {{\"url\":\"{o}/media/clip.mp4?named=hd&post={id}\",\"mime_type\":\"video/mp4\",\"width\":1280,\"height\":720}},\
         {{\"url\":\"{o}/media/clip.webm?named=sd&post={id}\",\"mime_type\":\"video/webm\",\"width\":640,\"height\":360}}],\
         \"hls_url\":\"{o}/hls/master.m3u8?post={id}\"}}}},\"extensions\":{{\"is_final\":true}}}}"
    ))
}

/// `GET /page-data/api/feed?after=ID`: the feed's next post, another video.
pub(crate) async fn feed(headers: HeaderMap, RawQuery(q): RawQuery) -> Response {
    if id_of(q, "after").is_none() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let o = origin(&headers);
    let id = OTHER_POST;
    json(format!(
        "{{\"data\":{{\"feed\":[{{\"id\":\"{id}\",\"name\":\"Lab post {id}\",\
         \"video_versions\":[{{\"url\":\"{o}/media/clip.mp4?named=other&post={id}\",\
         \"mime_type\":\"video/mp4\",\"width\":1280,\"height\":720}}]}}]}}}}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_digits_only() {
        assert_eq!(
            id_of(Some("id=4242424242".into()), "id").as_deref(),
            Some("4242424242")
        );
        for q in ["id=42", "id=42424242x", "id=%3Cb%3E12345", "x=4242424242"] {
            assert_eq!(id_of(Some(q.into()), "id"), None, "{q}");
        }
    }

    #[test]
    fn the_origin_is_the_host_asked_for() {
        let mut h = HeaderMap::new();
        assert_eq!(origin(&h), "http://127.0.0.1");
        h.insert(header::HOST, "127.0.0.1:8133".parse().unwrap());
        assert_eq!(origin(&h), "http://127.0.0.1:8133");
        h.insert(header::HOST, "evil\"host".parse().unwrap());
        assert_eq!(origin(&h), "http://127.0.0.1");
    }
}
