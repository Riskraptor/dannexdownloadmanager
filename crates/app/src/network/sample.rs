//! "Why is it slow?"'s quick sample: one more connection to the download's server, for a part of
//! the file the download hasn't reached, read for a few seconds and dropped. Its speed beside
//! the download's own (measured by the window over the same seconds) says whether the server
//! limits each connection or something shared is full (`diagnose`). Asked only when the person
//! asks why; a few megabytes at most, less on a metered connection.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue, RANGE};

/// How long the sample reads, from its first byte.
pub const READS: Duration = Duration::from_millis(2500);
/// Waiting for the first byte at most this long.
const FIRST_BYTE: Duration = Duration::from_secs(5);

/// What the sample found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The server turned it away (503, 429, 403).
    Refused,
    /// Read `bytes` from `from` to `to` (its first byte to its last).
    Read {
        from: Instant,
        to: Instant,
        bytes: u64,
    },
    /// No answer that says anything (a network error, an empty answer).
    Nothing,
}

/// The sample, running; `found` is filled once it ends.
#[derive(Clone, Default)]
pub struct Running {
    pub found: Arc<Mutex<Option<Found>>>,
}

/// Start the sample for `url` with the download's request headers and options, from byte
/// `offset` (a part far from its connections), reading at most `cap` bytes.
pub fn start(
    rt: &tokio::runtime::Handle,
    url: url::Url,
    headers: HeaderMap,
    opts: mdm_engine::Options,
    offset: u64,
    cap: u64,
) -> Running {
    let running = Running::default();
    let found = running.found.clone();
    rt.spawn(async move {
        let f = sample(url, headers, &opts, offset, cap).await;
        *found.lock().unwrap() = Some(f);
    });
    running
}

async fn sample(
    url: url::Url,
    mut headers: HeaderMap,
    opts: &mdm_engine::Options,
    offset: u64,
    cap: u64,
) -> Found {
    let Ok(client) = mdm_engine::http_client(opts, &url) else {
        return Found::Nothing;
    };
    if let Ok(v) = HeaderValue::from_str(&format!("bytes={offset}-")) {
        headers.insert(RANGE, v);
    }
    let answer = tokio::time::timeout(FIRST_BYTE, client.get(url).headers(headers).send()).await;
    let Ok(Ok(mut resp)) = answer else {
        return Found::Nothing;
    };
    let status = resp.status().as_u16();
    if matches!(status, 403 | 429 | 503) {
        return Found::Refused;
    }
    if !resp.status().is_success() {
        return Found::Nothing;
    }
    let mut bytes = 0u64;
    let mut from = None;
    let mut to = Instant::now();
    let end = tokio::time::Instant::now() + FIRST_BYTE + READS;
    loop {
        let left = end.saturating_duration_since(tokio::time::Instant::now());
        let chunk = tokio::time::timeout(left, resp.chunk()).await;
        let Ok(Ok(Some(c))) = chunk else { break };
        let now = Instant::now();
        // From the first byte: the time to it is the server's answer, not its speed.
        match from {
            None => from = Some(now),
            Some(_) => bytes += c.len() as u64,
        }
        to = now;
        if bytes >= cap || from.is_some_and(|f| now.duration_since(f) >= READS) {
            break;
        }
    }
    match from {
        Some(from) if bytes > 0 && to > from => Found::Read { from, to, bytes },
        _ => Found::Nothing,
    }
}

/// The sample with no headers and the engine's default options (the end-to-end tests).
#[cfg(test)]
pub(crate) async fn sample_for_tests(url: &str, offset: u64) -> Found {
    let opts = mdm_engine::Options::default();
    sample(
        url.parse().unwrap(),
        HeaderMap::new(),
        &opts,
        offset,
        64 << 20,
    )
    .await
}

impl Found {
    /// Its speed, bytes/s.
    pub fn speed(&self) -> Option<u64> {
        match *self {
            Found::Read { from, to, bytes } => {
                let s = to.duration_since(from).as_secs_f64();
                (s > 0.05).then(|| (bytes as f64 / s) as u64)
            }
            _ => None,
        }
    }
}

/// Where the sample reads from: the second half of the largest part no connection has reached
/// yet (`segments`: start, cursor, end), so it neither takes a connection's bytes nor costs the
/// download anything; None when there is no such part worth a sample.
pub fn offset(segments: &[(u64, u64, u64)]) -> Option<u64> {
    segments
        .iter()
        .map(|&(_, cursor, end)| (cursor, end))
        .filter(|(c, e)| e > c && e - c >= 1 << 20)
        .max_by_key(|(c, e)| e - c)
        .map(|(c, e)| c + (e - c) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_reads_far_from_the_connections() {
        let segs = [(0, 100, 4 << 20), (4 << 20, 5 << 20, 16 << 20)];
        let at = offset(&segs).unwrap();
        assert_eq!(at, (5 << 20) + (11 << 20) / 2);
        assert_eq!(offset(&[(0, 900, 1000)]), None, "nothing left worth it");
        let t = Instant::now();
        let f = Found::Read {
            from: t,
            to: t + Duration::from_secs(2),
            bytes: 2_000_000,
        };
        assert_eq!(f.speed(), Some(1_000_000));
        assert_eq!(Found::Refused.speed(), None);
    }

    /// Against the lab server: an answer held to 200 KB/s reads at that speed; one refused with
    /// 503 says so.
    #[test]
    fn samples_the_lab_server() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let lab = mdm_labserver::LabServer::start(Default::default())
                .await
                .unwrap();
            let url: url::Url = lab.url("/gen/32M?seed=3&rate=200K").parse().unwrap();
            let opts = mdm_engine::Options::default();
            let f = sample(url, HeaderMap::new(), &opts, 1 << 20, 64 << 20).await;
            let speed = f.speed().expect("read") as f64;
            assert!(
                (150_000.0..260_000.0).contains(&speed),
                "{speed} bytes/s, {f:?}"
            );
            let refused: url::Url = lab.url("/gen/32M?seed=3&fail_every=1").parse().unwrap();
            assert_eq!(
                sample(refused, HeaderMap::new(), &opts, 0, 1 << 20).await,
                Found::Refused
            );
        });
    }
}
