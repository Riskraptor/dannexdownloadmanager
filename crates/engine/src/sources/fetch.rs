//! The few requests discovery makes besides the probes: the download's redirects walked again to
//! read each one's headers (`walk`: MirrorBrain and mirrorbits put the mirrors and the file's
//! hash on the redirect, which the download's own client follows without showing), and small
//! texts (lists, hash files, Metalinks) with a size cap, the lists kept for a while for every
//! download of this DDM (`list`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, StatusCode};
use url::Url;

use crate::download::Options;

/// The longest one of these requests may take.
const ASK_TIME: Duration = Duration::from_secs(5);

/// The most redirects walked.
const HOPS: usize = 8;

/// The biggest text read (lists, hash files, Metalinks).
pub(crate) const TEXT_MOST: usize = 2 << 20;

/// How long a network's list is kept.
const LIST_KEPT: Duration = Duration::from_secs(6 * 3600);

/// Asks for the file's hash on the way (RFC 3230's `Want-Digest`, RFC 9530's
/// `Want-Repr-Digest`): MirrorBrain answers with it.
fn want_digest(h: &mut HeaderMap) {
    h.insert(
        "want-digest",
        HeaderValue::from_static("SHA-512;q=1, SHA-256;q=0.9, SHA;q=0.2, MD5;q=0.1"),
    );
    h.insert(
        "want-repr-digest",
        HeaderValue::from_static("sha-512=10, sha-256=9"),
    );
}

/// The redirects from `from` (asked with `headers`, each hop's credentials scoped to it as the
/// download's were), each answer's address and headers in order, the last one's too: a HEAD
/// each, a one-byte GET where HEAD isn't answered.
pub(crate) async fn walk(opts: &Options, from: &Url, headers: &HeaderMap) -> Vec<(Url, HeaderMap)> {
    let mut out = Vec::new();
    let mut at = from.clone();
    for _ in 0..HOPS {
        let Ok(client) = crate::download::hop_client(opts, &at) else {
            break;
        };
        let mut h = crate::download::scoped_headers(headers, from, &at);
        // Another server (a mirror a redirector picks this time) gets no referrer either.
        if at.host_str() != from.host_str() {
            h.remove(header::REFERER);
        }
        want_digest(&mut h);
        let head = ask(&client, reqwest::Method::HEAD, &at, &h).await;
        let resp = match head {
            Some(r) if !matches!(r.status().as_u16(), 405 | 501) => Some(r),
            _ => {
                h.insert(header::RANGE, HeaderValue::from_static("bytes=0-0"));
                ask(&client, reqwest::Method::GET, &at, &h).await
            }
        };
        let Some(resp) = resp else { break };
        let next = resp
            .status()
            .is_redirection()
            .then(|| resp.headers().get(header::LOCATION))
            .flatten()
            .and_then(|l| l.to_str().ok())
            .and_then(|l| at.join(l).ok());
        out.push((at.clone(), resp.headers().clone()));
        match next {
            Some(n) if matches!(n.scheme(), "http" | "https") => at = n,
            _ => break,
        }
    }
    out
}

async fn ask(
    client: &Client,
    method: reqwest::Method,
    url: &Url,
    h: &HeaderMap,
) -> Option<reqwest::Response> {
    let req = client.request(method, url.clone()).headers(h.clone());
    tokio::time::timeout(ASK_TIME, req.send()).await.ok()?.ok()
}

/// A small text at `url` (at most `most` bytes; more is no answer), through `opts`' proxy, DNS
/// and adapter, without the download's headers.
pub(crate) async fn text(opts: &Options, url: &Url, most: usize) -> Option<String> {
    let client = crate::download::http_client(opts, url).ok()?;
    tokio::time::timeout(ASK_TIME, async {
        let mut resp = client.get(url.clone()).send().await.ok()?;
        if resp.status() != StatusCode::OK {
            return None;
        }
        if resp.content_length().is_some_and(|n| n > most as u64) {
            return None;
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.ok()? {
            body.extend_from_slice(&chunk);
            if body.len() > most {
                return None;
            }
        }
        Some(String::from_utf8_lossy(&body).into_owned())
    })
    .await
    .ok()
    .flatten()
}

static LISTS: Mutex<Option<HashMap<String, (Instant, String)>>> = Mutex::new(None);

/// A mirror network's list: from the last `LIST_KEPT` if read since, else asked (and kept).
pub(crate) async fn list(opts: &Options, url: &Url) -> Option<String> {
    let key = url.as_str().to_owned();
    if let Some((at, text)) = LISTS.lock().unwrap().as_ref().and_then(|m| m.get(&key))
        && at.elapsed() < LIST_KEPT
    {
        return Some(text.clone());
    }
    let got = text(opts, url, TEXT_MOST).await?;
    LISTS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(key, (Instant::now(), got.clone()));
    Some(got)
}
