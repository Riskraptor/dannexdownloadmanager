//! The HTTP client of a connection held to one of several networks: DDM opens its sockets itself
//! ([`crate::net::tcp_connect_on`]: by the adapter's address and, on Windows, its index, which
//! the usual client can't do), looks names up through the network's own DNS, and tries a
//! server's addresses a quarter of a second apart, the one that answered last on this network
//! first (RFC 8305). Requests and answers are reqwest's, so the engine reads them as ever.
//!
//! Only straight connections: a download that goes through a proxy keeps reqwest's own client
//! (`download::clients`), bound to the network's address.

use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use hyper_util::client::legacy::connect::{Connected, Connection};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use reqwest::ResponseBuilderExt;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use url::Url;

use super::{Board, Link};
use crate::dns::{DnsChoice, through};
use crate::download::{Error, NetKind, Options};
use crate::net::{Binding, NetError, Route};
use crate::server::ServerSeen;

/// The head start of each address of a server over the next.
const STAGGER: Duration = Duration::from_millis(250);
/// How long a name's addresses are kept for a download's next connections.
const NAMES: Duration = Duration::from_secs(120);
/// Redirects followed, as the usual client does.
const REDIRECTS: usize = 20;

/// What every connection of a download on one network shares: its names, its TLS set-up.
pub(crate) struct Dialer {
    board: Arc<Board>,
    link: Arc<Link>,
    hosts: HashMap<String, Vec<IpAddr>>,
    dns: DnsChoice,
    extra_roots: Vec<Vec<u8>>,
    tls: Arc<rustls::ClientConfig>,
    connect_timeout: Duration,
    agent: HeaderValue,
    pool_idle: Duration,
    seen: Arc<ServerSeen>,
    names: tokio::sync::Mutex<HashMap<String, (Vec<IpAddr>, Instant)>>,
}

impl Dialer {
    pub(crate) fn new(
        board: Arc<Board>,
        link: Arc<Link>,
        opts: &Options,
        seen: Arc<ServerSeen>,
        pool_idle: Duration,
    ) -> Result<Arc<Dialer>, Error> {
        let tls = |why: rustls::Error| Error::Net {
            kind: NetKind::Tls,
            cause: why.to_string(),
        };
        let mut config = if opts.trust_only.is_empty() {
            crate::ftp::client_config(&opts.extra_roots).map_err(tls)?
        } else {
            let mut roots = rustls::RootCertStore::empty();
            for der in &opts.trust_only {
                let _ = roots.add(der.clone().into());
            }
            rustls::ClientConfig::builder_with_provider(crate::tls::provider())
                .with_safe_default_protocol_versions()
                .map_err(tls)?
                .with_root_certificates(roots)
                .with_no_client_auth()
        };
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Arc::new(Dialer {
            board,
            link,
            hosts: opts
                .hosts
                .iter()
                .map(|(h, ips)| (h.to_ascii_lowercase(), ips.clone()))
                .collect(),
            dns: opts.dns.clone(),
            extra_roots: opts.extra_roots.clone(),
            tls: Arc::new(config),
            connect_timeout: opts.connect_timeout,
            agent: HeaderValue::from_str(&opts.user_agent)
                .unwrap_or_else(|_| HeaderValue::from_static("DDM")),
            pool_idle,
            seen,
            names: Default::default(),
        }))
    }

    /// `host`'s addresses, asked once for all the download's connections on this network.
    async fn addresses(
        &self,
        host: &str,
        port: u16,
        b: &Arc<Binding>,
    ) -> Result<Vec<IpAddr>, Error> {
        let literal = host.trim_matches(['[', ']']);
        let ips = if let Ok(ip) = literal.parse::<IpAddr>() {
            vec![ip]
        } else if let Some(fixed) = self.hosts.get(&host.to_ascii_lowercase()) {
            fixed.clone()
        } else {
            let mut names = self.names.lock().await;
            match names.get(host).filter(|(_, at)| at.elapsed() < NAMES) {
                Some((ips, _)) => ips.clone(),
                None => {
                    let own = self.link.dns();
                    let route = Route::Bound(b.clone());
                    let (found, silent) =
                        through(&self.dns, &own, host, port, &self.extra_roots, &route).await;
                    if silent {
                        self.link
                            .dns_failed
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    let ips = found.map_err(|e| lost(e.to_string()))?;
                    names.insert(host.to_owned(), (ips.clone(), Instant::now()));
                    ips
                }
            }
        };
        let first = ips.first().copied();
        let kept: Vec<IpAddr> = ips.into_iter().filter(|ip| b.reaches(*ip)).collect();
        match first {
            Some(ip) if kept.is_empty() => Err(lost(
                NetError::Family {
                    label: b.label.clone(),
                    ip,
                }
                .to_string(),
            )),
            None => Err(lost(format!("no address for {host}"))),
            _ => Ok(kept),
        }
    }

    /// A TCP connection to `host` through this network: the address that answered last, then
    /// the others `STAGGER` apart (at once when one fails); the first to answer is kept.
    pub(crate) async fn tcp(&self, host: &str, port: u16) -> Result<TcpStream, Error> {
        let Some(b) = self.link.binding() else {
            return Err(lost(format!("{} is not connected", self.link.name())));
        };
        let looked = Instant::now();
        let mut ips = self.addresses(host, port, &b).await?;
        crate::server::dns_spent(looked.elapsed());
        let server = format!("{host}:{port}");
        let known = self.board.good(&self.link, &server);
        if let Some(at) = known.and_then(|ip| ips.iter().position(|i| *i == ip)) {
            let ip = ips.remove(at);
            ips.insert(0, ip);
        }
        let mut tries = JoinSet::new();
        let mut next = 0;
        let mut last: Option<std::io::Error> = None;
        loop {
            if next < ips.len() {
                let (b, addr) = (b.clone(), SocketAddr::new(ips[next], port));
                tries.spawn(async move { (addr.ip(), crate::net::tcp_connect_on(&b, addr).await) });
                next += 1;
            }
            let wait = if next < ips.len() {
                STAGGER
            } else {
                self.connect_timeout
            };
            match tokio::time::timeout(wait, tries.join_next()).await {
                Ok(Some(Ok((ip, Ok(stream))))) => {
                    let _ = stream.set_nodelay(true);
                    self.board.note_good(&self.link, &server, Some(ip));
                    return Ok(stream);
                }
                Ok(Some(Ok((_, Err(e))))) => last = Some(e),
                // All failed, or none answered in time.
                Ok(None) => break,
                Err(_) if next >= ips.len() => break,
                _ => {}
            }
        }
        self.board.note_good(&self.link, &server, None);
        Err(match last {
            Some(e) => dial_error(&e),
            None => lost(String::new()),
        })
    }

    async fn open(&self, uri: &Uri) -> Result<Wire, Error> {
        let secure = uri.scheme_str() == Some("https");
        let host = uri.host().unwrap_or_default();
        let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
        let opening = async {
            let tcp = self.tcp(host, port).await?;
            if !secure {
                return Ok(Wire::Plain(tcp));
            }
            let name =
                rustls::pki_types::ServerName::try_from(host.trim_matches(['[', ']']).to_owned())
                    .map_err(|e| secure_error(&e.to_string()))?;
            let tls = tokio_rustls::TlsConnector::from(self.tls.clone())
                .connect(name, tcp)
                .await
                .map_err(|e| match e.get_ref() {
                    // rustls' own word; anything else is the network's.
                    Some(inner) if inner.is::<rustls::Error>() => secure_error(&inner.to_string()),
                    _ => dial_error(&e),
                })?;
            Ok(Wire::Tls(Box::new(tls)))
        };
        tokio::time::timeout(self.connect_timeout, opening)
            .await
            .unwrap_or_else(|_| Err(lost(String::new())))
    }
}

/// A network failure that says nothing about the server.
fn lost(cause: String) -> Error {
    Error::Net {
        kind: NetKind::Timeout,
        cause,
    }
}

fn secure_error(cause: &str) -> Error {
    if cause.contains(crate::tls::NO_ROOTS) {
        return Error::NoCertificates;
    }
    Error::Net {
        kind: NetKind::Tls,
        cause: cause.to_owned(),
    }
}

/// Refused by the server (its per-address limit, perhaps), or the network's failure.
fn dial_error(e: &std::io::Error) -> Error {
    use std::io::ErrorKind::{ConnectionRefused, ConnectionReset};
    let kind = match e.kind() {
        ConnectionRefused | ConnectionReset => NetKind::Connect,
        _ => NetKind::Timeout,
    };
    Error::Net {
        kind,
        cause: crate::download::strip_os_error_code(&e.to_string()),
    }
}

/// An opened connection.
enum Wire {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

impl AsyncRead for Wire {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Wire::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Wire {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Wire::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Wire::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(s) => Pin::new(s).poll_flush(cx),
            Wire::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Wire::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Wire::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// [`Wire`] as the HTTP client takes it.
struct Opened {
    io: TokioIo<Wire>,
    h2: bool,
}

impl Connection for Opened {
    fn connected(&self) -> Connected {
        let c = Connected::new();
        if self.h2 { c.negotiated_h2() } else { c }
    }
}

impl hyper::rt::Read for Opened {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: hyper::rt::ReadBufCursor<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_read(cx, buf)
    }
}

impl hyper::rt::Write for Opened {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().io).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }
}

/// What the HTTP client asks for a connection.
#[derive(Clone)]
struct Door(Arc<Dialer>);

/// Why a connection wasn't opened, carried through the HTTP client's own error.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct NotOpened(Error);

impl tower_service::Service<Uri> for Door {
    type Response = Opened;
    type Error = NotOpened;
    type Future = Pin<Box<dyn Future<Output = Result<Opened, NotOpened>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), NotOpened>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, uri: Uri) -> Self::Future {
        let dialer = self.0.clone();
        Box::pin(async move {
            let wire = crate::server::timed(&dialer.seen, dialer.open(&uri))
                .await
                .map_err(NotOpened)?;
            let h2 = match &wire {
                Wire::Tls(s) => s.get_ref().1.alpn_protocol() == Some(b"h2"),
                Wire::Plain(_) => false,
            };
            Ok(Opened {
                io: TokioIo::new(wire),
                h2,
            })
        })
    }
}

/// One connection's client on its network. Its own pool holds the one connection, so that each
/// of a download's connections is a TCP connection of its own (`download::clients::Lanes`).
#[derive(Clone)]
pub(crate) struct Held {
    http: hyper_util::client::legacy::Client<Door, reqwest::Body>,
    agent: HeaderValue,
}

impl Held {
    pub(crate) fn new(dialer: &Arc<Dialer>) -> Held {
        Held {
            http: hyper_util::client::legacy::Client::builder(TokioExecutor::new())
                .pool_timer(TokioTimer::new())
                .pool_idle_timeout(dialer.pool_idle)
                .pool_max_idle_per_host(1)
                .timer(TokioTimer::new())
                .http2_adaptive_window(true)
                .build(Door(dialer.clone())),
            agent: dialer.agent.clone(),
        }
    }

    /// Sends `req` (without a body), following its redirects: the download's own headers go
    /// along, its cookies and logins only where `scoped` lets them.
    pub(crate) async fn send(
        &self,
        req: reqwest::Request,
        scoped: impl Fn(&HeaderMap, &Url, &Url) -> HeaderMap,
    ) -> Result<reqwest::Response, Error> {
        let mut url = req.url().clone();
        let mut headers = req.headers().clone();
        for (name, value) in [
            (header::USER_AGENT, self.agent.clone()),
            (header::ACCEPT, HeaderValue::from_static("*/*")),
        ] {
            headers.entry(name).or_insert(value);
        }
        for _ in 0..=REDIRECTS {
            let mut ask = http::Request::builder()
                .method(Method::GET)
                .uri(url.as_str())
                .body(reqwest::Body::default())
                .map_err(|e| lost(e.to_string()))?;
            *ask.headers_mut() = headers.clone();
            let answer = self.http.request(ask).await.map_err(asked_error)?;
            let to = matches!(answer.status().as_u16(), 301 | 302 | 303 | 307 | 308)
                .then(|| answer.headers().get(header::LOCATION))
                .flatten()
                .and_then(|l| url.join(l.to_str().ok()?).ok())
                .filter(|to| matches!(to.scheme(), "http" | "https"));
            let Some(to) = to else {
                return whole(answer, url);
            };
            headers = scoped(&headers, &url, &to);
            url = to;
        }
        Err(Error::Status(StatusCode::LOOP_DETECTED))
    }
}

/// `answer` from `url`, as reqwest's own.
fn whole(
    answer: http::Response<hyper::body::Incoming>,
    url: Url,
) -> Result<reqwest::Response, Error> {
    let (parts, body) = answer.into_parts();
    let mut out = http::Response::builder()
        .status(parts.status)
        .version(parts.version)
        .url(url)
        .body(reqwest::Body::wrap(body))
        .map_err(|e| lost(e.to_string()))?;
    *out.headers_mut() = parts.headers;
    Ok(out.into())
}

/// A request's failure: the connection's own reason when it wasn't opened, else the network's.
fn asked_error(e: hyper_util::client::legacy::Error) -> Error {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&e);
    let mut deepest = String::new();
    while let Some(s) = source {
        if let Some(NotOpened(why)) = s.downcast_ref::<NotOpened>() {
            return why.clone();
        }
        deepest = s.to_string();
        source = s.source();
    }
    Error::Net {
        kind: NetKind::Lost,
        cause: crate::download::strip_os_error_code(&deepest),
    }
}
