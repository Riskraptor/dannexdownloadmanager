//! The providers' requests: DDM's own connection settings (Options' proxy, DNS and network
//! adapter), DDM's User-Agent, a time limit, answers read up to a size limit, and what went wrong
//! as a [`Problem`].

use std::time::Duration;

use reqwest::header::{self, HeaderMap};
use reqwest::{RequestBuilder, StatusCode};

use super::{Config, Problem};

/// An answer, read.
pub(super) struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

/// A client for `url`'s server, as DDM's own connection goes there.
pub(super) fn client(cfg: &Config, url: &str) -> Result<reqwest::Client, Problem> {
    let at = url::Url::parse(url).map_err(|_| Problem::Unavailable)?;
    mdm_engine::http_client(&cfg.net, &at).map_err(|_| Problem::Offline)
}

/// A GET of `url` that wants JSON.
pub(super) fn get(cfg: &Config, url: &str) -> Result<RequestBuilder, Problem> {
    Ok(client(cfg, url)?
        .get(url)
        .header(header::USER_AGENT, crate::USER_AGENT)
        .header(header::ACCEPT, "application/json"))
}

fn problem(e: &reqwest::Error) -> Problem {
    if e.is_connect() {
        Problem::Offline
    } else {
        Problem::Unavailable
    }
}

/// Send `req` and read its answer, at most `limit` bytes of it, within the configured time.
pub(super) async fn send(cfg: &Config, req: RequestBuilder, limit: u64) -> Result<Answer, Problem> {
    let work = async {
        let mut resp = req.send().await.map_err(|e| problem(&e))?;
        let status = resp.status();
        let headers = resp.headers().clone();
        if resp.content_length().is_some_and(|n| n > limit) {
            return Err(Problem::TooBig);
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| problem(&e))? {
            body.extend_from_slice(&chunk);
            if body.len() as u64 > limit {
                return Err(Problem::TooBig);
            }
        }
        Ok(Answer {
            status,
            headers,
            body,
        })
    };
    tokio::time::timeout(cfg.timeout, work)
        .await
        .unwrap_or(Err(Problem::Unavailable))
}

/// How long the server asked to wait (`Retry-After` in seconds), when it did.
pub(super) fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

/// What a status that isn't success means (None: success, or for the caller to say).
pub(super) fn status_problem(status: StatusCode) -> Option<Problem> {
    if status == StatusCode::TOO_MANY_REQUESTS {
        Some(Problem::RateLimited)
    } else if status.is_server_error() {
        Some(Problem::Unavailable)
    } else {
        None
    }
}

/// Send what `make` builds; once more after a short `Retry-After` (two seconds at most) when the
/// server says too many requests.
pub(super) async fn send_polite(
    cfg: &Config,
    make: impl Fn() -> Result<RequestBuilder, Problem>,
    limit: u64,
) -> Result<Answer, Problem> {
    let a = send(cfg, make()?, limit).await?;
    if a.status == StatusCode::TOO_MANY_REQUESTS
        && let Some(wait) = retry_after(&a.headers).filter(|w| *w <= Duration::from_secs(2))
    {
        tokio::time::sleep(wait.max(Duration::from_millis(300))).await;
        return send(cfg, make()?, limit).await;
    }
    Ok(a)
}
