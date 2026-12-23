//! Refresh download address by itself, before anyone is asked to click: the page the download
//! came from is fetched (with its cookies when it is the download's own site), and its links to
//! a file of the same name are looked at (`probe`), the first whose server confirms the same
//! size taken. An address of such a file that stands in the page's scripts counts as a link too. A
//! page that puts its link together only when it runs, or gives it for a button, has none: then
//! the person is asked.

use std::time::Duration;

use reqwest::header::{self, HeaderMap, HeaderValue};
use url::Url;

use super::{Known, Probed, matching};

/// How long fetching the page may take, and how much of it is read.
const FETCH: Duration = Duration::from_secs(20);
const PAGE_MAX: usize = 4 * 1024 * 1024;
/// The page's links looked at, at most (each costs a request).
const LOOKS: usize = 6;
/// The addresses read in the page's scripts, at most, and how long one may be.
const WRITTEN: usize = 5000;
const ADDRESS_MAX: usize = 4096;

/// `download` asked again with `headers` (the browser's cookies for it now): what its server
/// says, when it is still `wait`'s file. A link that stopped answering only because its session
/// ran out (a sign-in's cookies expired mid-download) goes on with the browser's fresh ones.
pub async fn same_link(
    download: Url,
    wait: Known,
    headers: HeaderMap,
    opts: mdm_engine::Options,
) -> Option<Probed> {
    let found = super::probe(download, headers, opts).await.ok()?;
    let seen = found.seen(None);
    let one = std::slice::from_ref(&wait);
    matches!(matching::verdict(one, &seen, None), super::Verdict::Take(_)).then_some(found)
}

/// Look on `page` for a new link to `wait`'s file. `download` is its address now (the cookies
/// in `headers` are its site's: sent to the page only on the same site, as a browser would);
/// `opts` its request's. The new link and what its look found, or None.
pub async fn look_on_page(
    page: Url,
    download: Url,
    wait: Known,
    headers: HeaderMap,
    opts: mdm_engine::Options,
) -> Option<(Url, Probed)> {
    let (page, html) = fetch_page(&page, &download, &headers, &opts).await?;
    let candidates = links_to(&html, &page, &download, &wait.name);
    tracing::info!(
        "refresh: {} link(s) to a file named so on {}",
        candidates.len(),
        page.host_str().unwrap_or("?")
    );
    for link in candidates.into_iter().take(LOOKS) {
        let mut asked = headers.clone();
        // The page is the referrer now; the download's cookies and login go only to its own
        // site, never to a link on another.
        if !same_site(&link, &download) {
            asked.remove(header::COOKIE);
            asked.remove(header::AUTHORIZATION);
        }
        if let Ok(r) = HeaderValue::from_str(page.as_str()) {
            asked.insert(header::REFERER, r);
        }
        match super::probe(link.clone(), asked, opts.clone()).await {
            Ok(found) => {
                let seen = found.seen(None);
                let one = std::slice::from_ref(&wait);
                if matches!(matching::verdict(one, &seen, None), super::Verdict::Take(_)) {
                    return Some((link, found));
                }
                tracing::info!(
                    "refresh: a link on the page is another file ({:?}, {:?} bytes)",
                    seen.name,
                    seen.size
                );
            }
            Err(e) => tracing::info!("refresh: a link on the page: {e}"),
        }
    }
    None
}

/// The page's HTML, fetched as the browser would (its cookies only on the download's site), and
/// where its redirects ended. None when there is none to read (the log says why).
pub async fn fetch_page(
    page: &Url,
    download: &Url,
    headers: &HeaderMap,
    opts: &mdm_engine::Options,
) -> Option<(Url, String)> {
    let client = mdm_engine::http_client(opts, page).ok()?;
    let mut asked = HeaderMap::new();
    if same_site(page, download)
        && let Some(c) = headers.get(header::COOKIE)
    {
        asked.insert(header::COOKIE, c.clone());
    }
    // The person's own cookies for the page's site (Options -> Sites Logins).
    if let Some(jar) = &opts.cookies {
        jar.attach(&mut asked, page);
    }
    if let Ok(agent) = HeaderValue::from_str(&opts.user_agent) {
        asked.insert(header::USER_AGENT, agent);
    }
    asked.insert(
        header::ACCEPT,
        HeaderValue::from_static("text/html,application/xhtml+xml,*/*;q=0.8"),
    );
    let resp = match client
        .get(page.clone())
        .headers(asked)
        .timeout(FETCH)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::info!("refresh: the page answered {}", r.status());
            return None;
        }
        Err(e) => {
            tracing::info!("refresh: the page: {e}");
            return None;
        }
    };
    let html = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|t| t.contains("html") || t.starts_with("text/"));
    if !html {
        return None;
    }
    let at = resp.url().clone();
    let mut body = Vec::new();
    let mut resp = resp;
    while let Ok(Some(chunk)) = resp.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() >= PAGE_MAX {
            break;
        }
    }
    Some((at, String::from_utf8_lossy(&body).into_owned()))
}

/// The addresses written out whole in `html`, its scripts' too, as they stand between quotes
/// (`\/` and `\u0026`, as scripts write `/` and `&`, read).
fn written_out(html: &str) -> impl Iterator<Item = Url> {
    html.match_indices("http")
        .take(WRITTEN)
        .filter_map(|(at, _)| {
            let rest = &html[at..];
            let end = rest
                .char_indices()
                .take(ADDRESS_MAX)
                .find(|(_, c)| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>'))?;
            let said = rest[..end.0]
                .replace("\\/", "/")
                .replace("\\u0026", "&")
                .replace("&amp;", "&");
            (said.starts_with("http://") || said.starts_with("https://"))
                .then(|| Url::parse(said.trim_end_matches('\\')).ok())
                .flatten()
        })
}

/// The links of `html` (the page at `page`) that may be a new link to the file `name`: those
/// whose address names a file of that name first (the page's links, then its scripts'
/// addresses: `written_out`), then those that name no file at all (a
/// script's, `get.php?id=…`: their server tells the name) on the download's site or the page's;
/// never the old address itself, each once.
pub(super) fn links_to(html: &str, page: &Url, download: &Url, name: &str) -> Vec<Url> {
    let found = mdm_sitegrab::extract::html_links(html);
    let base = found
        .base
        .as_deref()
        .and_then(|b| page.join(b).ok())
        .unwrap_or_else(|| page.clone());
    let mut named = Vec::new();
    let mut nameless = Vec::new();
    for link in &found.links {
        let Some(url) = mdm_sitegrab::extract::resolve(&base, &link.href) else {
            continue;
        };
        if url == *download || url == *page || named.contains(&url) || nameless.contains(&url) {
            continue;
        }
        let own = mdm_engine::naming::file_name(None, &url);
        if matching::same_name(&own, name) {
            named.push(url);
        } else if !matching::names_a_file(&own)
            && (same_site(&url, download) || same_site(&url, page))
            && url.query().is_some()
        {
            nameless.push(url);
        }
    }
    for url in written_out(html) {
        let own = mdm_engine::naming::file_name(None, &url);
        if url != *download
            && url != *page
            && matching::names_a_file(&own)
            && matching::same_name(&own, name)
            && !named.contains(&url)
        {
            named.push(url);
        }
    }
    named.extend(nameless);
    named
}

/// Whether two addresses are on the same host (and the second doesn't go from HTTPS to HTTP):
/// where a download's cookies and login may go.
pub fn same_site(a: &Url, b: &Url) -> bool {
    a.host_str().is_some()
        && a.host_str().map(str::to_ascii_lowercase) == b.host_str().map(str::to_ascii_lowercase)
        && !(b.scheme() == "https" && a.scheme() != "https")
}
