//! The short links phones' share buttons hand out for a post (`facebook.com/share/p/…`,
//! `instagram.com/share/…`, `reddit.com/r/…/s/…`, `pin.it/…`, `vm.tiktok.com/…`): followed to
//! the post they lead to, which the helpers read (gallery-dl knows none of them; yt-dlp not all).
//!
//! Each redirect is taken one at a time and the first address that is no share link is the
//! post's: the post's own page is never asked for here (a site may answer it with its sign-in
//! page, and the helpers read it anyway). Asked as a browser asks for a page it navigates to:
//! Facebook answers a browser's User-Agent without a navigation's headers with `400 Bad
//! Request`, and a share link asked that way led nowhere.

use super::*;

/// The longest a share link's page is read for the post's own address, when it doesn't redirect.
const PAGE_MAX: usize = 1024 * 1024;

/// The most redirects followed from a share link to its post.
const HOPS: usize = 8;

/// How long a share link may take to say where it leads (all its redirects).
pub const EXPAND_TIMEOUT: Duration = Duration::from_secs(8);

/// Whether `url` is a share button's short link to a post, not the post's own address.
pub fn is_share_link(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = u.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    let host = ["www.", "m.", "web.", "old.", "mobile."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(&host)
        .to_owned();
    let segs: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    match host.as_str() {
        "facebook.com" => segs.first() == Some(&"share") && segs.len() >= 2,
        "instagram.com" => segs.first() == Some(&"share") && segs.len() >= 2,
        "fb.watch" | "fb.me" | "pin.it" | "vm.tiktok.com" | "vt.tiktok.com" | "t.co"
        | "redd.it" => segs.len() == 1,
        "tiktok.com" => matches!(segs.as_slice(), ["t", _]),
        "reddit.com" => matches!(segs.as_slice(), ["r", _, "s", _]),
        _ => false,
    }
}

/// Where share link `url` leads: its redirects followed one by one (as a browser navigating to
/// it asks: the browser's User-Agent and a navigation's headers; else as a plain program asks),
/// else the post's own address its page names (`og:url`, `canonical`); the share's tracking
/// left out of it ([`tidy`]). None when it can't be told (offline, a sign-in page, a site that
/// turns both away): the helpers are given the link as it is.
pub fn expand(url: &str, user_agent: Option<&str>) -> Option<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let route = proc::route();
    let agent = user_agent
        .filter(|a| !a.trim().is_empty())
        .unwrap_or(BROWSER_AGENT)
        .to_owned();
    let url = url.to_owned();
    rt.block_on(async move {
        let client = mdm_engine::net::client_builder(&Default::default(), &route, &url)
            .ok()?
            .redirect(reqwest::redirect::Policy::none())
            .timeout(EXPAND_TIMEOUT)
            .build()
            .ok()?;
        let asked = tokio::time::timeout(EXPAND_TIMEOUT, async {
            match follow(&client, &url, &agent, true).await {
                Some(to) => Some(to),
                None => follow(&client, &url, PLAIN_AGENT, false).await,
            }
        });
        asked.await.ok().flatten().map(|to| tidy(&to))
    })
}

/// [`expand`] with one way of asking: `agent`, with a navigation's headers when `navigates`.
async fn follow(
    client: &reqwest::Client,
    url: &str,
    agent: &str,
    navigates: bool,
) -> Option<String> {
    let mut at = url::Url::parse(url).ok()?;
    for _ in 0..HOPS {
        let mut req = client
            .get(at.as_str())
            .header(reqwest::header::USER_AGENT, agent)
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9");
        if navigates {
            req = req
                .header("Sec-Fetch-Mode", "navigate")
                .header("Sec-Fetch-Dest", "document")
                .header("Sec-Fetch-Site", "none")
                .header("Sec-Fetch-User", "?1")
                .header("Upgrade-Insecure-Requests", "1");
        }
        let mut resp = req.send().await.ok()?;
        if resp.status().is_redirection() {
            let to = resp
                .headers()
                .get(reqwest::header::LOCATION)?
                .to_str()
                .ok()?;
            let next = at.join(to).ok()?;
            if leads_nowhere(&next) {
                return None;
            }
            if !is_share_link(next.as_str()) {
                return Some(next.to_string());
            }
            at = next;
            continue;
        }
        if !resp.status().is_success() {
            return None;
        }
        let mut body = Vec::new();
        while let Ok(Some(chunk)) = resp.chunk().await {
            body.extend_from_slice(&chunk);
            if body.len() >= PAGE_MAX {
                break;
            }
        }
        return named_in(&String::from_utf8_lossy(&body))
            .filter(|u| !is_share_link(u))
            .filter(|u| url::Url::parse(u).is_ok_and(|u| !leads_nowhere(&u)));
    }
    None
}

/// A desktop browser's User-Agent, for a share link asked without the browser's own.
const BROWSER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// A plain program's User-Agent: what a share link is asked with when a browser's way led
/// nowhere (the site sends a program the redirect alone).
const PLAIN_AGENT: &str = "curl/8.9.1";

/// An address a share link led to that is no post: a sign-in page, a site's "unsupported
/// browser" page, its home page.
fn leads_nowhere(to: &url::Url) -> bool {
    let u = to.as_str().to_ascii_lowercase();
    u.contains("/login")
        || u.contains("/accounts/login")
        || u.contains("checkpoint")
        || u.contains("unsupportedbrowser")
        || to.path().trim_matches('/').is_empty()
}

/// The query keys a share adds to the post's address for its own counting.
const TRACKING: [&str; 16] = [
    "rdid",
    "share_url",
    "mibextid",
    "fbclid",
    "igsh",
    "igshid",
    "sfnsn",
    "wtsid",
    "ref_src",
    "ref_url",
    "_rdr",
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
];

/// `url` without the share's tracking in its query ([`TRACKING`]): the post's own address.
pub fn tidy(url: &str) -> String {
    let Ok(mut u) = url::Url::parse(url) else {
        return url.to_owned();
    };
    if u.query().is_none() {
        return url.to_owned();
    }
    let kept: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| !TRACKING.contains(&k.as_ref()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(kept);
    }
    u.to_string()
}

/// The post's own address a page names: its `og:url`, else its `<link rel="canonical">`.
pub(super) fn named_in(html: &str) -> Option<String> {
    for key in ["og:url", "canonical"] {
        let mut from = 0;
        while let Some(at) = html[from..].find(key) {
            let start = from + at;
            from = start + key.len();
            // The tag around it.
            let open = html[..start].rfind('<')?;
            let close = start + html[start..].find('>').unwrap_or(0);
            let tag = &html[open..=close.min(html.len() - 1)];
            let attr = if key == "og:url" { "content=" } else { "href=" };
            let Some(v) = tag.find(attr).map(|i| &tag[i + attr.len()..]) else {
                continue;
            };
            let quote = v.chars().next()?;
            if quote != '"' && quote != '\'' {
                continue;
            }
            let value = v[1..].split(quote).next()?.replace("&amp;", "&");
            if value.starts_with("https://") || value.starts_with("http://") {
                return Some(value);
            }
        }
    }
    None
}
