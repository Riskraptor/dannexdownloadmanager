//! The short links phones' share buttons hand out for a post (`facebook.com/share/p/…`,
//! `reddit.com/r/…/s/…`, `pin.it/…`, `vm.tiktok.com/…`): followed to the post they lead to,
//! which the helpers read (gallery-dl knows none of them; yt-dlp not all).

use super::*;

/// The longest a share link's page is read for the post's own address, when it doesn't redirect.
const PAGE_MAX: usize = 1024 * 1024;

/// Whether `url` is a share button's short link to a post, not the post's own address.
pub fn is_share_link(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = u.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    let host = ["www.", "m.", "web.", "old."]
        .iter()
        .find_map(|p| host.strip_prefix(p))
        .unwrap_or(&host)
        .to_owned();
    let segs: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    match host.as_str() {
        "facebook.com" => segs.first() == Some(&"share"),
        "fb.watch" | "pin.it" | "vm.tiktok.com" | "vt.tiktok.com" | "t.co" | "redd.it" => {
            segs.len() == 1
        }
        "tiktok.com" => matches!(segs.as_slice(), ["t", _]),
        "reddit.com" => matches!(segs.as_slice(), ["r", _, "s", _]),
        _ => false,
    }
}

/// Where share link `url` leads: its redirects followed (as a browser asks: the browser's
/// User-Agent), else the post's own address its page names (`og:url`, `canonical`). None when
/// it can't be told (offline, a sign-in page): the helpers are given the link as it is.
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
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(Duration::from_secs(15))
            .build()
            .ok()?;
        let mut resp = client
            .get(&url)
            .header(reqwest::header::USER_AGENT, agent)
            .header(reqwest::header::ACCEPT, "text/html,*/*")
            .send()
            .await
            .ok()?;
        let landed = resp.url().to_string();
        if !is_share_link(&landed) && !signs_in(&landed) && landed != url {
            return Some(landed);
        }
        let mut body = Vec::new();
        while let Ok(Some(chunk)) = resp.chunk().await {
            body.extend_from_slice(&chunk);
            if body.len() >= PAGE_MAX {
                break;
            }
        }
        named_in(&String::from_utf8_lossy(&body)).filter(|u| !is_share_link(u) && !signs_in(u))
    })
}

/// A desktop browser's User-Agent, for a share link asked without the browser's own.
const BROWSER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                             (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// A sign-in page an address landed on (no post to read there).
fn signs_in(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("/login") || u.contains("/accounts/login") || u.contains("checkpoint")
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
