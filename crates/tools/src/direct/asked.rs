//! How the browser asked for a stream: its page as the Referer, the page's origin as the
//! Origin, its User-Agent, and its cookies, each request given those the browser would give it.

use super::*;

/// The browser's request context for a stream, as DDM's requests carry it (the manifest, its
/// playlists, the pieces, the keys). The cookies stay in memory, never written anywhere.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Asked {
    /// The page that played it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// The Cookie header the browser sent for the stream's own address.
    #[serde(skip)]
    pub cookies: Option<String>,
    /// The browser's cookies for the stream's site, each with its domain and path.
    #[serde(skip)]
    pub jar: Vec<mdm_ipc::BrowserCookie>,
    /// What the player's own request for the stream carried besides (a site's token header,
    /// an Authorization), and the origin of the address it was sent to (`sent_to`): repeated to
    /// that origin only, in memory only.
    #[serde(skip)]
    pub sent: Vec<mdm_ipc::BrowserHeader>,
    #[serde(skip)]
    pub sent_to: Option<String>,
}

impl Asked {
    /// From what the browser's button sent.
    pub fn of(b: &crate::proc::FromBrowser) -> Asked {
        let given = |s: &Option<String>| {
            s.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        // The headers go only where they were sent: none without that address.
        let sent_to = b
            .headers_for
            .as_deref()
            .and_then(|u| Url::parse(u).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.origin().ascii_serialization());
        Asked {
            referer: given(&b.referer).filter(|r| Url::parse(r).is_ok()),
            user_agent: given(&b.user_agent),
            cookies: given(&b.cookies),
            jar: b.jar.clone(),
            sent: if sent_to.is_some() {
                mdm_ipc::BrowserHeader::kept(b.headers.clone())
            } else {
                Vec::new()
            },
            sent_to,
        }
    }

    /// The browser's cookies for each host a stream's requests go to (its jar), and what its
    /// request for the stream carried besides, for that address's origin; none when it gave only
    /// the cookie header for the stream's own address.
    pub fn browser(&self) -> Option<crate::pieces::Browser> {
        (!self.jar.is_empty() || !self.sent.is_empty()).then(|| crate::pieces::Browser {
            jar: self.jar.clone(),
            sent: self.sent.clone(),
            sent_to: self.sent_to.clone(),
        })
    }

    /// What the player's request for the stream carried besides, if `url` is on the origin it
    /// was sent to.
    pub fn sent_for(&self, url: &Url) -> &[mdm_ipc::BrowserHeader] {
        match &self.sent_to {
            Some(o) if *o == url.origin().ascii_serialization() => &self.sent,
            _ => &[],
        }
    }

    /// [`Asked::headers`] and, to the origin the player's request for the stream went to, what
    /// it carried besides ([`Asked::sent`], over a header of the same name): DDM's reading of
    /// its manifest and playlists. Never written anywhere.
    pub fn request_headers(&self, url: &Url, own: &Url) -> Vec<(String, String)> {
        let mut out = self.headers(url, own);
        for h in self.sent_for(url) {
            out.retain(|(k, _)| !k.eq_ignore_ascii_case(&h.name));
            out.push((h.name.clone(), h.value.clone()));
        }
        out
    }

    /// The page's origin (`https://site.example`), which a player's request for another site's
    /// file carries.
    pub fn origin(&self) -> Option<String> {
        let page = Url::parse(self.referer.as_deref()?).ok()?;
        matches!(page.scheme(), "http" | "https").then(|| page.origin().ascii_serialization())
    }

    /// The headers for a request to `url`, as the stream's player sends them: the Referer, the
    /// page's Origin, the User-Agent, and the cookies the
    /// browser keeps for `url` (from its jar; else the header it sent, for the stream's own
    /// address `own` alone).
    pub fn headers(&self, url: &Url, own: &Url) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(r) = &self.referer {
            out.push(("Referer".to_owned(), r.clone()));
        }
        // A player's fetch carries its page's origin (DDM's requests for a stream's pieces on
        // another host as much as its playlists').
        if let Some(o) = self.origin() {
            out.push(("Origin".to_owned(), o));
        }
        if let Some(ua) = &self.user_agent {
            out.push(("User-Agent".to_owned(), ua.clone()));
        }
        let jar = cookies_for(&self.jar, url);
        let cookie = if !self.jar.is_empty() {
            jar
        } else {
            self.cookies.clone().filter(|_| same_origin(url, own))
        };
        if let Some(c) = cookie {
            out.push(("Cookie".to_owned(), c));
        }
        out
    }
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.origin() == b.origin()
}

/// The Cookie header the browser would send to `url` from `jar`: each cookie whose domain takes
/// the host (a host-only one that host alone), whose path is a prefix of the address's, secure
/// ones over HTTPS only, unexpired. None when there is none.
pub fn cookies_for(jar: &[mdm_ipc::BrowserCookie], url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let path = url.path();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let pairs: Vec<String> = jar
        .iter()
        .filter(|c| {
            let domain = c.domain.trim_start_matches('.').to_ascii_lowercase();
            let host_ok = if c.host_only {
                host == domain
            } else {
                host == domain || host.ends_with(&format!(".{domain}"))
            };
            let p = if c.path.is_empty() {
                "/"
            } else {
                c.path.as_str()
            };
            let path_ok = path == p
                || (path.starts_with(p) && (p.ends_with('/') || path[p.len()..].starts_with('/')));
            host_ok
                && path_ok
                && (!c.secure || url.scheme() == "https")
                && c.expires.is_none_or(|e| e > now)
        })
        .map(|c| format!("{}={}", c.name, c.value))
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}
