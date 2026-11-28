//! A feed asked by HTTP, as lightly as it can be: its ETag and Last-Modified sent back (a feed
//! that didn't change answers 304, nothing more), at most so many bytes read, each redirect
//! followed by DDM with a client for that hop's server (the proxy and network adapter apply to
//! it), and a feed that moved for good (301, 308) noted so the subscription follows it.

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{self, HeaderMap, HeaderValue};
use url::Url;

use super::model::Validators;

/// The most a feed may be read (a podcast of a thousand episodes is a few MB).
pub const MAX_FEED: usize = 24 << 20;
/// The most a page read for a YouTube channel's id may be.
const MAX_PAGE: usize = 6 << 20;
/// How long one fetch may take, redirects and all.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_HOPS: usize = 6;

/// A fetch's answer.
#[derive(Debug, Default)]
pub struct Got {
    /// The body; None: not modified since `validators` (304).
    pub body: Option<Vec<u8>>,
    /// The validators to send next time.
    pub validators: Validators,
    /// Where it moved for good (every redirect on the way permanent).
    pub moved: Option<String>,
}

/// Why a fetch failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    /// No connection: a name that didn't resolve, a server that didn't answer.
    Offline(String),
    /// The server answered this status.
    Status(u16),
    TooBig,
    Other(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Offline(e) | Fail::Other(e) => f.write_str(e),
            Fail::Status(s) => write!(f, "HTTP {s}"),
            Fail::TooBig => f.write_str("too large"),
        }
    }
}

/// GET `url`, conditionally on `known`, reading at most `max` bytes, with `extra` headers, as
/// `opts` connects. `accept`: what is asked for.
pub async fn get(
    url: &str,
    known: &Validators,
    max: usize,
    opts: &mdm_engine::Options,
    extra: &[(header::HeaderName, &str)],
    accept: &str,
) -> Result<Got, Fail> {
    match tokio::time::timeout(
        FETCH_TIMEOUT,
        get_inner(url, known, max, opts, extra, accept),
    )
    .await
    {
        Ok(r) => r,
        Err(_) => Err(Fail::Offline(format!(
            "no answer in {} seconds",
            FETCH_TIMEOUT.as_secs()
        ))),
    }
}

async fn get_inner(
    url: &str,
    known: &Validators,
    max: usize,
    opts: &mdm_engine::Options,
    extra: &[(header::HeaderName, &str)],
    accept: &str,
) -> Result<Got, Fail> {
    let mut url = Url::parse(url.trim()).map_err(|e| Fail::Other(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Fail::Other(format!("not a web address: {url}")));
    }
    let mut permanent = true;
    let mut hops = 0;
    loop {
        let client =
            mdm_engine::hop_client(opts, &url).map_err(|e| Fail::Offline(e.to_string()))?;
        let mut headers = HeaderMap::new();
        if let Ok(v) = HeaderValue::from_str(accept) {
            headers.insert(header::ACCEPT, v);
        }
        if let Some(v) = known
            .etag
            .as_deref()
            .and_then(|e| HeaderValue::from_str(e).ok())
        {
            headers.insert(header::IF_NONE_MATCH, v);
        }
        if let Some(v) = known
            .modified
            .as_deref()
            .and_then(|m| HeaderValue::from_str(m).ok())
        {
            headers.insert(header::IF_MODIFIED_SINCE, v);
        }
        for (k, v) in extra {
            if let Ok(v) = HeaderValue::from_str(v) {
                headers.insert(k.clone(), v);
            }
        }
        let mut resp = client
            .get(url.clone())
            .headers(headers)
            .send()
            .await
            .map_err(describe)?;
        let status = resp.status();
        if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
            hops += 1;
            let next = resp
                .headers()
                .get(header::LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| url.join(l).ok())
                .filter(|u| matches!(u.scheme(), "http" | "https"));
            let Some(next) = next.filter(|_| hops <= MAX_HOPS) else {
                return Err(Fail::Status(status.as_u16()));
            };
            permanent &= matches!(
                status,
                StatusCode::MOVED_PERMANENTLY | StatusCode::PERMANENT_REDIRECT
            );
            url = next;
            continue;
        }
        let moved = (hops > 0 && permanent).then(|| url.to_string());
        let validators = |h: &HeaderMap| Validators {
            etag: h
                .get(header::ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned),
            modified: h
                .get(header::LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned),
        };
        if status == StatusCode::NOT_MODIFIED {
            let mut v = validators(resp.headers());
            // A 304 may leave them out: the ones sent still stand.
            v.etag = v.etag.or_else(|| known.etag.clone());
            v.modified = v.modified.or_else(|| known.modified.clone());
            return Ok(Got {
                body: None,
                validators: v,
                moved,
            });
        }
        if !status.is_success() {
            return Err(Fail::Status(status.as_u16()));
        }
        if resp.content_length().is_some_and(|n| n > max as u64) {
            return Err(Fail::TooBig);
        }
        let v = validators(resp.headers());
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(describe)? {
            if body.len() + chunk.len() > max {
                return Err(Fail::TooBig);
            }
            body.extend_from_slice(&chunk);
        }
        return Ok(Got {
            body: Some(body),
            validators: v,
            moved,
        });
    }
}

/// A network error in the engine's plain words, offline or not.
fn describe(e: reqwest::Error) -> Fail {
    let offline = e.is_connect() || e.is_timeout();
    let text = crate::errors::describe(&mdm_engine::Error::Http(std::sync::Arc::new(e)));
    if offline {
        Fail::Offline(text)
    } else {
        Fail::Other(text)
    }
}

/// The feed Apple names for its podcast `id` (and the podcast's name), through its public
/// look-up.
pub async fn apple_feed(id: &str, opts: &mdm_engine::Options) -> Result<(String, String), Fail> {
    let url = format!("https://itunes.apple.com/lookup?id={id}&entity=podcast");
    let got = get(
        &url,
        &Validators::default(),
        1 << 20,
        opts,
        &[],
        "application/json",
    )
    .await?;
    let body = got.body.unwrap_or_default();
    let v: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| Fail::Other(e.to_string()))?;
    let first = v
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|r| r.first())
        .ok_or(Fail::Status(404))?;
    let feed = first
        .get("feedUrl")
        .and_then(|f| f.as_str())
        .filter(|f| f.starts_with("http"))
        .ok_or(Fail::Status(404))?;
    let name = first
        .get("collectionName")
        .and_then(|n| n.as_str())
        .unwrap_or("");
    Ok((feed.to_owned(), name.to_owned()))
}

/// A YouTube channel's id read from its page (`@name`, `/c/…`, `/user/…`): the page names it in
/// its canonical address and its data. YouTube's consent page is answered for it (no choice is
/// made for the person: these are YouTube's own "reject all" cookies).
pub async fn youtube_channel_id(page: &str, opts: &mdm_engine::Options) -> Result<String, Fail> {
    let got = get(
        page,
        &Validators::default(),
        MAX_PAGE,
        opts,
        &[
            (header::COOKIE, "SOCS=CAE; CONSENT=PENDING+987"),
            (header::ACCEPT_LANGUAGE, "en"),
        ],
        "text/html",
    )
    .await?;
    let body = got.body.unwrap_or_default();
    channel_id_in(&String::from_utf8_lossy(&body)).ok_or(Fail::Other("no channel id".into()))
}

/// The channel id a YouTube channel's page names for itself.
pub fn channel_id_in(html: &str) -> Option<String> {
    for marker in [
        "<link rel=\"canonical\" href=\"https://www.youtube.com/channel/",
        "\"externalId\":\"",
        "<meta itemprop=\"identifier\" content=\"",
        "\"channelId\":\"",
    ] {
        if let Some(at) = html.find(marker) {
            let id: String = html[at + marker.len()..].chars().take(24).collect();
            if super::source::is_channel_id(&id) {
                return Some(id);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_page_names_its_id() {
        let page = r#"<html><head><link rel="canonical" href="https://www.youtube.com/channel/UCz75RVbH8q2jdeV5ng9uKRw"></head></html>"#;
        assert_eq!(
            channel_id_in(page).as_deref(),
            Some("UCz75RVbH8q2jdeV5ng9uKRw")
        );
        let data = r#"var ytInitialData = {"metadata":{"channelMetadataRenderer":{"externalId":"UCz75RVbH8q2jdeV5ng9uKRw"}}}"#;
        assert_eq!(
            channel_id_in(data).as_deref(),
            Some("UCz75RVbH8q2jdeV5ng9uKRw")
        );
        assert_eq!(channel_id_in(r#""channelId":"UCshort""#), None);
        assert_eq!(channel_id_in("<html></html>"), None);
    }
}
