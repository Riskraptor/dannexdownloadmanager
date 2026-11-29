//! LAN Boost's routes on the remote control's listener (`/lan/…`): pairing (`pair::answer`), and
//! for paired DDMs only, their token checked on every request: `find` (is this file here?),
//! `have/{id}` (which parts of it, while it downloads), `file/{id}` (its bytes, by ranges) and
//! `torrent` (is this torrent shared here, and at which port?).
//! An unpaired device gets 401 and nothing else; a file is named by an id of its own
//! (`Me::file_id`), never its path, and only the files in the download list are there. Every
//! route answers the local network only (the listener may be on a public address, chosen in
//! Options), and takes small bodies only (`BODY_MOST`).

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, FromRequestParts, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Serialize;

use crate::catalog::{self, Ask, Entry};
use crate::{Inner, pair, ranges};

type S = State<Arc<Inner>>;

/// The bytes read from the disk at once for an answer.
const CHUNK: usize = 256 << 10;

/// The largest request body taken (pairing's and `find`'s are a few hundred bytes).
pub(crate) const BODY_MOST: usize = 8 << 10;

pub(crate) fn router(inner: Arc<Inner>) -> Router {
    Router::new()
        .route("/lan/pair/hello", post(pair::answer::hello))
        .route("/lan/pair/reveal", post(pair::answer::reveal))
        .route("/lan/pair/confirm", post(pair::answer::confirm))
        .route("/lan/pair/cancel", post(pair::answer::cancel))
        .route("/lan/ping", get(ping))
        .route("/lan/find", post(find))
        .route("/lan/have/{id}", get(have))
        .route("/lan/file/{id}", get(file))
        .route("/lan/torrent", post(torrent))
        .layer(axum::extract::DefaultBodyLimit::max(BODY_MOST))
        .layer(axum::middleware::from_fn(local_only))
        .with_state(inner)
}

/// From a private (a cable's link-local too) or loopback address only: 403 to anything else.
async fn local_only(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let local = req
        .extensions()
        .get::<ConnectInfo<mdm_remote::Peer>>()
        .is_some_and(|c| {
            let ip = c.0.0.ip();
            mdm_remote::addrs::is_local_network(ip) || ip.is_loopback()
        });
    if !local {
        return refuse(StatusCode::FORBIDDEN, "not-local");
    }
    next.run(req).await
}

/// A paired DDM starting a torrent asks whether this one shares it now (`Lan::torrent_peers`).
#[derive(Serialize, serde::Deserialize)]
pub(crate) struct TorrentAsk {
    /// Its info hash.
    pub(crate) hash: String,
}

/// This one shares it: the port its torrent session listens on.
#[derive(Serialize, serde::Deserialize)]
pub(crate) struct TorrentHere {
    pub(crate) port: u16,
}

/// Whether this DDM shares torrent `hash` now: its torrent port when it does (the two then trade
/// its pieces directly), 404 otherwise.
async fn torrent(s: S, _: Paired, Json(b): Json<TorrentAsk>) -> Response {
    let (port, hashes) = &*s.torrents.read().unwrap();
    match port {
        Some(port) if hashes.contains(&b.hash.trim().to_ascii_lowercase()) => {
            Json(TorrentHere { port: *port }).into_response()
        }
        _ => refuse(StatusCode::NOT_FOUND, "not-here"),
    }
}

/// The answer to a ping: this computer's time (seconds since 1970).
#[derive(Serialize, serde::Deserialize)]
pub(crate) struct Pong {
    pub(crate) time: i64,
}

/// A paired DDM checks this one is here (an announcement said so: `Inner::check`), and what its
/// clock says.
async fn ping(s: S, _: Paired) -> Response {
    Json(Pong { time: s.now_secs() }).into_response()
}

fn refuse(status: StatusCode, code: &str) -> Response {
    (status, Json(serde_json::json!({ "error": code }))).into_response()
}

/// A request from a paired DDM: its id. From the local network only, its token right.
pub(crate) struct Paired;

impl FromRequestParts<Arc<Inner>> for Paired {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, s: &Arc<Inner>) -> Result<Self, Response> {
        let from = parts
            .extensions
            .get::<ConnectInfo<mdm_remote::Peer>>()
            .map(|c| c.0.0);
        let local = from
            .is_some_and(|a| mdm_remote::addrs::is_local_network(a.ip()) || a.ip().is_loopback());
        let header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        let who = header.and_then(crate::keys::parse_authorization);
        let paired = who.and_then(|(id, token)| {
            let id = pair::id_of(id)?;
            let peers = s.peers.lock().unwrap();
            let p = peers.get(&id)?;
            let want = crate::keys::token(&p.key(), &id, &s.me.id);
            let token = token.to_ascii_lowercase();
            (!p.key().is_empty() && crate::keys::same(token.as_bytes(), want.as_bytes()))
                .then_some(id)
        });
        match (local, paired) {
            (true, Some(id)) => {
                if let Some(addr) = from {
                    // Where it is; its listener's port isn't this connection's.
                    let port = parts
                        .headers
                        .get("x-ddm-port")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u16>().ok());
                    if let Some(port) = port {
                        s.requested(&id, std::net::SocketAddr::new(addr.ip(), port));
                    }
                }
                Ok(Paired)
            }
            _ => Err(refuse(StatusCode::UNAUTHORIZED, "not-paired")),
        }
    }
}

/// One file found, as told.
#[derive(Serialize)]
struct Told {
    id: String,
    complete: bool,
    /// The parts it holds, while it downloads (`ranges::format`), and those its connections
    /// are fetching now.
    have: String,
    coming: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
}

/// The entry with file id `id`, and its running download (None once complete).
fn entry_of(s: &Inner, id: &str) -> Option<(Entry, Option<Arc<dyn mdm_engine::sharing::Running>>)> {
    let e = s
        .catalog
        .read()
        .unwrap()
        .iter()
        .find(|e| s.me.file_id(&e.path) == id)?
        .clone();
    let running = (!e.complete)
        .then(|| mdm_engine::sharing::of(&e.path))
        .flatten();
    Some((e, running))
}

/// What `e` holds now: None for all of it.
fn holds(e: &Entry, running: Option<&dyn mdm_engine::sharing::Running>) -> Option<Vec<(u64, u64)>> {
    if e.complete {
        return None;
    }
    Some(running.map(|r| r.held()).unwrap_or_default())
}

/// Is this file here? The first one in the list that matches (`catalog::matches`).
async fn find(s: S, _: Paired, Json(ask): Json<Ask>) -> Response {
    let entries = s.catalog.read().unwrap().clone();
    for e in entries {
        let running = (!e.complete)
            .then(|| mdm_engine::sharing::of(&e.path))
            .flatten();
        if !catalog::matches(&e, running.as_ref().map(|r| r.facts()).as_ref(), &ask) {
            continue;
        }
        // A finished file still there, at its size; a download that runs.
        if e.complete {
            let ok = tokio::fs::metadata(&e.path)
                .await
                .is_ok_and(|m| m.is_file() && m.len() == e.size);
            if !ok {
                continue;
            }
        } else if running.is_none() {
            continue;
        }
        let have = holds(&e, running.as_deref()).unwrap_or_default();
        let coming = running.as_ref().map(|r| r.coming()).unwrap_or_default();
        let told = Told {
            id: s.me.file_id(&e.path),
            complete: e.complete,
            have: ranges::format(&have),
            coming: ranges::format(&coming),
            sha256: e.sha256.clone().filter(|_| e.complete),
        };
        // Another DDM downloads it too: this one's own downloads ask it at once (`later`).
        if running.is_some() {
            s.asked.notify_waiters();
        }
        return Json(serde_json::json!({ "files": [told] })).into_response();
    }
    Json(serde_json::json!({ "files": [] })).into_response()
}

/// Which parts of file `id` are here now.
async fn have(s: S, _: Paired, Path(id): Path<String>) -> Response {
    let Some((e, running)) = entry_of(&s, &id) else {
        return refuse(StatusCode::NOT_FOUND, "no-file");
    };
    if !e.complete && running.is_none() {
        return refuse(StatusCode::NOT_FOUND, "no-file");
    }
    let have = holds(&e, running.as_deref()).unwrap_or_default();
    let coming = running.as_ref().map(|r| r.coming()).unwrap_or_default();
    Json(serde_json::json!({
        "complete": e.complete,
        "have": ranges::format(&have),
        "coming": ranges::format(&coming),
    }))
    .into_response()
}

/// File `id`'s bytes: the range asked for, when this DDM holds all of it.
async fn file(s: S, _: Paired, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let Some((e, running)) = entry_of(&s, &id) else {
        return refuse(StatusCode::NOT_FOUND, "no-file");
    };
    let size = e.size;
    let asked = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (from, to) = match ranges::requested(asked, size) {
        None => (0, size),
        Some(Ok(r)) => r,
        Some(Err(())) => return range_refused(size),
    };
    let ranged = asked.is_some();
    let body = if e.complete {
        match whole_file(&e, from, to).await {
            Some(b) => b,
            None => return refuse(StatusCode::NOT_FOUND, "no-file"),
        }
    } else {
        let Some(r) = running else {
            return refuse(StatusCode::NOT_FOUND, "no-file");
        };
        if !ranges::covers(&r.held(), from, to) {
            return range_refused(size);
        }
        from_download(r, from, to)
    };
    let mut res = Response::new(body);
    *res.status_mut() = if ranged {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(to - from));
    if ranged && let Ok(v) = HeaderValue::from_str(&format!("bytes {from}-{}/{size}", to - 1)) {
        h.insert(header::CONTENT_RANGE, v);
    }
    res
}

fn range_refused(size: u64) -> Response {
    let mut r = refuse(StatusCode::RANGE_NOT_SATISFIABLE, "not-held");
    if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
        r.headers_mut().insert(header::CONTENT_RANGE, v);
    }
    r
}

/// `[from, to)` of a finished file, streamed from the disk (None: it isn't there at its size).
async fn whole_file(e: &Entry, from: u64, to: u64) -> Option<Body> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut f = tokio::fs::File::open(&e.path).await.ok()?;
    if f.metadata().await.ok()?.len() != e.size {
        return None;
    }
    f.seek(std::io::SeekFrom::Start(from)).await.ok()?;
    let stream = futures::stream::unfold((f, to - from), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; CHUNK.min(left as usize)];
        match f.read_exact(&mut buf).await {
            Ok(_) => Some((
                Ok::<_, std::io::Error>(bytes::Bytes::from(buf)),
                (f, left - CHUNK.min(left as usize) as u64),
            )),
            Err(e) => Some((Err(e), (f, 0))),
        }
    });
    Some(Body::from_stream(stream))
}

/// `[from, to)` of a running download's file, read through its own handle as it is sent.
fn from_download(r: Arc<dyn mdm_engine::sharing::Running>, from: u64, to: u64) -> Body {
    let stream = futures::stream::unfold((r, from), move |(r, at)| async move {
        if at >= to {
            return None;
        }
        let n = CHUNK.min((to - at) as usize);
        let reader = r.clone();
        let read = tokio::task::spawn_blocking(move || reader.read(at, n))
            .await
            .unwrap_or_else(|e| Err(std::io::Error::other(e)));
        match read {
            Ok(b) => Some((
                Ok::<_, std::io::Error>(bytes::Bytes::from(b)),
                (r, at + n as u64),
            )),
            Err(e) => Some((Err(e), (r, to))),
        }
    });
    Body::from_stream(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt as _;

    /// Finding: the listener may be on a public address (chosen in Options), and the pairing
    /// routes took anyone. Every LAN Boost route now answers a private or loopback address only.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn only_the_local_network_is_answered() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
        let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
        let texts: mdm_remote::Texts = Arc::new(|_: &str| mdm_remote::PageTexts::default());
        let rt = tokio::runtime::Handle::current();
        let remote = mdm_remote::Remote::new(rt.clone(), dir.path().join("remote"), sink, texts);
        let lan = crate::Lan::new(rt, dir.path().join("lan"), remote, None);
        let ask = |from: &str, path: &str| {
            let r = router(lan.inner.clone());
            let req = Request::builder()
                .method("POST")
                .uri(path)
                .header("content-type", "application/json")
                .extension(ConnectInfo(mdm_remote::Peer(from.parse().unwrap())))
                .body(Body::from(r#"{"id":"x","name":"x","commit":"","port":1}"#))
                .unwrap();
            async move { r.oneshot(req).await.unwrap().status() }
        };
        for path in ["/lan/pair/hello", "/lan/pair/cancel", "/lan/find"] {
            assert_eq!(ask("203.0.113.9:4000", path).await, 403, "{path}");
            assert_eq!(ask("[2001:db8::1]:4000", path).await, 403, "{path}");
        }
        // From the local network: on to the route (an unpaired device's find: 401).
        assert_eq!(ask("192.168.1.5:4000", "/lan/find").await, 401);
        assert_eq!(ask("127.0.0.1:4000", "/lan/pair/hello").await, 400);
    }
}
