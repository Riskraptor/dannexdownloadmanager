//! Where a download's server is, as the download sees it (#140): the address that answered, how
//! long its own connections took to open (no extra probe: every connection the client opens is
//! timed), whether a proxy stood in between, and the CDN its answer names. The app places the
//! address on the map (`mdm-geo`, on this computer).
//!
//! The round trip: a TCP connection opens in one round trip; over https its TLS handshake takes
//! one more (TLS 1.3). The time a connection took to open, its name lookup left out (the
//! resolver reports it, `dns_spent`), divided by those round trips, is the round trip's
//! estimate; the quickest of the download's connections is kept.

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

/// What the download learnt of its server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    /// The address that answered: the server's, or the proxy's when one carried the request.
    pub ip: Option<IpAddr>,
    /// The round trip to it, estimated from its connections' opening (see the module).
    pub rtt: Option<Duration>,
    /// A proxy carried the requests: `ip` is the proxy's, and the round trip is to it.
    pub proxied: bool,
    /// The CDN the answer names (its headers): the address is one of its servers near the
    /// downloader, not the site owner's.
    pub cdn: Option<&'static str>,
    /// The slowest look-up of the server's name its connections waited for ("Why is it slow?":
    /// a DNS server that takes seconds holds every new connection up that long).
    pub dns: Option<Duration>,
}

/// The download's [`Server`], filled as its connections open and its answers come.
#[derive(Debug, Default)]
pub struct ServerSeen {
    inner: Mutex<Seen>,
}

#[derive(Debug, Default)]
struct Seen {
    server: Server,
    /// The quickest connection's opening, and whether the answer came over https.
    quickest: Option<Duration>,
    tls: bool,
    /// The address asked last, wherever its redirects led.
    last: Option<url::Url>,
    /// The server asked last, by name (none for an address, or behind a proxy), and its port.
    host: Option<(String, u16)>,
}

impl ServerSeen {
    pub fn get(&self) -> Option<Server> {
        let s = self.inner.lock().unwrap();
        let mut server = s.server.clone();
        // What a connection's opening held (TLS or not) is known from the answer.
        let answered = s.last.is_some();
        server.rtt = s
            .quickest
            .filter(|_| answered)
            .map(|d| d / if s.tls { 2 } else { 1 });
        let known = server.ip.is_some() || server.rtt.is_some() || server.dns.is_some();
        known.then_some(server)
    }

    pub(crate) fn set_proxied(&self, proxied: bool) {
        self.inner.lock().unwrap().server.proxied = proxied;
    }

    fn connected_in(&self, d: Duration) {
        let mut s = self.inner.lock().unwrap();
        if s.quickest.is_none_or(|q| d < q) {
            s.quickest = Some(d);
        }
    }

    /// A connection waited `d` for the server's name to be looked up.
    fn looked_up_in(&self, d: Duration) {
        let mut s = self.inner.lock().unwrap();
        if s.server.dns.is_none_or(|w| d > w) {
            s.server.dns = Some(d);
        }
    }

    /// An answer: who sent it, over what, and the CDN its headers name.
    pub(crate) fn answered(&self, resp: &reqwest::Response) {
        let mut s = self.inner.lock().unwrap();
        if let Some(a) = resp.remote_addr() {
            s.server.ip = Some(a.ip());
        }
        s.tls = resp.url().scheme() == "https";
        s.last = Some(resp.url().clone());
        // The last answer's: a redirect's server may have been another CDN's.
        s.server.cdn = cdn_of(resp.headers());
        s.host = resp
            .url()
            .domain()
            .zip(resp.url().port_or_known_default())
            .filter(|_| resp.remote_addr().is_some())
            .map(|(h, p)| (h.to_owned(), p));
    }

    /// The address that answered last.
    pub(crate) fn last(&self) -> Option<url::Url> {
        self.inner.lock().unwrap().last.clone()
    }

    /// The server asked last and the address it answered from; None behind a proxy, and for a
    /// server asked by its address.
    pub(crate) fn asked_at(&self) -> Option<(String, u16, IpAddr)> {
        let s = self.inner.lock().unwrap();
        let (host, port) = s.host.clone()?;
        (!s.server.proxied).then_some((host, port, s.server.ip?))
    }
}

/// The CDN an answer's headers name, by the headers each one sets on what it serves.
pub(crate) fn cdn_of(h: &reqwest::header::HeaderMap) -> Option<&'static str> {
    let has = |name: &str| h.contains_key(name);
    let says = |name: &str, what: &str| {
        h.get(name)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().contains(what))
    };
    if has("cf-ray") || says("server", "cloudflare") {
        Some("Cloudflare")
    } else if has("x-amz-cf-id") || says("via", "cloudfront") {
        Some("Amazon CloudFront")
    } else if says("x-served-by", "cache-") || has("x-fastly-request-id") {
        Some("Fastly")
    } else if says("server", "akamai") || has("x-akamai-transformed") || has("akamai-grn") {
        Some("Akamai")
    } else if has("x-azure-ref") || has("x-msedge-ref") {
        Some("Azure Front Door")
    } else if has("x-goog-generation") || says("server", "gws") || says("via", "google") {
        Some("Google")
    } else if has("x-bunny-cache") || says("server", "bunnycdn") || has("cdn-requestid") {
        Some("Bunny CDN")
    } else {
        None
    }
}

tokio::task_local! {
    /// The time the name lookup took within a connection's opening (the resolver adds it).
    static DNS_SPENT: std::cell::Cell<Duration>;
}

/// The resolver's lookup took `d`: left out of the connection's time.
pub(crate) fn dns_spent(d: Duration) {
    let _ = DNS_SPENT.try_with(|c| c.set(c.get() + d));
}

/// A layer around the client's connector: each connection's opening timed into `seen`.
#[derive(Clone)]
pub(crate) struct Timed(pub Arc<ServerSeen>);

impl<S> tower_layer::Layer<S> for Timed {
    type Service = TimedService<S>;
    fn layer(&self, inner: S) -> Self::Service {
        TimedService {
            inner,
            seen: self.0.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct TimedService<S> {
    inner: S,
    seen: Arc<ServerSeen>,
}

impl<S, R> tower_service::Service<R> for TimedService<S>
where
    S: tower_service::Service<R>,
    S::Future: Send + 'static,
    S::Response: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<S::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: R) -> Self::Future {
        let seen = self.seen.clone();
        let fut = self.inner.call(req);
        Box::pin(async move { timed(&seen, fut).await })
    }
}

/// A connection's opening (`opening`) timed into `seen`.
pub(crate) async fn timed<T, E>(
    seen: &ServerSeen,
    opening: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    let started = Instant::now();
    let dns = std::cell::Cell::new(Duration::ZERO);
    let (res, dns) = DNS_SPENT
        .scope(dns, async move {
            let res = opening.await;
            (res, DNS_SPENT.with(|c| c.get()))
        })
        .await;
    if res.is_ok() {
        seen.connected_in(started.elapsed().saturating_sub(dns));
    }
    if !dns.is_zero() {
        seen.looked_up_in(dns);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdns_are_named_by_their_headers() {
        let h = |pairs: &[(&'static str, &'static str)]| {
            let mut m = reqwest::header::HeaderMap::new();
            for (k, v) in pairs {
                m.insert(*k, v.parse().unwrap());
            }
            cdn_of(&m)
        };
        assert_eq!(h(&[("cf-ray", "8a1-FRA")]), Some("Cloudflare"));
        assert_eq!(h(&[("server", "cloudflare")]), Some("Cloudflare"));
        assert_eq!(h(&[("x-amz-cf-id", "abc")]), Some("Amazon CloudFront"));
        assert_eq!(h(&[("x-served-by", "cache-fra-123-FRA")]), Some("Fastly"));
        assert_eq!(h(&[("server", "AkamaiGHost")]), Some("Akamai"));
        assert_eq!(h(&[("server", "nginx")]), None);
        assert_eq!(h(&[]), None);
    }

    #[test]
    fn the_round_trip_is_the_quickest_connection_over_its_round_trips() {
        let seen = ServerSeen::default();
        assert_eq!(seen.get(), None);
        seen.connected_in(Duration::from_millis(80));
        seen.connected_in(Duration::from_millis(60));
        seen.connected_in(Duration::from_millis(90));
        // Before the answer nothing tells TLS's round trip from the connection's.
        assert_eq!(seen.get(), None);
        seen.inner.lock().unwrap().last = Some("http://a.test/".parse().unwrap());
        assert_eq!(seen.get().unwrap().rtt, Some(Duration::from_millis(60)));
        seen.inner.lock().unwrap().tls = true;
        assert_eq!(seen.get().unwrap().rtt, Some(Duration::from_millis(30)));
    }

    /// The slowest name look-up a connection waited for is kept ("Why is it slow?").
    #[test]
    fn the_slowest_name_lookup_is_kept() {
        let seen = ServerSeen::default();
        seen.connected_in(Duration::from_millis(40));
        assert_eq!(seen.get(), None);
        seen.looked_up_in(Duration::from_millis(1800));
        seen.looked_up_in(Duration::from_millis(3));
        assert_eq!(seen.get().unwrap().dns, Some(Duration::from_millis(1800)));
    }
}
