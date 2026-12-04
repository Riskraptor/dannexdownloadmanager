//! Torrent search for paired devices: the same results as the app's Search view, a torrent's
//! files, and asking the DHT now. Off in DDM, every route answers 409 `{"why": "search-off"}` so
//! the phone can say where to turn it on. A result is added through the usual routes (its magnet
//! link to `/api/add`, or to the phone's own torrent engine).

use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use mdm_ipc::api::{self, ErrorAnswer, SearchQuery};
use serde::Deserialize;

use super::{Paired, S, ask_line, error, json};

/// The longest question taken.
const MAX_Q: usize = 1000;
/// The farthest page.
const MAX_PAGE: u32 = 100;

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
}

/// `GET /api/search?q=&type=&min=&max=&sort=&page=`.
pub(super) async fn search(s: S, _: Paired, Query(p): Query<SearchParams>) -> Response {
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
    answer(ask_line(&s, cmd).await)
}

/// `GET /api/search/{hash}`: a torrent of the index, its files and trackers.
pub(super) async fn details(s: S, _: Paired, Path(hash): Path<String>) -> Response {
    if !(hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())) {
        return error(StatusCode::BAD_REQUEST, api::search::BAD);
    }
    let cmd = mdm_ipc::Command {
        search_details: Some(hash.to_ascii_lowercase()),
        ..Default::default()
    };
    answer(ask_line(&s, cmd).await)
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
    answer(ask_line(&s, cmd).await)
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
    answer(ask_line(&s, cmd).await)
}

/// The app's answer as the HTTP answer: its error codes as their statuses (409 while search is
/// off, with `why` for the phone).
fn answer(line: Option<String>) -> Response {
    let Some(line) = line else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
    };
    let Ok(e) = serde_json::from_str::<ErrorAnswer>(&line) else {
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
        let (status, b) = body(answer(Some(off.into()))).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(b["why"], "search-off");
        let looking = r#"{"error":"still looking","code":"looking"}"#;
        assert_eq!(
            body(answer(Some(looking.into()))).await.0,
            StatusCode::NOT_FOUND
        );
        let found = r#"{"results":[],"total":0,"page":1,"pages":0,"indexed":3,"crawling":true}"#;
        let (status, b) = body(answer(Some(found.into()))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(b["indexed"], 3);
        assert_eq!(body(answer(None)).await.0, StatusCode::SERVICE_UNAVAILABLE);
    }
}
