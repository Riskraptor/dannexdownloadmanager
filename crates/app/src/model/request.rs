//! What the person changed in a download's own request (File Properties → Request...): a
//! User-Agent and headers of its own. Its referrer, cookies and login stay where the browser's
//! are (`Item::context`, `Item::login`), its other addresses in `Item::mirrors`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mdm_engine::cookies::{Jar, SiteHeaders};

/// Empty: as every other download's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnRequest {
    pub user_agent: String,
    /// One on a line, `Name: value`. In memory only, as a login and the cookies: they can hold
    /// a key.
    #[serde(skip)]
    pub headers: String,
}

impl OwnRequest {
    pub fn plain(&self) -> bool {
        self.user_agent.is_empty() && self.headers.is_empty()
    }

    /// Nothing of it is written with the list.
    pub fn unsaved(&self) -> bool {
        self.user_agent.is_empty()
    }

    /// Put into the options of a download of `url`: over its site's own and the browser's. The
    /// headers go to its own server alone.
    pub fn apply(&self, url: &url::Url, opts: &mut mdm_engine::Options) {
        if !self.user_agent.is_empty() {
            opts.user_agent.clone_from(&self.user_agent);
            opts.automatic_agent = false;
            opts.agent_fallback = None;
        }
        let headers = crate::settings::read_headers(&self.headers).unwrap_or_default();
        if let Some(host) = url.host_str().filter(|_| !headers.is_empty()) {
            let own = SiteHeaders {
                site: host.to_owned(),
                headers,
            };
            let jar = opts.cookies.take();
            let jar = jar.map_or_else(Jar::default, |j| (*j).clone());
            let jar = jar.with_headers(vec![own], url.scheme() == "https");
            opts.cookies = Some(Arc::new(jar));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_downloads_own_request_wins() {
        let url = url::Url::parse("https://files.test/a.zip").unwrap();
        let mut s = crate::settings::Settings::default();
        let site = s.site_mut("files.test");
        site.user_agent = "Site/1".into();
        site.headers = "X-Key: site\nX-Site: 1".into();
        let mut o = s.download_options(&url, &Default::default());
        let own = OwnRequest {
            user_agent: "Own/1".into(),
            headers: "X-Key: own".into(),
        };
        own.apply(&url, &mut o);
        assert_eq!(o.user_agent, "Own/1");
        let mut h = reqwest::header::HeaderMap::new();
        o.cookies.as_ref().unwrap().attach(&mut h, &url);
        assert_eq!(
            (&h["x-key"], &h["x-site"]),
            (&"own".parse().unwrap(), &"1".parse().unwrap())
        );
        // Nothing of its own: nothing changes.
        let mut o = s.download_options(&url, &Default::default());
        OwnRequest::default().apply(&url, &mut o);
        assert_eq!(o.user_agent, "Site/1");
        // The headers stay out of the list on disk.
        let saved = serde_json::to_string(&own).unwrap();
        assert!(
            saved.contains("Own/1") && !saved.contains("X-Key"),
            "{saved}"
        );
    }
}
