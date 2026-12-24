//! Options → Connection → Sites: what downloads from one site are asked with, instead of what
//! Options says for all of them: the number of connections, the User-Agent, headers, the proxy,
//! and the certificate allowed for it.
//! They grew out of Connection's Exceptions (a number of connections for a server), which a list
//! from before brings along (`Settings::exceptions_into_sites`).

use std::sync::Arc;

use super::*;
use mdm_engine::cookies::{Jar, SiteHeaders};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

/// One site's own settings. Empty or 0: as for every other site.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    /// Its server (`example.com`), or `*.example.com` for that one and every one under it.
    pub site: String,
    pub connections: u32,
    pub user_agent: String,
    /// One on a line, `Name: value`. Sealed on disk like the passwords: they can hold a key.
    #[serde(with = "sealed")]
    pub headers: String,
    pub proxy: SiteProxy,
    /// [`SiteProxy::Own`]'s address, with its login if it has one
    /// (`http://user:password@proxy.example.com:3128`, `socks5h://127.0.0.1:1080`).
    #[serde(with = "sealed")]
    pub proxy_address: String,
    /// The certificate allowed for it, by its SHA-256 ("3A:0F:…"): one nobody this computer
    /// knows vouches for (its download's "Why doesn't it connect?").
    pub certificate: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteProxy {
    /// As Options → Proxy / Socks says.
    #[default]
    AsSet,
    None,
    System,
    Own,
}

/// Headers DDM sets itself, or that say how the file travels: a site's own may not change them.
const NOT_OWN: &[&str] = &[
    "host",
    "range",
    "if-range",
    "content-length",
    "content-type",
    "transfer-encoding",
    "accept-encoding",
    "connection",
    "keep-alive",
    "te",
    "trailer",
    "upgrade",
    "expect",
    "cookie",
    "user-agent",
    "proxy-authorization",
    "proxy-connection",
];

/// The headers written in `text`, one on a line; or the first line (from 1) that isn't one, or
/// that DDM must set itself.
pub fn read_headers(text: &str) -> Result<HeaderMap, usize> {
    let mut out = HeaderMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let header = line.split_once(':').and_then(|(name, value)| {
            let name = HeaderName::from_bytes(name.trim().as_bytes()).ok()?;
            let mut value = HeaderValue::from_str(value.trim()).ok()?;
            value.set_sensitive(true);
            (!NOT_OWN.contains(&name.as_str())).then_some((name, value))
        });
        let (name, value) = header.ok_or(i + 1)?;
        out.insert(name, value);
    }
    Ok(out)
}

impl Site {
    /// The proxy its downloads go through; None: as Options → Proxy / Socks says.
    pub fn proxy(&self) -> Option<mdm_engine::Proxy> {
        match self.proxy {
            SiteProxy::AsSet => None,
            SiteProxy::None => Some(mdm_engine::Proxy::None),
            SiteProxy::System => Some(mdm_engine::Proxy::System),
            // One that can't be read was never let into the list (the window checks it); from a
            // file edited by hand, the download goes as the others do.
            SiteProxy::Own => mdm_engine::Proxy::read(&self.proxy_address),
        }
    }

    /// What it sets, for the list: "4 connections, User-Agent, proxy".
    pub fn summary(&self) -> String {
        let t = crate::i18n::t;
        let mut all = Vec::new();
        if self.connections > 0 {
            all.push(crate::i18n::fmt(
                // i18n: Options → Connection → the sites with settings of their own: what one sets, in a list with commas; {n} is how many connections its downloads use
                t("{n} connections"),
                &[("n", &crate::i18n::integer(u64::from(self.connections)))],
            ));
        }
        if !self.user_agent.trim().is_empty() {
            all.push("User-Agent".to_owned());
        }
        if !self.headers.trim().is_empty() {
            // i18n: Options → Connection → the sites with settings of their own: what one sets, in a list with commas: HTTP headers sent with its requests
            all.push(t("headers").to_owned());
        }
        if self.proxy != SiteProxy::AsSet {
            // i18n: Options → Connection → the sites with settings of their own: what one sets, in a list with commas: a proxy of its own, or none
            all.push(t("proxy").to_owned());
        }
        if !self.certificate.is_empty() {
            // i18n: Options → Connection → the sites with settings of their own: what one sets, in a list with commas: its server's certificate, allowed by the user
            all.push(t("certificate").to_owned());
        }
        all.join(", ")
    }
}

impl Settings {
    /// The settings of `url`'s own site: the first in the list that takes it and sets what
    /// `wants` asks for, so a server's own line and one for all of its site go together.
    fn site_with(&self, url: &url::Url, wants: impl Fn(&Site) -> bool) -> Option<&Site> {
        let host = url.host_str()?.to_ascii_lowercase();
        let mut own = self.sites.iter();
        own.find(|s| host_matches(&host, &s.site) && wants(s))
    }

    /// The number of connections `url`'s site sets for its downloads.
    pub(super) fn site_connections(&self, url: &url::Url) -> Option<u32> {
        let site = self.site_with(url, |s| s.connections > 0)?;
        Some(site.connections)
    }

    pub(super) fn site_agent(&self, url: &url::Url) -> Option<&str> {
        let site = self.site_with(url, |s| !s.user_agent.trim().is_empty())?;
        Some(site.user_agent.trim())
    }

    /// The proxy `url`'s site sets for its downloads, instead of Options' and the browser's.
    pub fn site_proxy(&self, url: &url::Url) -> Option<mdm_engine::Proxy> {
        self.site_with(url, |s| s.proxy != SiteProxy::AsSet)?
            .proxy()
    }

    /// What a download of `url` gives each site it asks: the cookies the browser handed over with
    /// it (`browser`), the person's own (Options → Sites Logins) and the sites' own headers, which
    /// go over HTTPS only when `url` does.
    pub(super) fn jar_for(
        &self,
        url: &url::Url,
        browser: &[mdm_ipc::BrowserCookie],
    ) -> Option<Arc<Jar>> {
        let cookies = self.download_cookies(browser);
        let own: Vec<SiteHeaders> = self
            .sites
            .iter()
            .filter(|s| !s.headers.trim().is_empty())
            .filter_map(|s| {
                Some(SiteHeaders {
                    site: s.site.clone(),
                    headers: read_headers(&s.headers).ok()?,
                })
            })
            .collect();
        if own.is_empty() {
            return cookies;
        }
        let jar = cookies.map_or_else(Jar::default, |j| (*j).clone());
        Some(Arc::new(jar.with_headers(own, url.scheme() == "https")))
    }

    /// The certificates allowed for sites. All of them, as a download may be led to any.
    pub(super) fn allowed_certificates(&self) -> Vec<mdm_engine::tls::allowed::Allowed> {
        let print = mdm_engine::tls::shown::fingerprint_of;
        let sites = self.sites.iter();
        sites
            .filter_map(|s| {
                Some(mdm_engine::tls::allowed::Allowed {
                    site: s.site.clone(),
                    fingerprint: print(&s.certificate)?,
                })
            })
            .collect()
    }

    /// `host`'s own settings to change, its line added when it has none.
    pub fn site_mut(&mut self, host: &str) -> &mut Site {
        let at = self
            .sites
            .iter()
            .position(|s| s.site.trim().eq_ignore_ascii_case(host));
        let at = at.unwrap_or_else(|| {
            self.sites.push(Site {
                site: host.to_owned(),
                ..Site::default()
            });
            self.sites.len() - 1
        });
        &mut self.sites[at]
    }

    /// Connection's Exceptions from before the sites' list: each becomes its site's number of
    /// connections.
    pub fn exceptions_into_sites(&mut self) {
        for (server, connections) in std::mem::take(&mut self.conn_exceptions) {
            let site = self.site_mut(server.trim());
            if site.connections == 0 {
                site.connections = connections;
            }
        }
    }

    /// The sites' numbers of connections as Connection's Exceptions too, as the list is written:
    /// a DDM from before the sites' list (2.4.5) reads only those, and saves its list without the
    /// sites. Taken back to it, a list kept them there and on the way back. Read here again, they
    /// change nothing (`exceptions_into_sites`).
    pub fn sites_as_exceptions(&mut self) {
        self.conn_exceptions = self
            .sites
            .iter()
            .filter(|s| s.connections > 0 && !s.site.trim().is_empty())
            .map(|s| (s.site.trim().to_owned(), s.connections))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(u: &str) -> url::Url {
        url::Url::parse(u).unwrap()
    }

    fn with(sites: Vec<Site>) -> Settings {
        Settings {
            sites,
            ..Settings::default()
        }
    }

    /// A site's downloads are asked with what it sets; the rest, and every other site's, go as
    /// Options says.
    #[test]
    fn a_site_is_asked_with_its_own_settings() {
        let s = with(vec![
            Site {
                site: "files.example.com".into(),
                connections: 2,
                ..Site::default()
            },
            Site {
                site: "*.example.com".into(),
                connections: 5,
                user_agent: " Own/1.0 ".into(),
                proxy: SiteProxy::None,
                ..Site::default()
            },
        ]);
        let context = mdm_ipc::Command {
            user_agent: Some("Browser/1".into()),
            proxy: Some("socks5h://127.0.0.1:1080".into()),
            ..Default::default()
        };
        // The server's own line first, and what it doesn't set from its site's.
        let o = s.download_options(&url("https://files.example.com/a.zip"), &context);
        assert_eq!((o.max_connections, o.user_agent.as_str()), (2, "Own/1.0"));
        assert!(!o.automatic_agent && o.agent_fallback.is_none());
        assert_eq!(o.proxy, mdm_engine::Proxy::None, "over the browser's too");
        let o = s.download_options(&url("https://dl.example.com/a.zip"), &context);
        assert_eq!(o.max_connections, 5);
        let o = s.download_options(&url("https://other.test/a.zip"), &context);
        assert_eq!((o.max_connections, o.user_agent.as_str()), (8, "Browser/1"));
        assert!(matches!(o.proxy, mdm_engine::Proxy::Manual { .. }));
    }

    #[test]
    fn allowed_certificates_go_with_every_download() {
        let print = mdm_engine::tls::shown::written(&[7; 32]);
        let mut s = with(vec![Site {
            site: "nas.test".into(),
            certificate: "07".into(),
            ..Site::default()
        }]);
        let allowed = |s: &Settings| {
            let o = s.download_options(&url("https://other.test/a"), &Default::default());
            o.allowed
        };
        assert!(allowed(&s).is_empty(), "no fingerprint");
        s.site_mut("nas.test").certificate = print;
        let all = allowed(&s);
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].site.as_str(), all[0].fingerprint),
            ("nas.test", [7; 32])
        );
        assert_eq!(s.sites[0].summary(), "certificate");
    }

    #[test]
    fn headers_are_read_line_by_line() {
        let read = read_headers("X-Api-Key: a:b \n\n Accept-Language:de\n").unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read["x-api-key"], "a:b");
        assert_eq!(read["accept-language"], "de");
        assert!(read_headers("").unwrap().is_empty());
        assert_eq!(read_headers("X-A: 1\nno header"), Err(2));
        assert_eq!(read_headers("bad name: 1"), Err(1));
        // Those DDM needs for itself.
        for own in ["Range: bytes=0-1", "host: x.test", "Cookie: a=b"] {
            assert_eq!(read_headers(own), Err(1), "{own}");
        }
    }

    #[test]
    fn a_proxy_is_read_as_typed() {
        let manual = |typed: &str| match mdm_engine::Proxy::read(typed) {
            Some(mdm_engine::Proxy::Manual { url, login, .. }) => Some((url, login)),
            _ => None,
        };
        assert_eq!(
            manual(" proxy.test:3128 "),
            Some(("http://proxy.test:3128".into(), None))
        );
        assert_eq!(
            manual("socks5h://me:p%40ss@127.0.0.1:1080"),
            Some((
                "socks5h://127.0.0.1:1080".into(),
                Some(("me".into(), "p@ss".into()))
            ))
        );
        for bad in ["", "ftp://proxy.test", "http://", "a b"] {
            assert_eq!(manual(bad), None, "{bad}");
        }
    }

    /// The headers go to their site alone, with the person's cookies beside them; over HTTPS
    /// only when the download began there.
    #[test]
    fn a_sites_headers_stay_with_it() {
        let s = with(vec![Site {
            site: "api.test".into(),
            headers: "X-Api-Key: secret".into(),
            ..Site::default()
        }]);
        let here = url("https://api.test/f");
        let jar = s.jar_for(&here, &[]).unwrap();
        let mut h = HeaderMap::new();
        jar.attach(&mut h, &here);
        assert_eq!(h["x-api-key"], "secret");
        for elsewhere in ["https://cdn.test/f", "http://api.test/f"] {
            let to = url(elsewhere);
            assert!(jar.changes(&here, &to), "{elsewhere}");
            let mut h = h.clone();
            jar.attach(&mut h, &to);
            assert!(!h.contains_key("x-api-key"), "{elsewhere}");
        }
        assert!(!jar.changes(&here, &url("https://api.test/g")));
        assert!(!format!("{jar:?}").contains("secret"), "never in the log");
        // A download over plain HTTP from the start: as the person set it.
        let plain = url("http://api.test/f");
        assert!(s.jar_for(&plain, &[]).unwrap().has_for(&plain));
        assert!(with(Vec::new()).jar_for(&here, &[]).is_none());
    }

    #[test]
    fn exceptions_from_before_become_sites() {
        let mut s = with(vec![Site {
            site: "a.test".into(),
            user_agent: "x".into(),
            ..Site::default()
        }]);
        s.conn_exceptions = vec![("A.test".into(), 3), ("b.test".into(), 1)];
        s.exceptions_into_sites();
        assert!(s.conn_exceptions.is_empty());
        let got: Vec<_> = s.sites.iter().map(|s| (&*s.site, s.connections)).collect();
        assert_eq!(got, [("a.test", 3), ("b.test", 1)]);
        assert_eq!(s.connections_for(&url("https://b.test/x")), 1);
        s.exceptions_into_sites();
        assert_eq!(s.sites.len(), 2, "once");
    }
}
