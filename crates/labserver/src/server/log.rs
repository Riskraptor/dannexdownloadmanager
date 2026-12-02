//! The request log: each served request's entry, the requests still in flight, and the log's own
//! routes (`GET`/`DELETE /_log`).

use super::*;

/// One served request. `peer` is the client's ip:port, so the port identifies the TCP
/// connection; `conn_req` > 1 means the connection was reused (keep-alive). `req` numbers every
/// logged request; the faults' "every Nth" count only the file requests (/gen, /form).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub req: u64,
    pub peer: SocketAddr,
    pub conn_req: u64,
    pub t_start_ms: u64,
    pub t_end_ms: u64,
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub range: Option<String>,
    pub if_range: Option<String>,
    pub user_agent: Option<String>,
    /// The `Cookie` header, to check credentials don't follow cross-host redirects.
    #[serde(default)]
    pub cookie: Option<String>,
    /// The `Host` header: which host a request through the lab as an HTTP proxy was for (its
    /// absolute address, `GET http://www.youtube.com/…`, routed by its path like any other).
    #[serde(default)]
    pub host: Option<String>,
    /// The `Authorization` header, never in full: its scheme and first 4 characters ("Bearer
    /// good…"), to check a service token reaches its API only (#44).
    #[serde(default)]
    pub authorization: Option<String>,
    /// The `Referer` header.
    #[serde(default)]
    pub referer: Option<String>,
    /// The `Origin` header (a player's request for another site's file carries its page's).
    #[serde(default)]
    pub origin: Option<String>,
    /// The `Sec-Fetch-Mode` header, which browsers send and programs don't (`browser_only`).
    #[serde(default)]
    pub sec_fetch_mode: Option<String>,
    /// The `Accept-Encoding` header.
    #[serde(default)]
    pub accept_encoding: Option<String>,
    /// Over HTTPS (`Config::tls`): whether the connection's TLS ClientHello was a browser's as
    /// `browser_only` tells it, with GREASE values among its cipher suites (as Chrome's and
    /// every Chromium browser's are; programs' TLS libraries send none). None over plain HTTP.
    #[serde(default)]
    pub browser_tls: Option<bool>,
    /// The request's `Content-Type` (a form post's encoding).
    #[serde(default)]
    pub req_content_type: Option<String>,
    /// The request body: its length, SHA-256 (hex) and first 256 bytes (lossy UTF-8). Set for
    /// every method but GET and HEAD, and for those too when they carry a body.
    #[serde(default)]
    pub req_body_len: Option<u64>,
    #[serde(default)]
    pub req_body_sha256: Option<String>,
    #[serde(default)]
    pub req_body_head: Option<String>,
    pub status: u16,
    /// First body byte offset within the file, and planned body length (a page: its length).
    pub body_start: u64,
    pub body_len: u64,
    pub bytes_sent: u64,
    /// `complete`, `dropped` (fault), `aborted` (client closed early), `head`, `error`,
    /// `expired`, `fault:*` (the fault that answered; the tube's `fault:network-down`), `method`
    /// (405), `form` (403, the form lacked its field), `see_other` (303).
    pub outcome: String,
    pub rate: Option<u64>,
    pub drop_at: Option<u64>,
    /// For a `fault:max_conns` refusal: the client's slots as the server counted them then.
    /// The server only sees that a client dropped a response when it next writes to it, so a
    /// response the client is done with can still hold a slot (#224).
    #[serde(default)]
    pub held: Vec<Held>,
    /// Counts the request as in flight until its entry is logged ([`LabServer::settled`]).
    #[serde(skip)]
    #[doc(hidden)]
    pub in_flight: InFlight,
}

/// One of a client's `max_conns` slots at a refusal ([`LogEntry::held`]): the response holding
/// it began at file offset `from` and had been sent up to `sent_to` (exclusive). A slot held by a
/// test ([`LabServer::hold_slot`]), or a response not begun yet, shows as `0..0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub from: u64,
    pub sent_to: u64,
}

/// A request begun and not logged yet: one of the server's in-flight count while it lives (a
/// request dropped before it is logged counts out too). A copy doesn't count.
#[derive(Default)]
pub struct InFlight(pub(super) Option<Arc<Pending>>);

impl Clone for InFlight {
    fn clone(&self) -> Self {
        InFlight(None)
    }
}

impl std::fmt::Debug for InFlight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "InFlight"
        } else {
            "Logged"
        })
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            p.count.fetch_sub(1, Ordering::SeqCst);
            p.changed.notify_waiters();
        }
    }
}

/// How many requests are in flight, and a wake-up when that changes.
#[derive(Default)]
pub struct Pending {
    pub(super) count: AtomicU64,
    pub(super) changed: Notify,
}

/// The log's outcome of an answer a route made fail on purpose (a response extension), in place
/// of `complete`: the tube's pieces dropped while "the network is down".
#[derive(Clone, Copy, Debug)]
pub struct Outcome(pub &'static str);

/// Logs a request to a route answered from memory (pages, streams), whose length is known.
pub(super) async fn log_simple(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let (parts, body) = req.into_parts();
    let body = axum::body::to_bytes(body, 16 << 20)
        .await
        .unwrap_or_default();
    let mut entry = shared.begin(
        peer,
        &parts.method,
        parts.uri.path().to_owned(),
        parts.uri.query().map(str::to_owned),
        &parts.headers,
        &body,
    );
    let head = parts.method == Method::HEAD;
    let resp = next.run(Request::from_parts(parts, Body::from(body))).await;
    let len = resp.body().size_hint().exact().unwrap_or(0);
    entry.body_len = len;
    entry.bytes_sent = if head { 0 } else { len };
    let outcome = match resp.extensions().get::<Outcome>() {
        _ if head => "head",
        Some(o) => o.0,
        None => "complete",
    };
    shared.record(entry, resp.status().as_u16(), outcome);
    resp
}

pub(super) async fn get_log(State(s): State<Arc<Shared>>) -> Json<Vec<LogEntry>> {
    Json(s.log.lock().unwrap().clone())
}

pub(super) async fn clear_log(State(s): State<Arc<Shared>>) -> StatusCode {
    s.log.lock().unwrap().clear();
    StatusCode::NO_CONTENT
}
