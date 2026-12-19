//! An aria2-compatible JSON-RPC endpoint (beyond IDM, as Ghost Downloader and others offer): the
//! programs made for aria2 (AriaNg, aria2's browser add-ons) send downloads to DDM and see its
//! list, as they would aria2's. Off by default (Options → Remote → aria2 programs...).
//!
//! * `POST /jsonrpc` (one request or a batch) and a WebSocket on `GET /jsonrpc`, aria2's own
//!   address and port (6800); its methods in [`rpc`], each a command the app answers as the
//!   automation API ([`mdm_ipc::Command::aria2`]).
//! * aria2's secret: `token:SECRET` first in each call's parameters. Options makes one when it is
//!   turned on (it can be emptied, for this computer only). An address that tries many waits
//!   ([`tries`]).
//! * This computer only (127.0.0.1) unless the local network is allowed, which needs a secret.
//! * Web pages can't use it behind the person's back: on 127.0.0.1 a request must name this
//!   computer (`Host`: no DNS rebinding), and without a secret only a request from no page or
//!   from a browser add-on is taken (`Origin`); with a secret, any page that has it (AriaNg).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

pub mod rpc;
pub mod tries;
pub mod ws;

pub use rpc::Backend;

/// aria2's default port.
pub const PORT: u16 = 6800;

/// The shortest secret Options lets the local network in with (DDM's own have 20 characters).
pub const LAN_SECRET: usize = 12;

/// The largest request taken (a .torrent in base64 fits).
const MAX_BODY: usize = 16 << 20;

/// Where and whether to listen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub on: bool,
    /// 0: any free port (tests).
    pub port: u16,
    /// aria2's `--rpc-secret`: empty, none asked.
    pub secret: String,
    /// Also from other devices on the local network (every address), with a secret only.
    pub lan: bool,
}

impl Config {
    /// Where it listens: this computer only, unless the local network is allowed and a secret
    /// keeps strangers out.
    pub fn address(&self) -> SocketAddr {
        let ip = if self.lan && !self.secret.is_empty() {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        };
        SocketAddr::new(ip, self.port)
    }
}

/// What it is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Listening(SocketAddr),
    /// The port is taken (aria2 itself, often).
    PortInUse(u16),
    Failed(String),
}

/// The endpoint: one per app, cheap to clone.
#[derive(Clone)]
pub struct Aria2 {
    rt: tokio::runtime::Handle,
    backend: Arc<dyn Backend>,
    state: Arc<Mutex<Running>>,
}

#[derive(Default)]
struct Running {
    config: Option<Config>,
    status: Option<Status>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Aria2 {
    pub fn new(rt: tokio::runtime::Handle, backend: Arc<dyn Backend>) -> Aria2 {
        Aria2 {
            rt,
            backend,
            state: Default::default(),
        }
    }

    /// Listen as `config` says: started, stopped or moved when it changed.
    pub fn apply(&self, config: Config) {
        let mut st = self.state.lock().unwrap();
        if st.config.as_ref() == Some(&config) && st.status.is_some() {
            return;
        }
        if let Some(t) = st.task.take() {
            t.abort();
        }
        st.status = Some(if config.on {
            match self.listen(&config) {
                Ok((addr, task)) => {
                    st.task = Some(task);
                    tracing::info!("aria2 endpoint: listening on {addr}");
                    Status::Listening(addr)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                    Status::PortInUse(config.port)
                }
                Err(e) => Status::Failed(e.to_string()),
            }
        } else {
            Status::Off
        });
        st.config = Some(config);
    }

    pub fn status(&self) -> Status {
        self.state
            .lock()
            .unwrap()
            .status
            .clone()
            .unwrap_or(Status::Off)
    }

    fn listen(
        &self,
        config: &Config,
    ) -> std::io::Result<(SocketAddr, tokio::task::JoinHandle<()>)> {
        let std = std::net::TcpListener::bind(config.address())?;
        std.set_nonblocking(true)?;
        let addr = std.local_addr()?;
        let _guard = self.rt.enter();
        let listener = tokio::net::TcpListener::from_std(std)?;
        let app = router(Arc::new(Shared {
            backend: self.backend.clone(),
            secret: config.secret.clone(),
            local: !addr.ip().is_unspecified(),
            tries: Default::default(),
        }))
        .into_make_service_with_connect_info::<SocketAddr>();
        let task = self.rt.spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok((addr, task))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
    }
}

/// What every request is answered with.
pub struct Shared {
    pub backend: Arc<dyn Backend>,
    pub secret: String,
    /// On 127.0.0.1 only: a request must name this computer.
    pub local: bool,
    /// The wrong secrets sent lately, by address.
    pub tries: tries::Tries,
}

impl Shared {
    /// The answer's body to a request's, sent by `from`.
    pub fn answer(&self, from: IpAddr, body: &[u8]) -> Vec<u8> {
        let rpc = rpc::Rpc {
            secret: &self.secret,
            from,
            tries: &self.tries,
            backend: self.backend.as_ref(),
            settle: std::time::Duration::from_millis(150),
        };
        serde_json::to_vec(&rpc.handle(body)).unwrap_or_default()
    }

    /// Whether a request with these headers is taken: on this computer only it must be sent
    /// to this computer's name (`Host`); without a secret, only from no web page or from a
    /// browser add-on (`Origin`).
    pub fn allows(&self, headers: &HeaderMap) -> bool {
        let text = |h: header::HeaderName| headers.get(h).and_then(|v| v.to_str().ok());
        if self.local {
            let host = text(header::HOST).unwrap_or("");
            let name = match host.rsplit_once(':') {
                // `[::1]:6800`, `localhost:6800`; `[::1]` alone.
                Some((n, port)) if port.chars().all(|c| c.is_ascii_digit()) => n,
                _ => host,
            };
            if !matches!(
                name.to_ascii_lowercase().as_str(),
                "127.0.0.1" | "localhost" | "[::1]"
            ) {
                return false;
            }
        }
        if !self.secret.is_empty() {
            return true;
        }
        match text(header::ORIGIN) {
            None => true,
            Some(o) => [
                "chrome-extension://",
                "moz-extension://",
                "safari-web-extension://",
                "extension://",
            ]
            .iter()
            .any(|s| o.starts_with(s)),
        }
    }
}

type S = State<Arc<Shared>>;

/// The address the connection comes from.
type Peer = ConnectInfo<SocketAddr>;

/// `/jsonrpc`: POST, its preflight, and the WebSocket.
pub fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/jsonrpc", post(post_rpc).get(get_rpc).options(preflight))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(shared)
}

/// Pages that may read the answer: the one that asked, once taken (`Shared::allows`).
fn cors(headers: &HeaderMap, mut r: Response) -> Response {
    let h = r.headers_mut();
    let origin = headers
        .get(header::ORIGIN)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("POST, GET, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Authorization"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// Refused: aria2's own words for a request it won't take.
fn refused() -> Response {
    let body = serde_json::json!({
        "jsonrpc": "2.0", "id": null,
        "error": { "code": 1, "message": "Unauthorized" }
    });
    (
        StatusCode::FORBIDDEN,
        [(header::CONTENT_TYPE, "application/json-rpc")],
        body.to_string(),
    )
        .into_response()
}

async fn preflight(State(s): S, headers: HeaderMap) -> Response {
    if !s.allows(&headers) {
        return refused();
    }
    cors(&headers, StatusCode::NO_CONTENT.into_response())
}

async fn post_rpc(
    State(s): S,
    ConnectInfo(peer): Peer,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !s.allows(&headers) {
        return refused();
    }
    let shared = s.clone();
    let Ok(answer) = tokio::task::spawn_blocking(move || shared.answer(peer.ip(), &body)).await
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    cors(
        &headers,
        ([(header::CONTENT_TYPE, "application/json-rpc")], answer).into_response(),
    )
}

/// `GET /jsonrpc`: a WebSocket (aria2's GET with its parameters in the address isn't taken).
async fn get_rpc(State(s): S, ConnectInfo(peer): Peer, mut req: Request) -> Response {
    let headers = req.headers().clone();
    if !s.allows(&headers) {
        return refused();
    }
    let upgrade = headers
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let Some(key) = headers
        .get(header::SEC_WEBSOCKET_KEY)
        .and_then(|v| v.to_str().ok())
        .filter(|_| upgrade)
    else {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            "POST a JSON-RPC request here, or open a WebSocket",
        )
            .into_response();
    };
    let accept = ws::accept_key(key);
    let on = hyper::upgrade::on(&mut req);
    let shared = s.clone();
    tokio::spawn(async move {
        if let Ok(upgraded) = on.await {
            let answer: Arc<dyn Fn(Vec<u8>) -> Vec<u8> + Send + Sync> =
                Arc::new(move |body: Vec<u8>| shared.answer(peer.ip(), &body));
            ws::serve(hyper_util::rt::TokioIo::new(upgraded), answer).await;
        }
    });
    let mut r = StatusCode::SWITCHING_PROTOCOLS.into_response();
    let h = r.headers_mut();
    h.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    h.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    if let Ok(v) = HeaderValue::from_str(&accept) {
        h.insert(header::SEC_WEBSOCKET_ACCEPT, v);
    }
    r
}

#[cfg(test)]
mod tests;
