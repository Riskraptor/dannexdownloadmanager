//! The remote control's web server: the page (`web/`, built in) and its API. Every API request
//! but pairing and the page's texts needs a paired device's token (`Authorization: Bearer …`);
//! every request must name this server (`Host`) and come from its own page (`Origin`), and
//! every answer forbids framing, sniffing and caching.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Query, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::Inner;
use crate::pairing::Check;

mod assets;
mod files;
mod offered;
mod outbox;
mod reach;
mod search;
mod shared;
mod uploads;

pub(crate) use outbox::{outbox_json, tell_outbox};

/// The largest .torrent file taken (as the app's own limit, mdm_torrent::MAX_TORRENT_FILE).
const MAX_TORRENT: usize = 10 << 20;
/// The largest other request body.
const MAX_BODY: usize = 64 << 10;
/// The longest address taken.
pub(super) const MAX_URL: usize = 8192;
/// How long the app gets to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

pub struct State {
    pub(super) inner: Arc<Inner>,
    pub hosts: Vec<String>,
    generation: u64,
}

impl State {
    pub fn new(inner: Arc<Inner>, hosts: Vec<String>, generation: u64) -> Arc<State> {
        Arc::new(State {
            inner,
            hosts,
            generation,
        })
    }
}

type S = axum::extract::State<Arc<State>>;

/// The connection's other end (for the log of pairing tries; tokens are never logged).
#[derive(Clone, Copy, Debug)]
pub struct Peer(pub SocketAddr);

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, crate::tls::Listener>>
    for Peer
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, crate::tls::Listener>) -> Self {
        Peer(*stream.remote_addr())
    }
}

/// What a listener serves: the page and its API when the remote control is on (`page`), and a
/// guest's routes (LAN Boost's), every request through `guard`.
pub fn app(state: Arc<State>, page: bool, guest: Option<Router>) -> Router {
    let base = if page {
        pages(state.clone())
    } else {
        Router::new()
    };
    let all = match guest {
        Some(g) => base.merge(g),
        None => base,
    };
    all.layer(axum::middleware::from_fn_with_state(state, guard))
}

/// The page and its API.
fn pages(state: Arc<State>) -> Router {
    assets::routes(Router::new())
        .route("/api/texts", get(texts))
        .route("/api/pair", post(pair))
        .route("/api/list", get(list))
        .route("/api/add", post(add))
        .route("/api/share", post(shared::share))
        .route("/api/share/{look}", get(shared::look))
        .route(
            "/api/torrent",
            post(torrent).layer(DefaultBodyLimit::max(MAX_TORRENT)),
        )
        .route("/api/act", post(act))
        .route("/api/queue", post(queue))
        .route("/api/forget", post(forget))
        .route("/api/search", get(search::search))
        .route("/api/search/now", post(search::now))
        .route("/api/search/ask-on", post(search::ask_on))
        .route("/api/search/{hash}", get(search::details))
        .route("/api/sent/done", post(offered::done))
        .route("/api/file/{id}", get(files::file))
        .route("/api/node", post(node))
        .route("/api/reach", get(reach::reach))
        .route("/api/upload", post(uploads::start))
        .route(
            "/api/upload/{id}",
            get(uploads::status)
                .put(uploads::piece)
                .delete(uploads::cancel)
                // A piece is written as it comes: no body limit (its range bounds it).
                .layer(DefaultBodyLimit::disable()),
        )
        .route("/api/outbox", get(outbox::list))
        .route(
            "/api/outbox/{id}",
            get(outbox::file).delete(outbox::received),
        )
        .route("/api/events", get(outbox::events))
        .route("/get/{id}/{key}/{name}", get(offered::file))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(state)
}

/// An error answer, shaped as the automation API's (`mdm_ipc::api::ErrorAnswer`).
pub(super) fn error(status: StatusCode, code: &str) -> Response {
    let body = mdm_ipc::api::line(&mdm_ipc::api::ErrorAnswer {
        error: code.replace('-', " "),
        code: Some(code.to_owned()),
    });
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

pub(super) fn json(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// Checks every request before it is handled, and hardens every answer.
async fn guard(s: S, req: Request, next: Next) -> Response {
    // A connection opened before the remote control was turned off or moved.
    if s.inner.state.lock().unwrap().generation != s.generation {
        return error(StatusCode::SERVICE_UNAVAILABLE, "stopped");
    }
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    // DNS rebinding: a web page's own name pointed at this computer.
    if !crate::addrs::host_allowed(crate::addrs::host_of(&host), &s.hosts) {
        return error(StatusCode::MISDIRECTED_REQUEST, "unknown-host");
    }
    // Another site's page sending requests here (its scripts can't read the token, but none of
    // its requests are taken either). The page itself may be opened from a link anywhere.
    if req.uri().path().starts_with("/api/") && !same_origin(headers, &host) {
        return error(StatusCode::FORBIDDEN, "other-origin");
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
             connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    h.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    res
}

/// No `Origin`, or this server's own (`https://` + the `Host` asked for); and not a request a
/// browser marks as sent from another site.
fn same_origin(headers: &HeaderMap, host: &str) -> bool {
    let cross = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("cross-site"));
    let origin = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok());
    // DDM's browser extension (#157): its requests carry its own origin, which no web page can
    // send, and a token like any other.
    if origin.is_some_and(|o| {
        [
            "chrome-extension://",
            "moz-extension://",
            "safari-web-extension://",
        ]
        .iter()
        .any(|p| o.starts_with(p))
    }) {
        return true;
    }
    let origin_ok = match origin {
        None => true,
        Some(o) => o.eq_ignore_ascii_case(&format!("https://{host}")),
    };
    origin_ok && !cross
}

/// A request from a paired device: its id.
pub struct Paired(pub(super) String);

impl FromRequestParts<Arc<State>> for Paired {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, s: &Arc<State>) -> Result<Self, Response> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.len() <= 128);
        let from = parts
            .extensions
            .get::<ConnectInfo<Peer>>()
            .map(|c| c.0.0.ip());
        let device = token.and_then(|t| s.inner.devices.lock().unwrap().check(t, from));
        // From anywhere (crate::reach): only with the token of the device whose node connected.
        let over = parts.extensions.get::<crate::reach::ReachNode>();
        let device = device.filter(|d| {
            over.is_none_or(|n| {
                d.node
                    .as_deref()
                    .is_some_and(|m| m.eq_ignore_ascii_case(&n.0))
            })
        });
        match device {
            Some(d) => Ok(Paired(d.id)),
            None => Err(error(StatusCode::UNAUTHORIZED, "not-paired")),
        }
    }
}

/// How a request came: over the local network, or from anywhere directly or through a relay.
pub struct HowCame(pub(super) crate::receiving::Via);

impl FromRequestParts<Arc<State>> for HowCame {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        s: &Arc<State>,
    ) -> Result<Self, std::convert::Infallible> {
        let over = parts.extensions.get::<crate::reach::ReachNode>();
        Ok(HowCame(s.inner.via(over)))
    }
}

/// Hand `cmd` (marked remote) to the app and answer with what it says.
pub(super) async fn ask(s: &State, cmd: mdm_ipc::Command) -> Response {
    match ask_app(&s.inner, cmd).await {
        Some(a) => json(a),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "no-answer"),
    }
}

/// Hand `cmd` (marked remote) to the app: its answer's line, or None when it didn't answer in
/// time (the search routes' answers are read from it).
pub(super) async fn ask_line(s: &State, cmd: mdm_ipc::Command) -> Option<String> {
    ask_app(&s.inner, cmd).await
}

/// What the app answers `cmd` (marked remote), within [`ANSWER_WAIT`].
pub(crate) async fn ask_app(inner: &Inner, cmd: mdm_ipc::Command) -> Option<String> {
    ask_app_holding(inner, cmd, ANSWER_WAIT, ()).await
}

/// [`ask_app`] within `wait`, `held` kept until the app answered or the wait ended (a search's
/// place with the app, crate::searches), though the request that asked was dropped meanwhile.
pub(super) async fn ask_app_holding<H: Send + 'static>(
    inner: &Inner,
    mut cmd: mdm_ipc::Command,
    wait: Duration,
    held: H,
) -> Option<String> {
    cmd.remote = true;
    let sink = inner.sink.clone();
    tokio::task::spawn_blocking(move || {
        let answer = sink.ask(cmd, wait);
        drop(held);
        answer
    })
    .await
    .ok()
    .flatten()
}

#[derive(Deserialize)]
struct LangQuery {
    #[serde(default)]
    lang: String,
}

async fn texts(s: S, Query(q): Query<LangQuery>) -> Response {
    let lang: String = q.lang.chars().take(200).collect();
    let texts = (s.inner.texts)(&lang);
    json(serde_json::to_string(&texts).unwrap_or_default())
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
    #[serde(default)]
    name: String,
    /// The device's iroh NodeId: it reaches this DDM from any network with it (crate::reach).
    #[serde(default)]
    node: Option<String>,
}

async fn pair(
    s: S,
    ConnectInfo(peer): ConnectInfo<Peer>,
    axum::Json(b): axum::Json<PairBody>,
) -> Response {
    let check = s.inner.pairing.lock().unwrap().check(&b.code, peer.0.ip());
    match check {
        Check::Right => {
            let (device, token) = s.inner.devices.lock().unwrap().add(&b.name);
            if let Some(n) = &b.node {
                s.inner.devices.lock().unwrap().set_node(&device.id, n);
            }
            s.inner.pairing.lock().unwrap().done(&device.name);
            tracing::info!("remote control: {:?} paired ({})", device.name, peer.0.ip());
            // The app shows it (Options' list, the pairing window).
            s.inner.sink.wake();
            // `computer`: this DDM's id, as its mDNS records' `id` says it (crate::advert).
            let computer = {
                let st = s.inner.state.lock().unwrap();
                s.inner.own_id(&st).unwrap_or_default()
            };
            json(
                serde_json::json!({
                    "token": token, "id": device.id, "name": device.name, "computer": computer,
                    "node": s.inner.reach.lock().unwrap().running.as_ref().map(|r| r.node_id()),
                })
                .to_string(),
            )
        }
        Check::Wrong { left } => {
            tracing::info!("remote control: a wrong pairing code ({})", peer.0.ip());
            let body = serde_json::json!({
                "error": "wrong code", "code": "wrong-code", "left": left
            });
            (
                StatusCode::FORBIDDEN,
                [(header::CONTENT_TYPE, "application/json")],
                body.to_string(),
            )
                .into_response()
        }
        Check::NoCode => error(StatusCode::GONE, "no-code"),
        Check::TooSoon => error(StatusCode::TOO_MANY_REQUESTS, "too-soon"),
    }
}

/// The app's list, with the files offered to this device (`sent`).
async fn list(s: S, Paired(device): Paired) -> Response {
    let answer = ask(
        &s,
        mdm_ipc::Command {
            query: Some("list".into()),
            ..Default::default()
        },
    )
    .await;
    offered::with_offers(&s, &device, answer).await
}

#[derive(Deserialize)]
struct AddBody {
    url: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    /// Start now (else it waits in `queue`, the main queue by default).
    #[serde(default)]
    start: bool,
    /// From a browser's private window: kept as such there (out of its history once done).
    #[serde(default)]
    private: bool,
}

async fn add(s: S, Paired(device): Paired, axum::Json(b): axum::Json<AddBody>) -> Response {
    let url = b.url.trim();
    if url.is_empty() || url.len() > MAX_URL {
        return error(StatusCode::BAD_REQUEST, "bad-address");
    }
    shared::ask_followed(
        &s,
        &device,
        mdm_ipc::Command {
            url: Some(url.to_owned()),
            category: b.category.filter(|c| !c.is_empty()),
            queue: b.queue.filter(|q| !q.is_empty()),
            later: !b.start,
            silent: true,
            private: b.private,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct TorrentQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    queue: Option<String>,
    #[serde(default)]
    start: bool,
}

async fn torrent(
    s: S,
    Paired(device): Paired,
    Query(q): Query<TorrentQuery>,
    body: Bytes,
) -> Response {
    // A .torrent file is a bencoded dictionary.
    if body.first() != Some(&b'd') {
        return error(StatusCode::BAD_REQUEST, "not-a-torrent");
    }
    shared::ask_followed(
        &s,
        &device,
        mdm_ipc::Command {
            torrent_file: Some(body.to_vec()),
            category: q.category.filter(|c| !c.is_empty()),
            queue: q.queue.filter(|q| !q.is_empty()),
            later: !q.start,
            silent: true,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct ActBody {
    action: String,
    ids: Vec<u64>,
}

async fn act(s: S, _: Paired, axum::Json(b): axum::Json<ActBody>) -> Response {
    if !matches!(b.action.as_str(), "pause" | "start" | "remove" | "delete") || b.ids.len() > 10_000
    {
        return error(StatusCode::BAD_REQUEST, "bad-action");
    }
    ask(
        &s,
        mdm_ipc::Command {
            action: Some(b.action),
            ids: b.ids,
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct QueueBody {
    name: String,
    start: bool,
}

async fn queue(s: S, _: Paired, axum::Json(b): axum::Json<QueueBody>) -> Response {
    let action = if b.start { "start_queue" } else { "stop_queue" };
    ask(
        &s,
        mdm_ipc::Command {
            action: Some(action.into()),
            queue: Some(b.name),
            ..Default::default()
        },
    )
    .await
}

#[derive(Deserialize)]
struct NodeBody {
    node: String,
}

/// A paired device gives its iroh NodeId (one paired before reach, or with a new one): it
/// reaches this DDM from any network from now on. Answered with this DDM's own, and where it is
/// found now (reach::info).
async fn node(s: S, Paired(id): Paired, axum::Json(b): axum::Json<NodeBody>) -> Response {
    if !s.inner.devices.lock().unwrap().set_node(&id, &b.node) {
        return error(StatusCode::BAD_REQUEST, "bad-node");
    }
    json(reach::info(&s.inner).to_string())
}

/// The device unpairs itself (the page's Forget this device).
async fn forget(s: S, Paired(id): Paired) -> Response {
    s.inner.devices.lock().unwrap().remove(&id);
    s.inner.sink.wake();
    StatusCode::NO_CONTENT.into_response()
}
