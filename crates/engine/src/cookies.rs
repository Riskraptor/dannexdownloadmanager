//! The person's own cookies for a site (Options → Sites Logins → a login by cookies): read from a
//! cookies.txt file in the Netscape format, as browser add-ons export it, or from a pasted Cookie
//! header, and sent only where they belong. Each cookie goes to its own domain (and its
//! subdomains when it says so), under its path, over HTTPS only when it is secure, and never once
//! it has expired: the rules a browser follows for the same cookies. Their values never reach the
//! log (`Debug` shows names and counts only).
//!
//! A download's requests take them from [`Jar::attach`] (`download::first::get`, a redirect to
//! another of the site's hosts too); the video helper gets the site's own in a cookie file
//! (`mdm_tools::proc::FromBrowser`).

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::{self, HeaderMap, HeaderValue};
use url::Url;

/// One cookie, as a cookies.txt line holds it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Cookie {
    /// Lowercase, without a leading dot.
    pub domain: String,
    /// Sent to the domain's subdomains too (the file's second field, or a leading dot).
    pub subdomains: bool,
    /// Starts with `/`.
    pub path: String,
    /// Sent over HTTPS only.
    pub secure: bool,
    /// When it expires, in seconds since 1970; None: a session cookie (the file's 0).
    pub expires: Option<u64>,
    pub name: String,
    pub value: String,
}

impl std::fmt::Debug for Cookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cookie")
            .field("domain", &self.domain)
            .field("subdomains", &self.subdomains)
            .field("path", &self.path)
            .field("secure", &self.secure)
            .field("expires", &self.expires)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Now, in seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Cookie {
    /// Whether it had expired at `now` (a session cookie never has).
    pub fn expired(&self, now: u64) -> bool {
        self.expires.is_some_and(|e| e <= now)
    }

    /// Whether a request for `url` at `now` carries it: its domain, path and secure rules, and
    /// not expired. Only http(s) addresses.
    pub fn applies(&self, url: &Url, now: u64) -> bool {
        let https = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return false,
        };
        let Some(host) = url.host_str() else {
            return false;
        };
        (https || !self.secure)
            && !self.expired(now)
            && self.domain_matches(&host_of(host))
            && path_matches(&self.path, url.path())
    }

    /// RFC 6265's domain match: the domain itself, or one of its subdomains when it says so (an
    /// address by number only itself).
    fn domain_matches(&self, host: &str) -> bool {
        host == self.domain
            || (self.subdomains
                && host.len() > self.domain.len()
                && host.ends_with(&self.domain)
                && host.as_bytes()[host.len() - self.domain.len() - 1] == b'.'
                && host.parse::<std::net::IpAddr>().is_err())
    }

    /// This cookie, unless no request can carry it as it is.
    pub fn checked(self) -> Option<Cookie> {
        self.sendable().then_some(self)
    }

    /// Can it go in a Cookie header (and a cookie file's line) as it is?
    fn sendable(&self) -> bool {
        valid_name(&self.name)
            && valid_value(&self.value)
            && !self.domain.is_empty()
            && !self.domain.contains([' ', '/', '\t', '\r', '\n', '\0'])
            && self.path.starts_with('/')
            && !self.path.contains(['\t', '\r', '\n', '\0', ';'])
    }
}

/// A host as cookies compare it: lowercase, without a trailing dot or IPv6 brackets.
fn host_of(host: &str) -> String {
    host.trim_end_matches('.')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase()
}

/// RFC 6265's path match: the same path, or one under it.
fn path_matches(cookie: &str, path: &str) -> bool {
    let path = if path.is_empty() { "/" } else { path };
    path == cookie
        || (path.starts_with(cookie)
            && (cookie.ends_with('/') || path.as_bytes().get(cookie.len()) == Some(&b'/')))
}

/// A cookie's name: a token (no separators, spaces or control characters).
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| {
            b.is_ascii_graphic()
                && !matches!(
                    b,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                )
        })
}

/// A cookie's value: what a Cookie header can carry (no `;`, no control characters).
fn valid_value(value: &str) -> bool {
    value
        .bytes()
        .all(|b| (b == b' ' || b.is_ascii_graphic()) && b != b';')
}

/// Whether a cookie of `domain` belongs with `host`'s site: the host's own, one of its parent
/// domains (a sign-in's `.example.com` for www.example.com), or one of its subdomains. A
/// top-level domain alone (`com`) never is.
pub fn related(domain: &str, host: &str) -> bool {
    let (d, h) = (host_of(domain), host_of(host));
    let under = |a: &str, b: &str| {
        a.len() > b.len() && a.ends_with(b) && a.as_bytes()[a.len() - b.len() - 1] == b'.'
    };
    !d.is_empty() && (d == h || (d.contains('.') && (under(&h, &d) || under(&d, &h))))
}

/// A Sites Logins pattern (`example.com`, `*.example.com/members`, `https://example.com`): its
/// host (lowercase, without `*.`, a port or a trailing dot), its path (`/` when none) and whether
/// it says plain `http://`.
pub fn site_parts(pattern: &str) -> (String, String, bool) {
    let pattern = pattern.trim();
    let (plain, rest) = match pattern.split_once("://") {
        Some((scheme, rest)) => (scheme.eq_ignore_ascii_case("http"), rest),
        None => (false, pattern),
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let host = host.strip_prefix("*.").unwrap_or(host);
    // A port isn't a cookie's business (an IPv6 address keeps its colons inside brackets).
    let host = match host.rfind(':') {
        Some(i) if !host[i..].contains(']') => &host[..i],
        _ => host,
    };
    let path = path.split(['?', '#']).next().unwrap_or("/");
    let path = path.trim_end_matches('*');
    let path = if path.is_empty() { "/" } else { path };
    (host_of(host), path.to_owned(), plain)
}

/// The cookies of a cookies.txt file (the Netscape format: domain, subdomains TRUE/FALSE, path,
/// secure TRUE/FALSE, expiry, name and value, separated by tabs, one cookie a line). As browser
/// add-ons write it: `#HttpOnly_` before a domain (an HttpOnly cookie, kept), other `#` lines
/// comments, CRLF or LF, a byte-order mark, an expiry of 0 (a session cookie) or with decimals,
/// an empty value, spaces where tabs belong. Lines that aren't cookies are left out.
pub fn parse_netscape(text: &str) -> Vec<Cookie> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let line = match strip_prefix_ignore_case(line.trim_start(), "#HttpOnly_") {
            Some(rest) => rest,
            None if line.trim_start().starts_with('#') => continue,
            None => line,
        };
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = if line.contains('\t') {
            line.splitn(7, '\t').collect()
        } else {
            line.split_whitespace().collect()
        };
        if let Some(c) = netscape_cookie(&fields) {
            out.push(c);
        }
    }
    out
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len())
        .filter(|p| p.eq_ignore_ascii_case(prefix))
        .map(|_| &s[prefix.len()..])
}

/// One line's fields as a cookie: seven, or six when the value is empty.
fn netscape_cookie(f: &[&str]) -> Option<Cookie> {
    if !(6..=7).contains(&f.len()) {
        return None;
    }
    let flag = |s: &str| s.trim().eq_ignore_ascii_case("TRUE");
    let raw_domain = f[0].trim();
    let domain = host_of(raw_domain.trim_start_matches('.'));
    let path = f[2].trim();
    let expires = f[4]
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|e| e.is_finite() && *e >= 1.0)
        .map(|e| e.min(u64::MAX as f64) as u64);
    let cookie = Cookie {
        subdomains: raw_domain.starts_with('.') || flag(f[1]),
        domain,
        path: if path.starts_with('/') { path } else { "/" }.to_owned(),
        secure: flag(f[3]),
        expires,
        name: f[5].trim().to_owned(),
        value: f
            .get(6)
            .map_or("", |v| v.trim_end_matches(['\r', '\n']))
            .to_owned(),
    };
    cookie.sendable().then_some(cookie)
}

/// A pasted Cookie header (`name=value; name2=value2`, with or without `Cookie:` before it) for
/// the Sites Logins pattern `site`: each a session cookie of the site's host and its subdomains,
/// under the pattern's path, over HTTPS only unless the pattern says `http://`.
pub fn from_header(site: &str, cookie_header: &str) -> Vec<Cookie> {
    let (host, path, plain) = site_parts(site);
    if host.is_empty() {
        return Vec::new();
    }
    let text = cookie_header.trim();
    let text = strip_prefix_ignore_case(text, "cookie:").unwrap_or(text);
    text.split([';', '\n'])
        .filter_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            let c = Cookie {
                domain: host.clone(),
                subdomains: true,
                path: path.clone(),
                secure: !plain,
                expires: None,
                name: name.trim().to_owned(),
                value: value.trim().to_owned(),
            };
            c.sendable().then_some(c)
        })
        .collect()
}

/// `cookies` as a cookies.txt file (the format yt-dlp's and gallery-dl's `--cookies` read).
pub fn netscape(cookies: &[Cookie]) -> String {
    let flag = |b: bool| if b { "TRUE" } else { "FALSE" };
    let mut text = String::from("# Netscape HTTP Cookie File\n");
    for c in cookies.iter().filter(|c| c.sendable()) {
        let domain = if c.subdomains {
            format!(".{}", c.domain)
        } else {
            c.domain.clone()
        };
        text.push_str(&format!(
            "{domain}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            flag(c.subdomains),
            c.path,
            flag(c.secure),
            c.expires.unwrap_or(0),
            c.name,
            c.value
        ));
    }
    text
}

/// The headers a person gives one site's requests (Options → Connection → Sites).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteHeaders {
    /// The site's server, or `*.example.com` for that one and every one under it.
    pub site: String,
    pub headers: HeaderMap,
}

impl SiteHeaders {
    fn applies(&self, url: &Url) -> bool {
        url.host_str().is_some_and(|h| site_takes(&self.site, h))
    }
}

/// Whether `site` as a person wrote it (a server, or `*.example.com` for that one and every one
/// under it) takes `host`.
pub(crate) fn site_takes(site: &str, host: &str) -> bool {
    // An IPv6 address is in brackets in an address, not elsewhere.
    let plain = |s: &str| s.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    let (site, host) = (plain(site), plain(host));
    match site.strip_prefix("*.") {
        Some(base) => host == base || host.ends_with(&format!(".{base}")),
        None => host == site,
    }
}

/// What a person gives sites for their downloads: cookies, every site's, and headers of their
/// own. Each request gets those that apply to its address, and no other server gets them.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Jar {
    cookies: Vec<Cookie>,
    headers: Vec<SiteHeaders>,
    /// The headers go over HTTPS only: the download's own address is a secure one, and they may
    /// hold a key to the site.
    secure: bool,
}

impl std::fmt::Debug for Jar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Their values never: they reach the log.
        let (cookies, sites) = (self.cookies.len(), self.headers.len());
        write!(f, "Jar({cookies} cookies, headers of {sites} sites)")
    }
}

impl Jar {
    pub fn new(cookies: Vec<Cookie>) -> Jar {
        Jar {
            cookies,
            ..Jar::default()
        }
    }

    /// With the sites' own `headers` too (a later one's value wins over an earlier one's), sent
    /// over HTTPS only when `secure`.
    pub fn with_headers(mut self, headers: Vec<SiteHeaders>, secure: bool) -> Jar {
        self.headers.extend(headers);
        self.secure = secure;
        self
    }

    /// The sites' own headers for `url`.
    fn own(&self, url: &Url) -> impl Iterator<Item = &HeaderMap> {
        let may = !self.secure || url.scheme() == "https";
        let own = self.headers.iter().filter(move |_| may);
        own.filter(move |s| s.applies(url)).map(|s| &s.headers)
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty() && self.headers.is_empty()
    }

    pub fn len(&self) -> usize {
        self.cookies.len()
    }

    /// The cookies a request for `url` carries now: the longest paths first (as browsers send
    /// them), the same cookie once.
    fn for_url(&self, url: &Url) -> Vec<&Cookie> {
        let now = now();
        let mut out: Vec<&Cookie> = Vec::new();
        for c in self.cookies.iter().filter(|c| c.applies(url, now)) {
            let same = |o: &&Cookie| o.name == c.name && o.domain == c.domain && o.path == c.path;
            match out.iter().position(same) {
                // A later line for the same cookie replaces it, as a browser's store would.
                Some(i) => out[i] = c,
                None => out.push(c),
            }
        }
        out.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        out
    }

    /// Whether a request for `url` would carry any of them.
    pub fn has_for(&self, url: &Url) -> bool {
        let now = now();
        self.cookies.iter().any(|c| c.applies(url, now)) || self.own(url).next().is_some()
    }

    /// Whether a redirect from `from` to `to` needs its headers made anew: some of these apply to
    /// the new server, or headers given to the old one must not reach it.
    pub fn changes(&self, from: &Url, to: &Url) -> bool {
        let moved = from.host_str() != to.host_str();
        (moved && self.has_for(to))
            || (self.own(from).next().is_some()
                && (moved || (self.secure && to.scheme() != "https")))
    }

    /// The Cookie header for `url` (None: no cookie of these applies).
    pub fn header_for(&self, url: &Url) -> Option<String> {
        let all = self.for_url(url);
        (!all.is_empty()).then(|| {
            all.iter()
                .map(|c| format!("{}={}", c.name, c.value))
                .collect::<Vec<_>>()
                .join("; ")
        })
    }

    /// `url`'s cookies and own headers put into `headers`; those given to another site taken out.
    pub fn attach(&self, headers: &mut HeaderMap, url: &Url) {
        for (name, value) in self.headers.iter().flat_map(|s| &s.headers) {
            if headers.get(name) == Some(value) {
                headers.remove(name);
            }
        }
        for own in self.own(url) {
            for (name, value) in own {
                headers.insert(name.clone(), value.clone());
            }
        }
        self.attach_cookies(headers, url);
    }

    /// The cookies for `url` added to `headers`' Cookie header. The ones it has already (the
    /// browser's, handed over with the download a moment ago) win over the same names here.
    fn attach_cookies(&self, headers: &mut HeaderMap, url: &Url) {
        let mine = self.for_url(url);
        if mine.is_empty() {
            return;
        }
        let given = headers
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let name = |pair: &str| pair.split('=').next().unwrap_or_default().trim().to_owned();
        let taken: std::collections::HashSet<String> = given
            .split(';')
            .map(name)
            .filter(|n| !n.is_empty())
            .collect();
        let mut all: Vec<String> = given
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
        let mut added = std::collections::HashSet::new();
        for c in mine {
            if !taken.contains(&c.name) && added.insert(c.name.clone()) {
                all.push(format!("{}={}", c.name, c.value));
            }
        }
        if let Ok(v) = HeaderValue::from_str(&all.join("; ")) {
            headers.insert(header::COOKIE, v);
        }
    }

    /// The cookies of `url`'s site, not expired, for a helper that asks the site's other hosts
    /// too (the video helper's cookie file): those [`related`] to its host, or to the host
    /// without `www.`, `m.` or `mobile.` before it. Never another site's.
    pub fn for_site(&self, url: &Url) -> Vec<Cookie> {
        let Some(host) = url.host_str().map(host_of) else {
            return Vec::new();
        };
        let base = ["www.", "m.", "mobile."]
            .iter()
            .find_map(|p| host.strip_prefix(p).filter(|b| b.contains('.')))
            .unwrap_or(&host)
            .to_owned();
        let now = now();
        self.cookies
            .iter()
            .filter(|c| !c.expired(now) && (related(&c.domain, &host) || related(&c.domain, &base)))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests;
