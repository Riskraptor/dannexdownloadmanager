//! One request of a grab: the context its jobs share (the client, the cookies, robots.txt, the
//! pause between two requests to a site) and a page, style sheet or file fetched.

use super::*;

/// What a job fetches a page for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Html,
    Style,
}

#[derive(Clone)]
pub(super) struct Job {
    pub(super) url: Url,
    pub(super) depth: u32,
    pub(super) kind: Kind,
    pub(super) page: Option<Url>,
}

impl Job {
    pub(super) fn waiting(&self) -> Waiting {
        Waiting {
            url: self.url.to_string(),
            depth: self.depth,
            style: self.kind == Kind::Style,
            page: self.page.as_ref().map(Url::to_string),
        }
    }

    pub(super) fn of(w: &Waiting) -> Option<Job> {
        Some(Job {
            url: Url::parse(&w.url).ok()?,
            depth: w.depth,
            kind: if w.style { Kind::Style } else { Kind::Html },
            page: w.page.as_deref().and_then(|p| Url::parse(p).ok()),
        })
    }

    /// The start page (no page before it).
    pub(super) fn first(&self) -> bool {
        self.depth == 0 && self.page.is_none()
    }
}

/// What a job brought back.
pub(super) enum Fetched {
    /// A page or a style sheet: where it ended (redirects followed) and its text.
    Page {
        job: Job,
        at: Url,
        body: String,
    },
    /// Not a page after all: a file, named by the server or its address.
    File {
        job: Job,
        name: String,
        size: Option<u64>,
    },
    Skipped(Job),
    Failed(Job, Fault),
}

/// What the requests of one grab share.
pub(super) struct Ctx {
    net: Net,
    pub(super) start: Url,
    obey_robots: bool,
    delay: Duration,
    clients: Mutex<HashMap<String, reqwest::Client>>,
    /// When each site may be asked again.
    gate: Mutex<HashMap<String, Instant>>,
    robots: Mutex<HashMap<String, RobotsCell>>,
    /// The cookies each site set in its answers (its host's), sent back to it for the rest of
    /// the grab, as a browser keeps a session's.
    jar: Mutex<HashMap<String, Vec<(String, String)>>>,
}

/// One site's robots.txt rules, asked once however many requests wait for them.
type RobotsCell = Arc<tokio::sync::OnceCell<Arc<Rules>>>;

impl Ctx {
    pub(super) fn new(spec: &Spec, start: Url, net: Net) -> Ctx {
        Ctx {
            net,
            start,
            obey_robots: spec.robots,
            delay: Duration::from_millis(u64::from(spec.delay_ms)),
            clients: Mutex::default(),
            gate: Mutex::default(),
            robots: Mutex::default(),
            jar: Mutex::default(),
        }
    }

    /// The engine's client for `url`'s site (one per site: the proxy may differ by site).
    fn client(&self, url: &Url) -> Result<reqwest::Client, Fault> {
        let origin = url.origin().ascii_serialization();
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = clients.get(&origin) {
            return Ok(c.clone());
        }
        let c = mdm_engine::http_client(&self.net.opts, url)
            .map_err(|e| Fault::Network(e.to_string()))?;
        clients.insert(origin, c.clone());
        Ok(c)
    }

    /// A request to `url`: with the login and cookies on the start address's site, and the
    /// cookies `url`'s site set during the grab.
    pub(super) fn request(
        &self,
        method: reqwest::Method,
        url: &Url,
    ) -> Result<reqwest::RequestBuilder, Fault> {
        let mut req = self.client(url)?.request(method, url.clone());
        if let Some((user, pass)) = &self.net.login
            && crate::Scope::SameHost.allows(&self.start, url)
        {
            req = req.basic_auth(user, Some(pass));
        }
        if let Some(cookies) = self.cookies_for(url) {
            req = req.header(COOKIE, cookies);
        }
        Ok(req)
    }

    /// The start address's site's cookies (`site_cookies`), as a `Cookie` header.
    pub(super) fn site_cookies(&self) -> Option<String> {
        self.cookies_for(&self.start)
    }

    /// The cookies sent to `url`: the user's on the start address's site, and those `url`'s
    /// site set during the grab.
    fn cookies_for(&self, url: &Url) -> Option<String> {
        let home = crate::Scope::SameHost.allows(&self.start, url);
        let mut cookies: Vec<String> = Vec::new();
        if home && let Some(given) = self.net.cookies.as_deref().map(str::trim) {
            cookies.extend(
                given
                    .split(';')
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_owned),
            );
        }
        if let Some(host) = url.host_str() {
            let jar = self.jar.lock().unwrap_or_else(|e| e.into_inner());
            for (name, value) in jar.get(host).into_iter().flatten() {
                // One the user gave goes first, the site's own of that name is left out.
                if !cookies
                    .iter()
                    .any(|c| c.split('=').next() == Some(name.as_str()))
                {
                    cookies.push(format!("{name}={value}"));
                }
            }
        }
        (!cookies.is_empty()).then(|| cookies.join("; "))
    }

    /// The cookies an answer from `url` sets, kept for the rest of the grab (an expired one,
    /// `Max-Age=0`, taken out).
    fn keep_cookies(&self, url: &Url, headers: &HeaderMap) {
        let Some(host) = url.host_str() else { return };
        let mut jar = self.jar.lock().unwrap_or_else(|e| e.into_inner());
        for v in headers.get_all(reqwest::header::SET_COOKIE) {
            let Ok(v) = v.to_str() else { continue };
            let mut parts = v.split(';');
            let Some((name, value)) = parts.next().and_then(|p| p.split_once('=')) else {
                continue;
            };
            let (name, value) = (name.trim().to_owned(), value.trim().to_owned());
            if name.is_empty() {
                continue;
            }
            let expired = parts.any(|p| {
                let p = p.trim().to_ascii_lowercase();
                p == "max-age=0" || p.starts_with("max-age=-")
            });
            let site = jar.entry(host.to_owned()).or_default();
            site.retain(|(n, _)| *n != name);
            if !expired && site.len() < MAX_JAR {
                site.push((name, value));
            }
        }
    }

    /// The robots.txt rules of `url`'s site (asked once per site; every rule open when not
    /// followed).
    pub(super) async fn rules(&self, url: &Url, cancel: &CancellationToken) -> Arc<Rules> {
        if !self.obey_robots {
            return Arc::new(Rules::open());
        }
        let origin = url.origin().ascii_serialization();
        let cell = self
            .robots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(origin)
            .or_default()
            .clone();
        cell.get_or_init(|| async {
            let Ok(robots) = url.join("/robots.txt") else {
                return Arc::new(Rules::open());
            };
            Arc::new(self.fetch_robots(&robots, cancel).await)
        })
        .await
        .clone()
    }

    async fn fetch_robots(&self, robots: &Url, cancel: &CancellationToken) -> Rules {
        self.wait_turn(robots, None, cancel).await;
        let Ok(req) = self.request(reqwest::Method::GET, robots) else {
            return Rules::open();
        };
        let resp = match tokio::time::timeout(HEAD_TIMEOUT, req.send()).await {
            Ok(Ok(r)) => r,
            // No answer at all: as a server error (RFC 9309 2.3.1.4).
            _ => return Rules::closed(),
        };
        let status = resp.status();
        if status.is_server_error() {
            return Rules::closed();
        }
        if !status.is_success() {
            // 4xx: no robots.txt, every path allowed.
            return Rules::open();
        }
        match tokio::time::timeout(HEAD_TIMEOUT, read_limited(resp, robots::MAX_SIZE)).await {
            Ok(Ok(body)) => {
                Robots::parse(&String::from_utf8_lossy(&body)).rules_for(robots::PRODUCT)
            }
            _ => Rules::closed(),
        }
    }

    /// Wait until `url`'s site may be asked again (the pause, or the robots.txt's longer one).
    pub(super) async fn wait_turn(
        &self,
        url: &Url,
        rules: Option<&Rules>,
        cancel: &CancellationToken,
    ) {
        let delay = rules
            .and_then(|r| r.delay)
            .map_or(self.delay, |d| d.min(MAX_ROBOTS_DELAY).max(self.delay));
        let origin = url.origin().ascii_serialization();
        let at = {
            let mut gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let at = gate.get(&origin).copied().unwrap_or(now).max(now);
            gate.insert(origin, at + delay);
            at
        };
        tokio::select! {
            _ = tokio::time::sleep_until(at) => {}
            _ = cancel.cancelled() => {}
        }
    }
}

/// `resp`'s body, at most `max` bytes of it.
async fn read_limited(mut resp: reqwest::Response, max: usize) -> Result<Vec<u8>, reqwest::Error> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let room = max - buf.len();
        buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if buf.len() >= max {
            break;
        }
    }
    Ok(buf)
}

/// The size a response's `Content-Length` says (a HEAD's body is empty: the header is read).
pub(super) fn length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The path and query of `url`, as robots.txt rules are matched against them.
pub(super) fn robots_path(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    }
}

/// Fetch one page or style sheet.
pub(super) async fn fetch(ctx: Arc<Ctx>, job: Job, cancel: CancellationToken) -> Fetched {
    let rules = ctx.rules(&job.url, &cancel).await;
    if !rules.allows(&robots_path(&job.url)) {
        return Fetched::Skipped(job);
    }
    ctx.wait_turn(&job.url, Some(&rules), &cancel).await;
    if cancel.is_cancelled() {
        return Fetched::Failed(job, Fault::Network("stopped".into()));
    }
    let req = match ctx.request(reqwest::Method::GET, &job.url) {
        Ok(r) => r,
        Err(f) => return Fetched::Failed(job, f),
    };
    let resp = match tokio::time::timeout(REQUEST_TIMEOUT, req.send()).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return Fetched::Failed(job, Fault::Network(e.to_string())),
        Err(_) => return Fetched::Failed(job, Fault::Network("timed out".into())),
    };
    ctx.keep_cookies(resp.url(), resp.headers());
    if !resp.status().is_success() {
        return Fetched::Failed(job, Fault::Status(resp.status().as_u16()));
    }
    let at = resp.url().clone();
    let headers = resp.headers().clone();
    let mime = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_html = mime.starts_with("text/html") || mime.starts_with("application/xhtml");
    let is_css = mime.starts_with("text/css");
    let readable = match job.kind {
        Kind::Html => is_html || (mime.is_empty() && filter::may_be_page(&at)),
        Kind::Style => is_css || (!is_html && at.path().to_ascii_lowercase().ends_with(".css")),
    };
    if !readable {
        // A file: its name from the server, else its address, with the extension its type
        // has when the name lacks one.
        let cd = headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok());
        let mut name = mdm_engine::naming::file_name(cd, &at);
        if filter::extension(&name).is_none()
            && let Some(ext) = filter::extension_for_mime(&mime)
        {
            name = format!("{name}.{ext}");
        }
        return Fetched::File {
            job,
            name,
            size: length(&headers),
        };
    }
    let max = match job.kind {
        Kind::Html => MAX_PAGE,
        Kind::Style => MAX_STYLE,
    };
    match tokio::time::timeout(REQUEST_TIMEOUT, read_limited(resp, max)).await {
        Ok(Ok(body)) => Fetched::Page {
            job,
            at,
            body: String::from_utf8_lossy(&body).into_owned(),
        },
        Ok(Err(e)) => Fetched::Failed(job, Fault::Network(e.to_string())),
        Err(_) => Fetched::Failed(job, Fault::Network("timed out".into())),
    }
}
