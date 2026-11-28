//! A quick look at a candidate (`probe`): a few small ranges at the sample places, timed (how
//! long its answers take, what one connection receives), each checked (the range asked, the
//! file's size, no web page) and compared with the same ranges of the main server
//! (`main_samples`). Also how the main server's samples are asked.

use std::time::{Duration, Instant};

use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, StatusCode};
use url::Url;

use super::proof::Checked;

/// The bytes of one sample.
pub(crate) const SAMPLE: u64 = 16 << 10;

/// The longest a probe of one candidate may take: on a slow line the download's own connections
/// share it (measured 2026-11-28: at 70 KB/s, eight probes of 64 KiB found none in 4 s).
pub(crate) const PROBE_TIME: Duration = Duration::from_secs(8);

/// What one ranged answer brought.
struct Sample {
    bytes: Vec<u8>,
    /// From the request to its answer's head.
    ttfb: Duration,
    /// Reading its body.
    body: Duration,
    total: Option<u64>,
    /// 206 with the asked start.
    ranged: bool,
    web_page: bool,
    https: bool,
}

/// Bytes `[from, from + len)` of `url` (`len` cut to the file's `size`), its answer checked;
/// an answer that sends more than asked is read no further.
async fn ranged(
    client: &Client,
    url: &Url,
    headers: &HeaderMap,
    from: u64,
    len: u64,
    size: u64,
) -> Option<Sample> {
    let len = len.min(size.saturating_sub(from)).max(1);
    let asked = Instant::now();
    let resp = client
        .get(url.clone())
        .headers(headers.clone())
        .header(
            header::RANGE,
            HeaderValue::from_str(&format!("bytes={from}-{}", from + len - 1)).ok()?,
        )
        .send()
        .await
        .ok()?;
    let ttfb = asked.elapsed();
    let https = resp.url().scheme() == "https";
    let web_page = crate::download::is_web_page(resp.headers());
    let (start, total) = match crate::download::parse_content_range(resp.headers()) {
        Ok((start, _, total)) => (Some(start), total),
        Err(_) => (None, None),
    };
    let ranged = resp.status() == StatusCode::PARTIAL_CONTENT && start == Some(from);
    let mut resp = resp;
    let mut bytes = Vec::with_capacity(len as usize);
    let reading = Instant::now();
    if ranged && !web_page {
        while let Ok(Some(chunk)) = resp.chunk().await {
            let room = (len as usize).saturating_sub(bytes.len());
            bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
            if bytes.len() >= len as usize {
                break;
            }
        }
    }
    Some(Sample {
        bytes,
        ttfb,
        body: reading.elapsed(),
        total,
        ranged,
        web_page,
        https,
    })
}

/// The main server's bytes at `offsets` (`SAMPLE` each), asked as the download asks it (its
/// headers; `if_range`, so that a changed file answers whole and gives none). None when any
/// isn't the asked part of a file of `size` bytes.
pub(crate) async fn main_samples(
    client: &Client,
    url: &Url,
    headers: &HeaderMap,
    if_range: Option<&str>,
    offsets: &[u64],
    size: u64,
) -> Option<Vec<Vec<u8>>> {
    let mut headers = headers.clone();
    if let Some(v) = if_range.and_then(|v| HeaderValue::from_str(v).ok()) {
        headers.insert(header::IF_RANGE, v);
    }
    let mut out = Vec::new();
    for &o in offsets {
        let s = tokio::time::timeout(PROBE_TIME, ranged(client, url, &headers, o, SAMPLE, size))
            .await
            .ok()
            .flatten()?;
        let want = SAMPLE.min(size - o) as usize;
        if !s.ranged || s.web_page || s.total.is_some_and(|t| t != size) || s.bytes.len() != want {
            return None;
        }
        out.push(s.bytes);
    }
    Some(out)
}

/// What a candidate's probe found: its checks, how long its answers take once connected
/// (`setup`, the quickest of them) and what one connection received (bytes/s).
#[derive(Clone, Debug)]
pub(crate) struct Probed {
    pub(crate) checked: Checked,
    pub(crate) setup: Duration,
    pub(crate) speed: u64,
}

/// Looks at candidate `url` (its own `headers` only, never the download's): the ranges at
/// `offsets`, compared with `main`'s when there are some. None: no answer in `PROBE_TIME`.
pub(crate) async fn probe(
    client: &Client,
    url: &Url,
    headers: &HeaderMap,
    size: u64,
    offsets: &[u64],
    main: Option<&[Vec<u8>]>,
) -> Option<Probed> {
    tokio::time::timeout(PROBE_TIME, async {
        let mut checked = Checked {
            ranged: true,
            https: true,
            ..Checked::default()
        };
        let mut same = main.map(|_| true);
        let (mut setup, mut bytes, mut reading) = (Duration::MAX, 0u64, Duration::ZERO);
        for (k, &o) in offsets.iter().enumerate() {
            let s = ranged(client, url, headers, o, SAMPLE, size).await?;
            setup = setup.min(s.ttfb);
            checked.ranged &= s.ranged;
            checked.web_page |= s.web_page;
            checked.https &= s.https;
            if s.total.is_some() {
                checked.total = s.total;
            }
            if !s.ranged || s.web_page {
                same = None;
                break;
            }
            bytes += s.bytes.len() as u64;
            reading += s.body;
            if let (Some(m), Some(ok)) = (main.and_then(|m| m.get(k)), same.as_mut()) {
                *ok &= *m == s.bytes;
            }
        }
        checked.same_bytes = same;
        let speed = (bytes as f64 / reading.as_secs_f64().max(1e-3)) as u64;
        Some(Probed {
            checked,
            setup,
            speed,
        })
    })
    .await
    .ok()
    .flatten()
}
