//! The connection a browser makes (#668), for the one retry a download gets when a site refused
//! DDM's own as a program's: its bot check (`Error::BotCheck`), or a 412 to a request without
//! preconditions (`download::refused_as_a_program`).
//!
//! Bot checks (Cloudflare's and others') don't only read the User-Agent: they recognise how the
//! connection is made, its TLS handshake, its HTTP/2 settings and the order of its headers.
//! DDM's own connection (reqwest on rustls) doesn't look like a browser's, so a site that lets
//! only browsers through refuses it even when the same file downloads in the browser. This
//! connection is made the way that browser family makes it (`wreq` on BoringSSL, with
//! `wreq-util`'s profiles: Chrome's for Chrome and the Chromium browsers, Edge's, Opera's,
//! Firefox's, Safari's), with the download's own User-Agent and headers (the browser's cookies
//! for that site, handed over by the extension, scoped to it as everywhere: `scoped_headers`).
//!
//! It solves nothing: no script runs, no challenge is answered. A site that wants its challenge
//! solved still refuses, and the download fails as before (the browser can take it).
//!
//! Everything else stays the engine's: the proxy (`Options::proxy`), the DNS and the network
//! adapter (`Options::dns`, `Options::route`: a connection that can't be held to the adapter
//! isn't made), speed limits, stop and resume (`download.rs` reads its answers like reqwest's).
//! It follows redirects itself, as `get` does, so credentials never leave the site.
//!
//! Built with the `browser-connection` feature (on by default; BoringSSL needs CMake, a C
//! compiler, libclang and, on Windows, NASM to build). Without it, `AVAILABLE` is false and the
//! bot check's refusal stands.

use bytes::Bytes;
use reqwest::StatusCode;
use reqwest::header::{HeaderMap, HeaderValue};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::download::{Body, Error, Head, Options};

/// Whether this build has the browser-like connection.
pub const AVAILABLE: bool = cfg!(feature = "browser-connection");

/// Most HTTP redirects a request follows (as `download::MAX_REDIRECTS`, browsers' 20).
#[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
const MAX_REDIRECTS: usize = 20;

/// A download's browser-like connections (`Browser::new`): a client for each, so that each has a
/// connection of its own over HTTP/2 too (as `download::Lanes`). The first request's is
/// connection 0's.
pub(crate) struct Browser {
    #[cfg(feature = "browser-connection")]
    clients: std::sync::Mutex<std::collections::HashMap<u32, wreq::Client>>,
    /// Makes another connection's client, as the first one was made.
    #[cfg(feature = "browser-connection")]
    maker: imp::Maker,
    /// The User-Agent its requests carry: the download's own.
    #[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
    agent: HeaderValue,
    #[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
    route: crate::net::Route,
    /// The first address is on this computer, which isn't bound to the adapter (#35): its
    /// redirects may only lead back here.
    #[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
    stay_here: bool,
    /// What the person gives sites (cookies, headers): a redirect's next server gets its own.
    #[cfg_attr(not(feature = "browser-connection"), allow(dead_code))]
    jar: Option<std::sync::Arc<crate::cookies::Jar>>,
}

/// An answer's body coming in through the browser-like connection.
pub(crate) struct Stream {
    #[cfg(feature = "browser-connection")]
    inner: std::pin::Pin<Box<dyn futures::Stream<Item = wreq::Result<Bytes>> + Send>>,
    /// Its first bytes, taken to look at them (`peek`): they come first.
    first: Option<Bytes>,
    len: Option<u64>,
    /// The answer says where it ends (`download::tells_its_end`).
    tells_its_end: bool,
}

impl Stream {
    /// The next bytes; None at the end.
    pub(crate) async fn chunk(&mut self) -> Result<Option<Bytes>, Error> {
        if let Some(b) = self.first.take() {
            return Ok(Some(b));
        }
        #[cfg(feature = "browser-connection")]
        {
            use futures::StreamExt;
            match self.inner.next().await {
                None => Ok(None),
                Some(Ok(b)) => Ok(Some(b)),
                Some(Err(e)) => Err(net_error(&e)),
            }
        }
        #[cfg(not(feature = "browser-connection"))]
        Ok(None)
    }

    /// Its first bytes, left in it: None when there are none, or not within `wait`.
    pub(crate) async fn peek(&mut self, wait: std::time::Duration) -> Result<Option<Bytes>, Error> {
        if self.first.is_none() {
            self.first = match tokio::time::timeout(wait, self.chunk()).await {
                Ok(chunk) => chunk?,
                Err(_) => None,
            };
        }
        Ok(self.first.clone())
    }

    /// The bytes it will carry, if known.
    pub(crate) fn len(&self) -> Option<u64> {
        self.len
    }

    pub(crate) fn tells_its_end(&self) -> bool {
        self.tells_its_end
    }
}

impl Browser {
    /// A client for `url` with `opts`' User-Agent (or the one `headers` carry, which wins as it
    /// does on DDM's own requests), proxy, DNS and network adapter. Refused when this build has
    /// none, or when the adapter can't hold its connections (the kill switch, #35).
    pub(crate) fn new(opts: &Options, url: &Url, headers: &HeaderMap) -> Result<Browser, Error> {
        let agent = headers
            .get(reqwest::header::USER_AGENT)
            .cloned()
            .or_else(|| HeaderValue::from_str(&opts.user_agent).ok())
            .filter(|a| !a.is_empty())
            .or_else(|| HeaderValue::from_str(&crate::agent::automatic()).ok())
            .unwrap_or_else(|| HeaderValue::from_static(crate::agent::IE11_USER_AGENT));
        #[cfg(feature = "browser-connection")]
        {
            let maker = imp::Maker::new(opts, url, agent.to_str().unwrap_or(""))?;
            let (client, stay_here) = maker.client()?;
            Ok(Browser {
                clients: std::sync::Mutex::new([(0, client)].into()),
                maker,
                agent,
                route: opts.route.clone(),
                stay_here,
                jar: opts.cookies.clone(),
            })
        }
        #[cfg(not(feature = "browser-connection"))]
        {
            let _ = (url, agent);
            Err(Error::BotCheck)
        }
    }

    /// Connection `id`'s client.
    #[cfg(feature = "browser-connection")]
    fn client(&self, id: u32) -> Result<wreq::Client, Error> {
        let mut clients = self.clients.lock().unwrap();
        if let Some(c) = clients.get(&id) {
            return Ok(c.clone());
        }
        let (client, _) = self.maker.client()?;
        clients.insert(id, client.clone());
        Ok(client)
    }

    /// Connection `id`'s next request opens a new connection.
    pub(crate) fn renew(&self, id: u32) {
        #[cfg(feature = "browser-connection")]
        self.clients.lock().unwrap().remove(&id);
        #[cfg(not(feature = "browser-connection"))]
        let _ = id;
    }

    /// On connection `id`, `GET url` with `headers` (a `Range` among them for a range: then
    /// without compression, as browsers ask for ranges), its HTTP redirects followed with the
    /// credentials scoped to each address and the cookies a redirect sets kept for its own site
    /// (as `get` does). With the answer, the headers as they go on at the address it ended at.
    pub(crate) async fn get(
        &self,
        id: u32,
        url: Url,
        headers: HeaderMap,
        ranged: bool,
        cancel: &CancellationToken,
    ) -> Result<(Head, Body, HeaderMap), Error> {
        #[cfg(feature = "browser-connection")]
        {
            let client = self.client(id)?;
            imp::get(self, &client, url, headers, ranged, cancel).await
        }
        #[cfg(not(feature = "browser-connection"))]
        {
            let _ = (id, url, headers, ranged, cancel);
            Err(Error::BotCheck)
        }
    }
}

/// The same connection for requests the engine's downloads don't make: a stream's playlist, its
/// pieces and their keys (`mdm_tools::pieces`), when their site refuses DDM's own.
pub struct BrowserConnection(Browser);

/// An answer to a [`BrowserConnection`]'s request, its compression undone.
pub struct BrowserAnswer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// Where it came from, its redirects followed.
    pub url: Url,
    body: Stream,
}

impl BrowserConnection {
    /// Whether this build can make one.
    pub const AVAILABLE: bool = AVAILABLE;

    /// A connection for `url`'s site as the browser `headers`' User-Agent names (else `opts`')
    /// makes it, under `opts`' proxy, DNS and network adapter. An error where this build has
    /// none ([`AVAILABLE`]).
    pub fn new(opts: &Options, url: &Url, headers: &HeaderMap) -> Result<Self, Error> {
        Browser::new(opts, url, headers).map(Self)
    }

    /// `GET url` with `headers` (`ranged`: a `Range` among them), its redirects followed.
    pub async fn get(
        &self,
        url: Url,
        headers: HeaderMap,
        ranged: bool,
        cancel: &CancellationToken,
    ) -> Result<BrowserAnswer, Error> {
        let (head, body, _) = self.0.get(0, url, headers, ranged, cancel).await?;
        let Body::Browser(body) = body else {
            return Err(Error::BotCheck);
        };
        Ok(BrowserAnswer {
            status: head.status,
            headers: head.headers,
            url: head.url,
            body,
        })
    }
}

impl BrowserAnswer {
    /// The bytes it will carry, if known.
    pub fn size(&self) -> Option<u64> {
        self.body.len()
    }

    /// The next bytes; None at the end.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, Error> {
        self.body.chunk().await
    }
}

/// Whether an answer (`status`, `headers`) refuses DDM's connection for not being a browser's: a
/// bot check that says so, or 412 to a request that set no condition (as
/// `download::refused_as_a_program` takes a download's).
pub fn refuses_programs(status: StatusCode, headers: &HeaderMap) -> bool {
    crate::download::is_bot_check(status, headers) || status == StatusCode::PRECONDITION_FAILED
}

/// The first answer through the browser-like connection is the file (or its start): 200, or
/// 206; never the site's refusal, nor a web page where a file was expected (`expects`, as `get`
/// decides it).
pub(crate) fn check_first(head: &Head, expects: bool) -> Result<(), Error> {
    use crate::download::{is_bot_check, is_web_page, named, retry_after};
    match head.status {
        StatusCode::OK | StatusCode::PARTIAL_CONTENT => {}
        s if s == StatusCode::TOO_MANY_REQUESTS || s == StatusCode::SERVICE_UNAVAILABLE => {
            return Err(Error::Throttled(s, retry_after(&head.headers)));
        }
        s if is_bot_check(s, &head.headers) => return Err(Error::BotCheck),
        s => return Err(Error::Status(s)),
    }
    let page = is_web_page(&head.headers) && !named(&head.headers);
    if page && (expects || crate::sites::expects_file(&head.url)) {
        return Err(Error::GotWebPage);
    }
    Ok(())
}

/// A failure of the browser-like connection in the engine's words (`Error::Net`).
#[cfg(feature = "browser-connection")]
fn net_error(e: &wreq::Error) -> Error {
    use crate::download::NetKind;
    let kind = if e.is_tls() {
        NetKind::Tls
    } else if e.is_timeout() {
        NetKind::Timeout
    } else if e.is_body() || e.is_decode() {
        NetKind::Lost
    } else {
        NetKind::Connect
    };
    // The adapter's refusal (#35) as itself, from wherever it was raised.
    let mut source = std::error::Error::source(e);
    let mut cause = None;
    while let Some(s) = source {
        if let Some(n) = s.downcast_ref::<crate::net::NetError>() {
            return Error::Adapter(n.clone());
        }
        cause = Some(s.to_string());
        source = s.source();
    }
    let cause = cause
        .map(|c| crate::download::strip_os_error_code(&c))
        .filter(|c| !c.contains("://"))
        .unwrap_or_default();
    Error::Net { kind, cause }
}

#[cfg(feature = "browser-connection")]
mod imp {
    use std::sync::Arc;

    use reqwest::header::{self, HeaderMap, HeaderValue};
    use tokio_util::sync::CancellationToken;
    use url::Url;
    use wreq_util::{Emulation, Platform, Profile};

    use super::{Browser, MAX_REDIRECTS, Stream, net_error};
    use crate::download::{
        Body, Error, Head, Options, Proxy, add_cookies, cancellable, scoped_headers, set_cookies,
        tells_its_end,
    };
    use crate::net::{self, NetError, Route};

    /// How long an idle connection is kept (as the download client's).
    const POOL_IDLE: std::time::Duration = std::time::Duration::from_secs(15);

    /// What a download's clients are made of; the certificates they trust are read once.
    pub(super) struct Maker {
        opts: Options,
        url: Url,
        agent: String,
        trusted: wreq::tls::trust::CertStore,
    }

    impl Maker {
        pub(super) fn new(opts: &Options, url: &Url, agent: &str) -> Result<Maker, Error> {
            Ok(Maker {
                opts: opts.clone(),
                url: url.clone(),
                agent: agent.to_owned(),
                trusted: cert_store(&opts.extra_roots)?,
            })
        }

        /// A client, and whether its connections stay on this computer (unbound).
        pub(super) fn client(&self) -> Result<(wreq::Client, bool), Error> {
            client(&self.opts, &self.url, &self.agent, self.trusted.clone())
        }
    }

    fn client(
        opts: &Options,
        url: &Url,
        agent: &str,
        trusted: wreq::tls::trust::CertStore,
    ) -> Result<(wreq::Client, bool), Error> {
        let route = &opts.route;
        net::check_url(route, url)?;
        let port = url.port_or_known_default().unwrap_or(443);
        let (proxy, through_local_proxy) = proxy_for(opts, url)?;
        let mut b = wreq::Client::builder()
            .emulation(emulation_for(agent))
            // Followed in `get`, where credentials are scoped as everywhere in DDM.
            .redirect(wreq::redirect::Policy::none())
            .connect_timeout(opts.connect_timeout)
            .read_timeout(opts.read_timeout)
            .pool_idle_timeout(POOL_IDLE)
            .pool_max_idle_per_host(1)
            .tls_cert_store(trusted)
            .dns_resolver(Arc::new(Dns(crate::dns::Resolver::of(opts, port, route))));
        b = match proxy {
            Some(p) => b.proxy(p),
            None => b.no_proxy(),
        };
        // As the download client (`download::client`): a connection to this computer isn't
        // bound, and its redirects may then only lead back here.
        let to_this_computer = through_local_proxy
            || (net::is_this_computer(url.host_str().unwrap_or_default())
                && !matches!(opts.proxy, Proxy::Manual { .. } | Proxy::Pac { .. }));
        let b = bind(b, route, to_this_computer)?;
        let client = b.build().map_err(|e| net_error(&e))?;
        Ok((
            client,
            to_this_computer && !through_local_proxy && !route.is_any(),
        ))
    }

    /// The certificates the connection trusts: Mozilla's, the system's (as DDM's own connection
    /// trusts them: an antivirus's or a company's HTTPS inspection puts its own there) and
    /// `extra` (the tests' own CA). The system's are read once.
    fn cert_store(extra: &[Vec<u8>]) -> Result<wreq::tls::trust::CertStore, Error> {
        static SYSTEM: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
        let system = SYSTEM.get_or_init(|| {
            rustls_native_certs::load_native_certs()
                .certs
                .into_iter()
                .map(|c| c.to_vec())
                .collect()
        });
        wreq::tls::trust::CertStore::builder()
            .add_der_certs(
                webpki_root_certs::TLS_SERVER_ROOT_CERTS
                    .iter()
                    .map(|c| c.as_ref()),
            )
            .add_der_certs(system.iter())
            .add_der_certs(extra.iter())
            .build()
            .map_err(|e| net_error(&e))
    }

    /// `builder` held to `route`'s adapter as `net::bind_client` holds DDM's own clients: the
    /// address on Windows, the device on Linux, the interface on macOS. Elsewhere, refused.
    fn bind(
        builder: wreq::ClientBuilder,
        route: &Route,
        to_this_computer: bool,
    ) -> Result<wreq::ClientBuilder, NetError> {
        match route {
            Route::Any => Ok(builder),
            Route::Down { label } => Err(NetError::Down {
                label: label.clone(),
            }),
            Route::Bound(_) if to_this_computer => Ok(builder),
            Route::Bound(b) => {
                #[cfg(windows)]
                {
                    Ok(builder.local_address(b.one_address()))
                }
                #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
                {
                    Ok(builder.interface(b.device()?.to_owned()))
                }
                // No way to hold a socket to the adapter here: no connection rather than one
                // around it.
                #[cfg(not(any(
                    windows,
                    target_os = "linux",
                    target_os = "android",
                    target_os = "macos"
                )))]
                {
                    let _ = builder;
                    Err(NetError::Down {
                        label: b.label.clone(),
                    })
                }
            }
        }
    }

    /// The proxy for `url` as `download::client` picks it (none, the system's, the manual one
    /// for its scheme, the script's first usable route), checked against the adapter the same
    /// way; and whether it is on this computer (its connections then aren't bound).
    fn proxy_for(opts: &Options, url: &Url) -> Result<(Option<wreq::Proxy>, bool), Error> {
        let (address, login) = match &opts.proxy {
            Proxy::None => (None, None),
            Proxy::System => (net::system_proxy(url), None),
            Proxy::Manual {
                url: proxy,
                login,
                http,
                https,
            } => {
                let covers = if url.scheme() == "https" {
                    *https
                } else {
                    *http
                };
                (covers.then(|| proxy.clone()), login.clone())
            }
            Proxy::Pac { script } => {
                let first = crate::pac::routes(script, url).ok().and_then(|routes| {
                    routes.into_iter().find_map(|r| match r {
                        crate::pac::Route::Direct => Some(None),
                        crate::pac::Route::Proxy(p) => {
                            wreq::Proxy::all(p.as_str()).ok().map(|_| Some(p))
                        }
                    })
                });
                (first.unwrap_or_else(|| net::system_proxy(url)), None)
            }
        };
        let Some(address) = address else {
            return Ok((None, false));
        };
        let host = Url::parse(&address)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        let local = net::is_this_computer(&host);
        if !local && let Ok(ip) = host.trim_matches(['[', ']']).parse() {
            opts.route.check(ip)?;
        }
        let bad = |_| Error::Net {
            kind: crate::download::NetKind::Connect,
            cause: format!("the proxy {host} can't be used"),
        };
        let mut proxy = wreq::Proxy::all(address.as_str()).map_err(bad)?;
        if let Some((user, pass)) = login {
            proxy = proxy.basic_auth(&user, &pass);
        }
        Ok((Some(proxy), local))
    }

    /// The profile of the browser `agent` names, at its version (the newest profile up to it;
    /// the oldest when it is older than all), on its system: Edge's, Opera's, Firefox's,
    /// Safari's, else Chrome's (Chrome, Brave, Vivaldi and the other Chromium browsers name
    /// themselves Chrome; so does nothing else).
    pub(super) fn emulation_for(agent: &str) -> Emulation {
        let (profile, platform) = choose(agent);
        Emulation::builder()
            .profile(profile)
            .platform(platform)
            .build()
    }

    /// The profile and system `emulation_for` takes for `agent`.
    pub(super) fn choose(agent: &str) -> (Profile, Platform) {
        // The dotted version after `key` ("Chrome/142.0.7444.59": [142, 0, 7444, 59]).
        let version_after = |key: &str| -> Option<Vec<u32>> {
            let at = agent.find(key)? + key.len();
            let dotted: String = agent[at..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let parts: Vec<u32> = dotted.split('.').map_while(|d| d.parse().ok()).collect();
            (!parts.is_empty()).then_some(parts)
        };
        let (family, version) = if let Some(v) = version_after("Edg/") {
            ("Edge", Some(v))
        } else if let Some(v) = version_after("OPR/") {
            ("Opera", Some(v))
        } else if let Some(v) = version_after("Firefox/") {
            ("Firefox", Some(v))
        } else if let Some(v) = version_after("Chrome/") {
            ("Chrome", Some(v))
        } else if agent.contains("Safari/") {
            ("Safari", version_after("Version/"))
        } else {
            ("Chrome", None)
        };
        let platform = if agent.contains("Android") {
            Platform::Android
        } else if agent.contains("iPhone") || agent.contains("iPad") {
            Platform::IOS
        } else if agent.contains("Macintosh") || agent.contains("Mac OS X") {
            Platform::MacOS
        } else if agent.contains("Linux") || agent.contains("X11") || agent.contains("CrOS") {
            Platform::Linux
        } else {
            Platform::Windows
        };
        (profile(family, version), platform)
    }

    /// `family`'s profile closest to `version` from below (`emulation_for`).
    fn profile(family: &str, version: Option<Vec<u32>>) -> Profile {
        // Each profile's family and version, from its name ("Chrome142": [142], "Safari26_4":
        // [26, 4]): the plain desktop ones only (not FirefoxPrivate, SafariIos…).
        let mut ours: Vec<(Vec<u32>, Profile)> = Profile::VARIANTS
            .iter()
            .filter_map(|p| {
                let name = format!("{p:?}");
                let rest = name.strip_prefix(family)?;
                let parts: Option<Vec<u32>> = rest.split('_').map(|d| d.parse().ok()).collect();
                parts.filter(|v| !v.is_empty()).map(|v| (v, *p))
            })
            .collect();
        ours.sort_by(|a, b| a.0.cmp(&b.0));
        let pick = match version {
            Some(v) => ours
                .iter()
                .rev()
                .find(|(m, _)| *m <= v)
                .or(ours.first())
                .map(|(_, p)| *p),
            None => ours.last().map(|(_, p)| *p),
        };
        pick.unwrap_or_default()
    }

    /// DDM's resolver (`dns::Resolver`: the chosen DNS, only addresses the adapter reaches)
    /// for the browser-like client.
    struct Dns(crate::dns::Resolver);

    impl wreq::dns::Resolve for Dns {
        fn resolve(&self, name: wreq::dns::Name) -> wreq::dns::Resolving {
            match name.as_str().parse::<reqwest::dns::Name>() {
                Ok(n) => reqwest::dns::Resolve::resolve(&self.0, n),
                Err(e) => {
                    Box::pin(
                        async move { Err(Box::new(e) as Box<dyn std::error::Error + Send + Sync>) },
                    )
                }
            }
        }
    }

    pub(super) async fn get(
        b: &Browser,
        client: &wreq::Client,
        url: Url,
        headers: HeaderMap,
        range: bool,
        cancel: &CancellationToken,
    ) -> Result<(Head, Body, HeaderMap), Error> {
        let (mut url, mut headers) = (url, headers);
        for _ in 0..=MAX_REDIRECTS {
            net::check_url(&b.route, &url)?;
            if b.stay_here && !net::is_this_computer(url.host_str().unwrap_or_default()) {
                return Err(NetError::Unbound {
                    label: b.route.label().unwrap_or_default().to_owned(),
                }
                .into());
            }
            let mut req = client
                .get(url.as_str())
                .headers(headers.clone())
                .header(header::USER_AGENT, b.agent.clone());
            if range {
                // As browsers ask for a part of a file: its bytes as they are.
                req = req.header(
                    header::ACCEPT_ENCODING,
                    HeaderValue::from_static("identity"),
                );
            }
            let resp = cancellable(cancel, async {
                req.send().await.map_err(|e| net_error(&e))
            })
            .await?;
            if resp.status().is_redirection()
                && let Some(next) = resp
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|l| l.to_str().ok())
                    .and_then(|l| url.join(l).ok())
                    .filter(|n| matches!(n.scheme(), "http" | "https"))
            {
                let cookies = set_cookies(resp.headers());
                headers = scoped_headers(&headers, &url, &next);
                // Its own site's, never from https down to http (as the user's own cookies).
                let same_site =
                    next.host_str() == url.host_str() || crate::sites::same_party(&url, &next);
                if same_site && !(url.scheme() == "https" && next.scheme() != "https") {
                    add_cookies(&mut headers, &cookies);
                }
                if let Some(jar) = b.jar.as_deref().filter(|j| j.changes(&url, &next)) {
                    jar.attach(&mut headers, &next);
                }
                url = next;
                continue;
            }
            let head = Head {
                status: resp.status(),
                headers: resp.headers().clone(),
                url: url.clone(),
                len: resp.content_length(),
            };
            let body = Body::Browser(Stream {
                first: None,
                len: head.len,
                tells_its_end: tells_its_end(resp.version(), &head.headers, head.len),
                inner: Box::pin(resp.bytes_stream()),
            });
            return Ok((head, body, headers));
        }
        Err(Error::Net {
            kind: crate::download::NetKind::Connect,
            cause: "too many redirects".to_owned(),
        })
    }
}

#[cfg(all(test, feature = "browser-connection"))]
mod tests {
    use super::imp::choose;

    fn profile_of(agent: &str) -> String {
        format!("{:?}", choose(agent))
    }

    #[test]
    fn the_profile_follows_the_browser_named() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0";
        let safari = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15";
        let newer = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/999.0.0.0 Safari/537.36";
        assert!(
            profile_of(chrome).contains("Chrome142"),
            "{}",
            profile_of(chrome)
        );
        assert!(profile_of(chrome).contains("Windows"));
        assert!(profile_of(edge).contains("Edge140"), "{}", profile_of(edge));
        assert!(
            profile_of(firefox).contains("Firefox145"),
            "{}",
            profile_of(firefox)
        );
        assert!(profile_of(firefox).contains("Linux"));
        assert!(
            profile_of(safari).contains("Safari26_1"),
            "{}",
            profile_of(safari)
        );
        assert!(profile_of(safari).contains("MacOS"));
        assert!(
            profile_of(newer).contains("Chrome149"),
            "{}",
            profile_of(newer)
        );
    }
}
