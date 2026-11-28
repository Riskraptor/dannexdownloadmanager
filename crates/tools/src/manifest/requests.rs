//! The two requests that read a stream (the master playlist, then its first playlist), as the
//! browser asked, within their time and size, each redirect followed by hand.

use super::*;

/// Read the stream at `url` as yt-dlp would list it, asked as the browser asked for it (`from`:
/// its page as the Referer, its User-Agent, its Cookie header) through `opts` (Options' proxy,
/// DNS and network adapter, as DDM's own requests). None whenever the stream isn't one this
/// reads exactly as yt-dlp does, or anything goes wrong: within [`BUDGET`] for both requests.
pub async fn fetch(url: &str, from: &FromBrowser, opts: &mdm_engine::Options) -> Option<Video> {
    fetch_within(url, from, opts, BUDGET).await
}

pub(super) async fn fetch_within(
    url: &str,
    from: &FromBrowser,
    opts: &mdm_engine::Options,
    budget: Duration,
) -> Option<Video> {
    tokio::time::timeout(budget, read(url, from, opts))
        .await
        .ok()
        .flatten()
}

async fn read(url: &str, from: &FromBrowser, opts: &mdm_engine::Options) -> Option<Video> {
    // An address yt-dlp and DDM can only read alike: a playlist's on the web, as written.
    let start = Url::parse(url).ok()?;
    if !matches!(start.scheme(), "http" | "https")
        || start.as_str() != url
        || !plain_address(url)
        || !start.path().ends_with(".m3u8")
    {
        return None;
    }
    let mut opts = opts.clone();
    if let Some(agent) = from.user_agent.as_deref().filter(|a| !a.trim().is_empty()) {
        opts.user_agent = agent.to_owned();
    }
    let mut hops = Hops {
        origin: origin(&start),
        credentials: true,
        from,
        opts: &opts,
    };
    let (at, text) = hops.get(start).await?;
    let master = Master::parse(&text, &at)?;
    let (_, text) = hops.get(master.first().clone()).await?;
    master.video(&text)
}

/// The requests for one stream, each redirect followed by hand.
struct Hops<'a> {
    /// The stream's scheme, host and port.
    origin: (String, Option<String>, Option<u16>),
    /// The browser's cookie and referrer still go: every hop so far was to the stream's origin.
    /// Once one wasn't, never again, for this request or the next.
    credentials: bool,
    from: &'a FromBrowser,
    opts: &'a mdm_engine::Options,
}

impl Hops<'_> {
    /// `url`'s text and the address it came from, after at most [`MAX_REDIRECTS`] redirects.
    async fn get(&mut self, mut url: Url) -> Option<(Url, String)> {
        use reqwest::header::{CONTENT_TYPE, COOKIE, LOCATION, REFERER};
        let given = |s: &Option<String>| {
            s.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        for _ in 0..=MAX_REDIRECTS {
            if !matches!(url.scheme(), "http" | "https") {
                return None;
            }
            if origin(&url) != self.origin {
                self.credentials = false;
            }
            // A client for this hop's server: its proxy and network adapter are this server's.
            let client = mdm_engine::hop_client(self.opts, &url).ok()?;
            let mut req = client.get(url.clone());
            if self.credentials {
                // The Cookie header the browser sent for this address: never a cookie jar
                // (a whole site's cookies) made into one.
                if let Some(c) = given(&self.from.cookies) {
                    req = req.header(COOKIE, c);
                }
                if let Some(r) = given(&self.from.referer) {
                    req = req.header(REFERER, r);
                }
            }
            let mut resp = req.send().await.ok()?;
            match resp.status().as_u16() {
                301 | 302 | 303 | 307 | 308 => {
                    let to = resp.headers().get(LOCATION)?.to_str().ok()?;
                    url = address_in(&url, to)?;
                }
                200 => {
                    // UTF-8, as yt-dlp reads a playlist without another charset.
                    if let Some(t) = resp.headers().get(CONTENT_TYPE) {
                        let t = t.to_str().ok()?.to_ascii_lowercase();
                        if let Some((_, charset)) = t.split_once("charset=")
                            && !matches!(charset.trim(), "utf-8" | "utf8")
                        {
                            return None;
                        }
                    }
                    let mut body = Vec::new();
                    while let Some(chunk) = resp.chunk().await.ok()? {
                        if body.len() + chunk.len() > MAX_BYTES {
                            return None;
                        }
                        body.extend_from_slice(&chunk);
                    }
                    // A byte-order mark, or a `<meta charset>` yt-dlp would read the text by.
                    if body.starts_with(b"\xef\xbb\xbf")
                        || body[..body.len().min(1024)]
                            .windows(5)
                            .any(|w| w == b"<meta")
                    {
                        return None;
                    }
                    return Some((url, String::from_utf8(body).ok()?));
                }
                _ => return None,
            }
        }
        None
    }
}
