//! Sites Logins by cookies: the person's own sign-in to a site, given to DDM as a cookies.txt file
//! (as browser add-ons export it) and/or a pasted Cookie header. For a browser whose cookies DDM
//! can't read (Chrome, Edge and Brave lock theirs on Windows): a site they pay for still lets
//! DDM in. Only that site's cookies are kept, sealed as the passwords are (`sealed`, then the
//! system's keychain: `Settings::for_disk`), and each request gets only those that apply to its
//! address (`mdm_engine::cookies`).

use std::sync::{Arc, RwLock};

use mdm_engine::cookies::{self, Cookie, Jar};

use super::*;

/// One site's cookies.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteCookies {
    /// The site (and path), as Sites Logins writes it: `example.com`, `example.com/members`.
    pub site: String,
    /// A pasted Cookie header (`name=value; name2=value2`), for the site's host and its
    /// subdomains (`cookies::from_header`).
    #[serde(with = "sealed")]
    pub header: String,
    /// The site's cookies from a cookies.txt file, in that format (`SiteCookies::import`): each
    /// keeps its own domain, path, secure flag and expiry.
    #[serde(with = "sealed")]
    pub file: String,
}

impl std::fmt::Debug for SiteCookies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SiteCookies")
            .field("site", &self.site)
            .field("header", &!self.header.is_empty())
            .field("file", &!self.file.is_empty())
            .finish()
    }
}

/// What the Sites Logins page says of one entry's cookies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CookieSummary {
    /// Cookies still good.
    pub good: usize,
    /// Cookies whose date has passed (never sent).
    pub expired: usize,
    /// The latest a cookie of the file lasts (seconds since 1970); None: only session cookies.
    pub until: Option<u64>,
}

/// Why a cookies.txt file gave nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Not a cookies.txt file (no line reads as a cookie).
    NoCookies,
    /// Cookies, but none of the site's.
    NoneForSite,
}

/// The most a cookies.txt file may weigh (a whole browser's cookies are less).
pub const MAX_COOKIE_FILE: u64 = 4 << 20;

impl SiteCookies {
    /// The site's host, as cookies compare it.
    fn host(&self) -> String {
        cookies::site_parts(&self.site).0
    }

    /// Every cookie this entry gives: the pasted header's, for the site; the file's that belong
    /// with the site ([`cookies::related`]: its host, a parent domain, a subdomain), with their own
    /// rules. Expired ones too ([`Jar`] never sends them).
    pub fn cookies(&self) -> Vec<Cookie> {
        let host = self.host();
        if host.is_empty() {
            return Vec::new();
        }
        let mut all = cookies::from_header(&self.site, &self.header);
        all.extend(
            cookies::parse_netscape(&self.file)
                .into_iter()
                .filter(|c| cookies::related(&c.domain, &host)),
        );
        all
    }

    /// How many cookies, how many expired, and until when the file's last.
    pub fn summary(&self) -> CookieSummary {
        let now = cookies::now();
        let all = self.cookies();
        CookieSummary {
            good: all.iter().filter(|c| !c.expired(now)).count(),
            expired: all.iter().filter(|c| c.expired(now)).count(),
            until: all.iter().filter_map(|c| c.expires).max(),
        }
    }

    /// The cookies of a cookies.txt file's `text` that belong with `site` (the site field as
    /// typed), as the entry keeps them (that format, only the site's: a whole browser's export
    /// keeps none of the other sites'); and the site, which an empty field takes from the file:
    /// the domain most of its cookies are for.
    pub fn import(site: &str, text: &str) -> Result<(String, String), ImportError> {
        let all = cookies::parse_netscape(text);
        if all.is_empty() {
            return Err(ImportError::NoCookies);
        }
        let site = match site.trim() {
            "" => most_common_site(&all),
            typed => typed.to_owned(),
        };
        let host = cookies::site_parts(&site).0;
        let mine: Vec<Cookie> = all
            .into_iter()
            .filter(|c| !host.is_empty() && cookies::related(&c.domain, &host))
            .collect();
        if mine.is_empty() {
            return Err(ImportError::NoneForSite);
        }
        Ok((site, cookies::netscape(&mine)))
    }
}

/// The site most of a file's cookies are for: their domain without `www.`.
fn most_common_site(all: &[Cookie]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for c in all {
        let d = c
            .domain
            .strip_prefix("www.")
            .unwrap_or(&c.domain)
            .to_owned();
        match counts.iter_mut().find(|(s, _)| *s == d) {
            Some((_, n)) => *n += 1,
            None => counts.push((d, 1)),
        }
    }
    // The first of the most frequent (`max_by_key` would take the last).
    let best = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    counts
        .into_iter()
        .find(|(_, n)| *n == best)
        .map(|(s, _)| s)
        .unwrap_or_default()
}

/// The entries a jar was made from, and the jar (None: they hold no cookie).
type KeptJar = (Vec<SiteCookies>, Option<Arc<Jar>>);

/// The jar made from the entries last asked for, kept while they stay the same: the window
/// asks every frame (`share_site_cookies`), a download as it starts.
static JAR: RwLock<Option<KeptJar>> = RwLock::new(None);

impl Settings {
    /// Every site's cookies as one jar for the engine and the helpers; None when there are none.
    pub fn cookie_jar(&self) -> Option<Arc<Jar>> {
        if let Some((kept, jar)) = JAR.read().unwrap_or_else(|e| e.into_inner()).as_ref()
            && *kept == self.site_cookies
        {
            return jar.clone();
        }
        let all: Vec<Cookie> = self
            .site_cookies
            .iter()
            .flat_map(SiteCookies::cookies)
            .collect();
        let jar = (!all.is_empty()).then(|| Arc::new(Jar::new(all)));
        *JAR.write().unwrap_or_else(|e| e.into_inner()) =
            Some((self.site_cookies.clone(), jar.clone()));
        jar
    }

    /// The cookies a download's requests take theirs from: those the browser handed over with it
    /// (`mdm_ipc::Command::cookie_jar`: a link may go by a sign-in's site to a file server, and
    /// each wants its own), then the person's own. The browser's are never saved.
    pub fn download_cookies(&self, browser: &[mdm_ipc::BrowserCookie]) -> Option<Arc<Jar>> {
        let own = self.cookie_jar();
        let mut all: Vec<Cookie> = browser.iter().filter_map(browser_cookie).collect();
        if all.is_empty() {
            return own;
        }
        // The same cookie in both: the browser's, which is the newer.
        let key = |c: &Cookie| (c.domain.clone(), c.path.clone(), c.name.clone());
        let given: std::collections::HashSet<_> = all.iter().map(key).collect();
        let mine = self.site_cookies.iter().flat_map(SiteCookies::cookies);
        all.extend(mine.filter(|c| !given.contains(&key(c))));
        Some(Arc::new(Jar::new(all)))
    }
}

/// A cookie as the browser keeps it, for the engine's jar; None when no request can carry it.
fn browser_cookie(c: &mdm_ipc::BrowserCookie) -> Option<Cookie> {
    Cookie {
        domain: c.domain.trim_matches('.').to_ascii_lowercase(),
        subdomains: !c.host_only,
        path: if c.path.starts_with('/') {
            &c.path
        } else {
            "/"
        }
        .to_owned(),
        secure: c.secure,
        // None: until the browser closes.
        expires: c
            .expires
            .filter(|e| e.is_finite() && *e >= 1.0)
            .map(|e| e as u64),
        name: c.name.clone(),
        value: c.value.clone(),
    }
    .checked()
}

/// Keep the helpers (videos from pages, galleries) on the person's own cookies (cheap when they
/// didn't change).
pub fn share_site_cookies(s: &Settings) {
    mdm_tools::proc::set_site_cookies(s.cookie_jar());
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# Netscape HTTP Cookie File\n\
        .example.com\tTRUE\t/\tTRUE\t4102444800\tsid\tabc\n\
        #HttpOnly_www.example.com\tFALSE\t/\tTRUE\t0\tauth\txyz\n\
        .example.com\tTRUE\t/\tFALSE\t1000\told\tgone\n\
        .tracker.test\tTRUE\t/\tFALSE\t0\tt\t1\n";

    fn url(s: &str) -> url::Url {
        url::Url::parse(s).unwrap()
    }

    #[test]
    fn an_import_keeps_only_the_sites_cookies() {
        let (site, kept) = SiteCookies::import("", FILE).unwrap();
        assert_eq!(site, "example.com", "taken from the file");
        assert!(
            !kept.contains("tracker"),
            "another site's cookie isn't kept"
        );
        let (site, kept) = SiteCookies::import("www.example.com/x", FILE).unwrap();
        assert_eq!(site, "www.example.com/x");
        assert!(kept.contains("sid") && kept.contains("auth"));
        assert_eq!(
            SiteCookies::import("example.org", FILE),
            Err(ImportError::NoneForSite)
        );
        assert_eq!(
            SiteCookies::import("", "just some text"),
            Err(ImportError::NoCookies)
        );
    }

    /// A link that goes by a sign-in to a file server: each site on the way gets its own cookies,
    /// the browser's handed over with the download before the person's own for the same name.
    #[test]
    fn a_download_takes_the_browsers_cookies_for_every_site_on_its_way() {
        let cookie = |name: &str, value: &str, domain: &str| mdm_ipc::BrowserCookie {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            host_only: !domain.starts_with('.'),
            path: "/".into(),
            ..Default::default()
        };
        let context = mdm_ipc::Command {
            cookie_jar: vec![
                cookie("sid", "fresh", ".example.com"),
                cookie("ticket", "t1", "files.test"),
                // What no request can carry is left out, and spoils nothing.
                cookie("bad", "a;b\r\nX: y", "files.test"),
                cookie("", "x", "files.test"),
            ],
            ..Default::default()
        };
        let s = Settings {
            site_cookies: vec![SiteCookies {
                site: "example.com".into(),
                file: FILE.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let link = url("https://www.example.com/get");
        let jar = s.download_options(&link, &context).cookies.unwrap();
        let sent = |u: &str| jar.header_for(&url(u)).unwrap_or_default();
        assert_eq!(sent("https://files.test/1.zip"), "ticket=t1");
        assert_eq!(sent("https://sub.files.test/1.zip"), "", "that host's only");
        assert_eq!(sent("https://login.example.com/"), "sid=fresh");
        assert_eq!(sent("https://www.example.com/get"), "sid=fresh; auth=xyz");
        // None handed over: the person's own, as before.
        let own = s.download_options(&link, &Default::default()).cookies;
        assert_eq!(own, s.cookie_jar());
    }

    #[test]
    fn a_summary_says_how_many_and_until_when() {
        let e = SiteCookies {
            site: "example.com".into(),
            header: "a=1; b=2".into(),
            file: SiteCookies::import("example.com", FILE).unwrap().1,
        };
        assert_eq!(
            e.summary(),
            CookieSummary {
                good: 4,
                expired: 1,
                until: Some(4_102_444_800)
            }
        );
        assert_eq!(SiteCookies::default().summary(), CookieSummary::default());
    }

    #[test]
    fn the_jar_sends_each_sites_cookies_to_it_only() {
        let s = Settings {
            site_cookies: vec![
                SiteCookies {
                    site: "example.com".into(),
                    file: FILE.into(),
                    ..Default::default()
                },
                SiteCookies {
                    site: "news.test/members".into(),
                    header: "paid=1".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let jar = s.cookie_jar().unwrap();
        assert_eq!(
            jar.header_for(&url("https://dl.example.com/f.zip"))
                .as_deref(),
            Some("sid=abc")
        );
        assert_eq!(
            jar.header_for(&url("https://news.test/members/a.pdf"))
                .as_deref(),
            Some("paid=1")
        );
        // Kept from the file but not the site's (a hand-edited list): never sent.
        assert_eq!(jar.header_for(&url("https://tracker.test/")), None);
        assert_eq!(jar.header_for(&url("https://news.test/free/a.pdf")), None);
        // The engine gets it with every download's options.
        let opts = s.download_options(&url("https://dl.example.com/f.zip"), &Default::default());
        assert!(opts.cookies.is_some_and(|j| Arc::ptr_eq(&j, &jar)));
        assert!(Settings::default().cookie_jar().is_none());
    }

    #[test]
    fn cookies_are_sealed_on_disk_and_read_back() {
        let s = Settings {
            site_cookies: vec![SiteCookies {
                site: "example.com".into(),
                header: "sid=s3cret-header".into(),
                file: ".example.com\tTRUE\t/\tTRUE\t0\tf\ts3cret-file\n".into(),
            }],
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        if cfg!(windows) {
            assert!(!json.contains("s3cret") && json.contains("dpapi:"));
        }
        assert!(!format!("{:?}", s.site_cookies).contains("s3cret"));
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.site_cookies, s.site_cookies);
        // A list from before has none.
        let old: Settings = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(old.site_cookies.is_empty());
    }
}
