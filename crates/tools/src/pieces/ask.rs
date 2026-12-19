//! One request for a stream (its playlist, a piece, a key), on DDM's own connection or, where its
//! site refuses that as a program's, the way a browser connects (`mdm_engine::BrowserConnection`,
//! as a download's one retry is). It solves nothing: a site that wants its check answered still
//! refuses.

use super::*;
use mdm_engine::{BrowserAnswer, BrowserConnection};
use reqwest::StatusCode;
use std::sync::LazyLock;

/// The servers ([`server`]) that answered only the browser-like connection, remembered while DDM
/// runs: asked that way at once from then on.
static ONLY_BROWSERS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// `url`'s server: its host, with the port when it isn't the usual one.
pub(super) fn server(url: &Url) -> String {
    let host = url.host_str().unwrap_or("?");
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// Whether `url`'s server answered only the browser-like connection before.
pub(super) fn only_browsers(url: &Url) -> bool {
    let all = ONLY_BROWSERS.lock().unwrap_or_else(|e| e.into_inner());
    all.contains(&server(url))
}

/// The answer to a request for a stream.
pub(crate) enum Answer {
    Own(reqwest::Response),
    Browser(BrowserAnswer),
}

impl Answer {
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Answer::Own(r) => r.status(),
            Answer::Browser(a) => a.status,
        }
    }

    pub(crate) fn headers(&self) -> &HeaderMap {
        match self {
            Answer::Own(r) => r.headers(),
            Answer::Browser(a) => &a.headers,
        }
    }

    /// Where it came from, its redirects followed.
    pub(crate) fn url(&self) -> &Url {
        match self {
            Answer::Own(r) => r.url(),
            Answer::Browser(a) => &a.url,
        }
    }

    /// The bytes it will carry, if known.
    pub(crate) fn size(&self) -> Option<u64> {
        match self {
            Answer::Own(r) => r.content_length(),
            Answer::Browser(a) => a.size(),
        }
    }

    /// The next bytes; None at the end; why not, in a few words.
    pub(crate) async fn chunk(&mut self) -> Result<Option<bytes::Bytes>, String> {
        match self {
            Answer::Own(r) => r.chunk().await.map_err(|e| plain(&e)),
            Answer::Browser(a) => a.chunk().await.map_err(|e| e.to_string()),
        }
    }

    /// How its server compressed the bytes for the way, unasked (the browser-like connection
    /// undoes it itself).
    pub(crate) fn coding(&self) -> Option<Coding> {
        match self {
            Answer::Own(r) => Coding::of(r.headers()),
            Answer::Browser(_) => None,
        }
    }

    /// All its bytes, at most `most`, as they were before its server compressed them.
    pub(crate) async fn all(mut self, most: usize) -> Result<Vec<u8>, Unread> {
        let coding = self.coding();
        let mut body = Vec::new();
        while let Some(chunk) = self.chunk().await.map_err(Unread::Network)? {
            if body.len() + chunk.len() > most {
                return Err(Unread::TooBig);
            }
            body.extend_from_slice(&chunk);
        }
        uncoded(body, coding, most).map_err(Unread::Coded)
    }
}

/// Why an answer's bytes couldn't be had.
#[derive(Debug)]
pub(crate) enum Unread {
    Network(String),
    TooBig,
    /// They came compressed, and don't uncompress.
    Coded(String),
}

/// Whether a refusal may be one a browser wouldn't get: it says so, or it is a plain 403, which a
/// bot check that says nothing of itself answers too.
pub(crate) fn may_refuse_programs(status: StatusCode, headers: &HeaderMap) -> bool {
    status == StatusCode::FORBIDDEN || mdm_engine::refuses_programs(status, headers)
}

/// `url` asked once the way a browser connects, after its site refused DDM's own connection: the
/// connection and its answer, when that got through. None: refused too, or this build has no such
/// connection.
pub(crate) async fn as_a_browser(
    opts: &mdm_engine::Options,
    url: &Url,
    headers: &HeaderMap,
    ranged: bool,
    cancel: &CancellationToken,
) -> Option<(BrowserConnection, Answer)> {
    let host = server(url);
    let connection = BrowserConnection::new(opts, url, headers).ok()?;
    match connection
        .get(url.clone(), headers.clone(), ranged, cancel)
        .await
    {
        Ok(a) if a.status.is_success() => {
            ONLY_BROWSERS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(host);
            Some((connection, Answer::Browser(a)))
        }
        Ok(a) => {
            tracing::info!(
                "stream: {host}, asked the way a browser connects: {}",
                a.status
            );
            None
        }
        Err(e) => {
            tracing::info!("stream: {host}, asked the way a browser connects: {e}");
            None
        }
    }
}

/// `url` (a playlist, a manifest) asked with `headers` on DDM's own connection, `client`, or the
/// way a browser connects when its site refuses that: the answer, a refusal's too (DDM's own
/// connection's). An error: the network's, in a few words.
pub(crate) async fn get(
    client: &reqwest::Client,
    opts: &mdm_engine::Options,
    url: &Url,
    headers: HeaderMap,
) -> Result<Answer, String> {
    let cancel = CancellationToken::new();
    if only_browsers(url)
        && let Some((_, a)) = as_a_browser(opts, url, &headers, false, &cancel).await
    {
        return Ok(a);
    }
    let resp = client
        .get(url.clone())
        .headers(headers.clone())
        .send()
        .await
        .map_err(|e| plain(&e))?;
    if !may_refuse_programs(resp.status(), resp.headers()) {
        return Ok(Answer::Own(resp));
    }
    Ok(
        match as_a_browser(opts, url, &headers, false, &cancel).await {
            Some((_, a)) => a,
            None => Answer::Own(resp),
        },
    )
}

/// A network error in a few words, with its deepest cause.
pub(super) fn plain(e: &reqwest::Error) -> String {
    let what = if e.is_timeout() {
        "no answer in time"
    } else if e.is_connect() {
        "can't connect"
    } else if e.is_body() || e.is_decode() {
        "the connection dropped"
    } else {
        "error sending request"
    };
    let mut cause = None;
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        cause = Some(s.to_string());
        source = s.source();
    }
    match cause.filter(|c| !c.is_empty() && !c.contains("://")) {
        Some(c) => format!("{what} ({c})"),
        None => what.to_owned(),
    }
}
