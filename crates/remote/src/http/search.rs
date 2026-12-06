//! Torrent search for paired devices: the same results as the app's Search view, a torrent's
//! files, and asking the DHT now. Off in DDM, every route answers 409 `{"why": "search-off"}` so
//! the phone can say where to turn it on. A result is added through the usual routes (its magnet
//! link to `/api/add`, or to the phone's own torrent engine).
//!
//! A device's searches go to the app one at a time, the newest first (crate::searches): an
//! older one still waiting is answered 503 `superseded`, and the whole search is answered within
//! `ANSWER_WAIT` (five seconds), its wait for its turn included (503 `no-answer` past it), so a
//! phone typing fast never queues searches the app must work through before the one it shows.

use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use mdm_ipc::api::{self, ErrorAnswer, SearchQuery};
use serde::Deserialize;

use super::{ANSWER_WAIT, Paired, S, ask_app_holding, ask_line, error, json};
use crate::searches::Turn;

/// The longest question taken.
const MAX_Q: usize = 1000;
/// The farthest page.
const MAX_PAGE: u32 = 100;
/// Answers this long or longer go gzipped to a client that takes it (the phone's HTTP client
/// asks for it by itself): a page of 50 results is about 17 KB of JSON and a quarter of that
/// gzipped, one round trip through a relay instead of two on a new connection.
const GZIP_FROM: usize = 1400;

#[derive(Deserialize)]
pub(super) struct SearchParams {
    #[serde(default)]
    q: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    min: Option<u64>,
    #[serde(default)]
    max: Option<u64>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    page: Option<u32>,
    /// The phone's number for this search, higher for each newer one (a phone that gives none
    /// has its searches taken in the order they come).
    #[serde(default)]
    n: Option<u64>,
}

/// `GET /api/search?q=&type=&min=&max=&sort=&page=&n=`.
pub(super) async fn search(
    s: S,
    Paired(device): Paired,
    headers: HeaderMap,
    Query(p): Query<SearchParams>,
) -> Response {
    let q = p.q.trim();
    if q.is_empty() || q.len() > MAX_Q {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let kind = p.kind.filter(|k| !k.is_empty());
    if kind
        .as_deref()
        .is_some_and(|k| !api::search::KINDS.contains(&k))
    {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let sort = p.sort.filter(|k| !k.is_empty());
    if sort
        .as_deref()
        .is_some_and(|o| !api::search::SORTS.contains(&o.trim_start_matches('-')))
    {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let cmd = mdm_ipc::Command {
        search: Some(SearchQuery {
            q: q.to_owned(),
            kind,
            min: p.min,
            max: p.max,
            sort,
            page: p.page.unwrap_or(1).clamp(1, MAX_PAGE),
        }),
        ..Default::default()
    };
    let deadline = tokio::time::Instant::now() + ANSWER_WAIT;
    let place = match tokio::time::timeout_at(deadline, s.inner.searches.turn(&device, p.n)).await {
        Ok(Turn::Go(place)) => place,
        Ok(Turn::Superseded) => {
            return error(StatusCode::SERVICE_UNAVAILABLE, api::search::SUPERSEDED);
        }
        // The one before it still with the app all this time.
        Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer"),
    };
    let left = deadline.saturating_duration_since(tokio::time::Instant::now());
    let line = ask_app_holding(&s.inner, cmd, left, place).await;
    answer(line, takes_gzip(&headers))
}

/// `GET /api/search/{hash}`: a torrent of the index, its files and trackers.
pub(super) async fn details(
    s: S,
    _: Paired,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> Response {
    if !(hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())) {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let cmd = mdm_ipc::Command {
        search_details: Some(hash.to_ascii_lowercase()),
        ..Default::default()
    };
    answer(ask_line(&s, cmd).await, takes_gzip(&headers))
}

#[derive(Deserialize)]
pub(super) struct NowBody {
    q: String,
}

/// `POST /api/search/now` with `{"q": …}`: a magnet link or hash looked up on the DHT now, or
/// words that make DDM look at more of the DHT for a while.
pub(super) async fn now(s: S, _: Paired, axum::Json(b): axum::Json<NowBody>) -> Response {
    let q = b.q.trim();
    if q.is_empty() || q.len() > MAX_Q {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let cmd = mdm_ipc::Command {
        search_now: Some(q.to_owned()),
        ..Default::default()
    };
    answer(ask_line(&s, cmd).await, false)
}

/// `POST /api/search/ask-on`: the phone asks for torrent search to be turned on. The computer
/// asks the person (a notice on its screen, with the phone's name); nothing is turned on from
/// here. Answered `{"started": "asked"}`, or `"already-on"`.
pub(super) async fn ask_on(s: S, Paired(device): Paired) -> Response {
    let name = s
        .inner
        .devices
        .lock()
        .unwrap()
        .list()
        .into_iter()
        .find(|d| d.id == device)
        .map(|d| d.name)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "A phone".to_owned());
    let cmd = mdm_ipc::Command {
        search_ask_on: Some(name.chars().take(80).collect()),
        ..Default::default()
    };
    answer(ask_line(&s, cmd).await, false)
}

/// Whether the request takes a gzipped answer (`Accept-Encoding: gzip`).
fn takes_gzip(h: &HeaderMap) -> bool {
    h.get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|e| {
            let mut parts = e.split(';').map(str::trim);
            let named = parts.next().is_some_and(|n| n.eq_ignore_ascii_case("gzip"));
            // `gzip;q=0` refuses it.
            named && !parts.any(|p| p.replace(' ', "") == "q=0")
        })
}

/// The app's answer as the HTTP answer: its error codes as their statuses (409 while search is
/// off, with `why` for the phone); a long one gzipped when `gzip` (the client takes it).
fn answer(line: Option<String>, gzip: bool) -> Response {
    let Some(line) = line else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
    };
    let Ok(e) = serde_json::from_str::<ErrorAnswer>(&line) else {
        if gzip && line.len() >= GZIP_FROM {
            use std::io::Write;
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            if z.write_all(line.as_bytes()).is_ok()
                && let Ok(bytes) = z.finish()
            {
                return (
                    [
                        (header::CONTENT_TYPE, "application/json"),
                        (header::CONTENT_ENCODING, "gzip"),
                        (header::VARY, "Accept-Encoding"),
                    ],
                    bytes,
                )
                    .into_response();
            }
        }
        return json(line);
    };
    let code = e.code.as_deref().unwrap_or_default();
    let status = match code {
        api::search::OFF => StatusCode::CONFLICT,
        api::search::NOT_FOUND | api::search::LOOKING => StatusCode::NOT_FOUND,
        api::search::BAD => StatusCode::BAD_REQUEST,
        "remote-off" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::BAD_REQUEST,
    };
    let body = serde_json::json!({ "why": code, "error": e.error, "code": code });
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn body(r: Response) -> (StatusCode, serde_json::Value) {
        let status = r.status();
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn the_apps_answers_become_their_statuses() {
        let off = r#"{"error":"torrent search is off","code":"search-off"}"#;
        let (status, b) = body(answer(Some(off.into()), true)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(b["why"], "search-off");
        let looking = r#"{"error":"still looking","code":"looking"}"#;
        assert_eq!(
            body(answer(Some(looking.into()), true)).await.0,
            StatusCode::NOT_FOUND
        );
        let found = r#"{"results":[],"total":0,"page":1,"pages":0,"indexed":3,"crawling":true}"#;
        let (status, b) = body(answer(Some(found.into()), true)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(b["indexed"], 3);
        assert_eq!(
            body(answer(None, true)).await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[tokio::test]
    async fn a_long_answer_goes_gzipped_to_a_client_that_takes_it() {
        let mut h = HeaderMap::new();
        assert!(!takes_gzip(&h));
        h.insert(header::ACCEPT_ENCODING, "br, GZIP".parse().unwrap());
        assert!(takes_gzip(&h));
        h.insert(header::ACCEPT_ENCODING, "gzip;q=0, br".parse().unwrap());
        assert!(!takes_gzip(&h));
        let long = serde_json::json!({ "results": vec!["Sintel 1080p"; 400], "total": 400 });
        let r = answer(Some(long.to_string()), true);
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut text)
            .unwrap();
        assert_eq!(text, long.to_string());
        assert!(bytes.len() < text.len() / 4);
        // A short one, or a client that doesn't take it: as it is.
        let r = answer(Some(long.to_string()), false);
        assert!(r.headers().get(header::CONTENT_ENCODING).is_none());
        let r = answer(Some(r#"{"results":[]}"#.into()), true);
        assert!(r.headers().get(header::CONTENT_ENCODING).is_none());
    }
}
