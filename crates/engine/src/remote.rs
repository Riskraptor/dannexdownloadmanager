//! A file on a server read as one on the disk is ([`RemoteFile`]: `Read` and `Seek`), by asking
//! for the parts wanted with `Range`: the files ticked in a ZIP archive that isn't downloaded, and
//! the damaged parts of one that is. Nothing is fetched but what is read and a little after it.
//!
//! One connection, its bytes paid for under the download's speed limit and the one for all
//! downloads. A connection that breaks is made again where it stopped; a file that changed on
//! the server ends the reading ([`Error::FileChanged`]): parts of two versions never mix. Reads
//! wait for the network, so they belong on a thread that may wait (`spawn_blocking`).

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{self, HeaderMap, HeaderValue};
use reqwest::{Client, Response, StatusCode};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::download::{
    Error, Options, cancellable, http_client, is_web_page, parse_content_range, retry_after,
};
use crate::limiter::Limiter;

/// What the first request asks for, from the file's end: where a ZIP keeps its list (its end
/// record, the longest comment after it, the ZIP64 records before it).
const TAIL: u64 = 22 + 0xFFFF + 76;
/// The least and the most one request asks for, when nobody said how much is wanted.
const LEAST: u64 = 64 << 10;
const MOST: u64 = 16 << 20;
/// Bytes between two reads nearer than this are read and dropped, sooner than asked for anew.
const SKIP: u64 = 32 << 10;

/// What is shared with the reader of a [`RemoteFile`] that was given away (to a ZIP's decoder):
/// what it should ask for next, how much came, and why a read failed.
#[derive(Debug, Default)]
pub struct Reading {
    /// How far (in the file) the bytes wanted next go, when known: one request then.
    until: AtomicU64,
    /// Reads fail past this many bytes from the network; 0: no such limit.
    at_most: AtomicU64,
    came: AtomicU64,
    failure: Mutex<Option<Error>>,
}

impl Reading {
    /// The next reads go on to `end`.
    pub fn expect_until(&self, end: u64) {
        self.until.store(end, Ordering::Relaxed);
    }

    /// Let at most `bytes` more come (None: as many as are read): a list that claims to be
    /// endless isn't followed.
    pub fn allow(&self, bytes: Option<u64>) {
        let most = bytes.map_or(0, |b| self.came().saturating_add(b));
        self.at_most.store(most, Ordering::Relaxed);
    }

    /// Bytes that came over the network.
    pub fn came(&self) -> u64 {
        self.came.load(Ordering::Relaxed)
    }

    /// Why the last read failed, as the engine says it (an `io::Error` carries only its words).
    pub fn take_failure(&self) -> Option<Error> {
        self.failure.lock().ok()?.take()
    }
}

/// An answer being read.
struct Open {
    answer: Response,
    chunk: Bytes,
    /// Where in the file `chunk` starts (or the next one, when it is empty).
    at: u64,
    /// Where the part asked for ends.
    end: u64,
}

/// See the module.
pub struct RemoteFile {
    rt: tokio::runtime::Handle,
    client: Client,
    url: Url,
    headers: HeaderMap,
    opts: Options,
    limiter: Arc<Limiter>,
    cancel: CancellationToken,
    size: u64,
    /// What tells this version of the file: its strong ETag, else its date.
    version: Option<HeaderValue>,
    /// The file's last bytes, kept: a ZIP's end is read again and again.
    tail: Vec<u8>,
    at: u64,
    open: Option<Open>,
    /// What the next request asks for when nobody said.
    window: u64,
    reading: Arc<Reading>,
}

impl RemoteFile {
    /// The file at `url`, asked as a download of it is (`headers`, `opts`). Waits for its
    /// answer, on a thread that may wait, inside `rt`. A server that sends no parts of it is
    /// [`Error::NoRanges`].
    pub fn open(
        rt: tokio::runtime::Handle,
        url: Url,
        headers: HeaderMap,
        opts: Options,
        limiter: Arc<Limiter>,
        cancel: CancellationToken,
    ) -> Result<RemoteFile, Error> {
        let client = http_client(&opts, &url)?;
        let mut file = RemoteFile {
            rt,
            client,
            url,
            headers,
            opts,
            limiter,
            cancel,
            size: 0,
            version: None,
            tail: Vec::new(),
            at: 0,
            open: None,
            window: LEAST,
            reading: Arc::default(),
        };
        // An answer to a range says the whole size; a suffix longer than the file is refused, or
        // answered whole, by some servers, so the end is asked for once the size is known.
        let first = file.retried(|f| f.ask(0, 0))?;
        let date = first.headers().get(header::LAST_MODIFIED).cloned();
        file.version = strong_etag(first.headers()).or_else(|| date.clone());
        file.size = parse_content_range(first.headers())?
            .2
            .ok_or(Error::NoRanges)?;
        drop(first);
        let from = file.size.saturating_sub(TAIL);
        file.at = from;
        let mut tail = vec![0; (file.size - from) as usize];
        file.reading.expect_until(file.size);
        let mut read = file.read_exact(&mut tail).map_err(|e| file.why(e));
        // An ETag that is another at every answer (a CDN's nodes) tells nothing: the date does.
        if let (Err(Error::FileChanged), Some(date)) = (&read, date) {
            file.version = Some(date);
            file.at = from;
            file.open = None;
            read = file.read_exact(&mut tail).map_err(|e| file.why(e));
        }
        read?;
        file.tail = tail;
        file.reading.expect_until(0);
        file.at = 0;
        file.open = None;
        file.window = LEAST;
        Ok(file)
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// The strong ETag or the date that tells this version of the file, when the server gives
    /// one.
    pub fn version(&self) -> Option<&str> {
        self.version.as_ref().and_then(|v| v.to_str().ok())
    }

    /// What stays in the reader's hands once the file is given away.
    pub fn reading(&self) -> Arc<Reading> {
        self.reading.clone()
    }

    /// A read's failure as the engine says it.
    pub fn why(&self, e: io::Error) -> Error {
        self.reading
            .take_failure()
            .unwrap_or_else(|| Error::Io(Arc::new(e)))
    }

    /// Ask for bytes `first..=last`: the answer, when it is that part of the same file.
    fn ask(&self, first: u64, last: u64) -> Result<Response, Error> {
        let mut h = self.headers.clone();
        let range =
            HeaderValue::from_str(&format!("bytes={first}-{last}")).map_err(|_| Error::NoRanges)?;
        h.insert(header::RANGE, range);
        h.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_static("identity"),
        );
        if let Some(v) = &self.version {
            h.insert(header::IF_RANGE, v.clone());
        }
        let request = self.client.get(self.url.clone()).headers(h);
        let answer = self.rt.block_on(cancellable(&self.cancel, async {
            Ok(request.send().await?)
        }))?;
        match answer.status() {
            StatusCode::PARTIAL_CONTENT => {}
            s @ (StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE) => {
                return Err(Error::Throttled(s, retry_after(answer.headers())));
            }
            // The whole file (or a page) where a part was asked for.
            s if s.is_success() => {
                return Err(if is_web_page(answer.headers()) {
                    Error::GotWebPage
                } else if self.version.is_some() {
                    Error::FileChanged
                } else {
                    Error::NoRanges
                });
            }
            // An empty file has no first byte to send.
            StatusCode::RANGE_NOT_SATISFIABLE if self.size == 0 => return Err(Error::NoRanges),
            s => return Err(Error::Status(s)),
        }
        let (a, b, total) = parse_content_range(answer.headers())?;
        if self.size > 0 && total.is_some_and(|t| t != self.size) {
            return Err(Error::FileChanged);
        }
        // A server may send less than asked, never other bytes.
        if a != first || b < a || b > last {
            return Err(Error::BadRange(format!(
                "asked {first}-{last}, got {a}-{b}"
            )));
        }
        Ok(answer)
    }

    /// `ask`, again after a moment while the failure is one that passes: the network's, or a busy
    /// server's.
    fn retried<T>(&self, ask: impl Fn(&Self) -> Result<T, Error>) -> Result<T, Error> {
        let mut tries = 0;
        loop {
            let e = match ask(self) {
                Ok(t) => return Ok(t),
                Err(e) => e,
            };
            let wait = match &e {
                Error::Throttled(_, after) => after.unwrap_or(Duration::from_secs(5)),
                e if e.network_lost() => self.opts.retry_delay * 2u32.saturating_pow(tries.min(5)),
                _ => return Err(e),
            };
            tries += 1;
            if tries > self.opts.max_retries {
                return Err(e);
            }
            self.pause(wait)?;
        }
    }

    /// `wait`, 30 seconds at most, unless the reading is cancelled meanwhile.
    fn pause(&self, wait: Duration) -> Result<(), Error> {
        self.rt.block_on(cancellable(&self.cancel, async {
            tokio::time::sleep(wait.min(Duration::from_secs(30))).await;
            Ok(())
        }))
    }

    /// The bytes at `self.at`, asked for again when the connection breaks while it sends them: at
    /// once the first time, then after a while, as a download's connections do.
    fn next_again(&mut self) -> Result<Bytes, Error> {
        let mut tries = 0;
        loop {
            match self.next() {
                Err(e) if e.network_lost() && tries < self.opts.max_retries => {}
                r => return r,
            }
            self.open = None;
            if tries > 0 {
                self.pause(self.opts.retry_delay * 2u32.saturating_pow((tries - 1).min(5)))?;
            }
            tries += 1;
        }
    }

    /// The next bytes at `self.at`, from the answer being read or a new one; empty: what was
    /// asked for has ended.
    fn next(&mut self) -> Result<Bytes, Error> {
        let at = self.at;
        // Going on, or a little further on, in the answer being read.
        let near = self.open.as_ref().is_some_and(|o| {
            at >= o.at && at < o.end && at - o.at <= SKIP.max(o.chunk.len() as u64)
        });
        if !near {
            let went_on = self.open.as_ref().is_some_and(|o| o.end == at);
            self.open = None;
            self.window = if went_on {
                (self.window * 2).min(MOST)
            } else {
                LEAST
            };
            let until = self.reading.until.load(Ordering::Relaxed);
            let want = if until > at { until - at } else { self.window };
            let last = at.saturating_add(want).min(self.size) - 1;
            let answer = self.retried(|f| f.ask(at, last))?;
            let end = parse_content_range(answer.headers())?.1 + 1;
            self.open = Some(Open {
                answer,
                chunk: Bytes::new(),
                at,
                end,
            });
        }
        let Some(open) = self.open.as_mut() else {
            return Err(Error::ShortBody);
        };
        loop {
            if at < open.at + open.chunk.len() as u64 {
                return Ok(open.chunk.slice((at - open.at) as usize..));
            }
            open.at += open.chunk.len() as u64;
            open.chunk = Bytes::new();
            let answer = &mut open.answer;
            let came = self
                .rt
                .block_on(cancellable(&self.cancel, async {
                    Ok(answer.chunk().await?)
                }))?
                .ok_or(Error::ShortBody)?;
            let left = open.end - open.at;
            if came.len() as u64 > left {
                return Err(Error::BadRange("more bytes than asked for".into()));
            }
            let n = came.len() as u64;
            let total = self.reading.came.fetch_add(n, Ordering::Relaxed) + n;
            let most = self.reading.at_most.load(Ordering::Relaxed);
            if most > 0 && total > most {
                return Err(Error::BadState("more to read than it should have".into()));
            }
            let (own, all) = (&self.limiter, &self.opts.global);
            self.rt.block_on(cancellable(&self.cancel, async {
                own.acquire(n).await;
                if let Some(all) = all {
                    all.acquire(n).await;
                }
                Ok(())
            }))?;
            open.chunk = came;
        }
    }
}

impl Read for RemoteFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.at >= self.size {
            return Ok(0);
        }
        let tail_at = self.size - self.tail.len() as u64;
        if !self.tail.is_empty() && self.at >= tail_at {
            let have = &self.tail[(self.at - tail_at) as usize..];
            let n = buf.len().min(have.len());
            buf[..n].copy_from_slice(&have[..n]);
            self.at += n as u64;
            return Ok(n);
        }
        match self.next_again() {
            Ok(bytes) => {
                let n = buf.len().min(bytes.len());
                buf[..n].copy_from_slice(&bytes[..n]);
                self.at += n as u64;
                Ok(n)
            }
            Err(e) => {
                let words = e.to_string();
                if let Ok(mut f) = self.reading.failure.lock() {
                    *f = Some(e);
                }
                Err(io::Error::other(words))
            }
        }
    }
}

impl Seek for RemoteFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
        };
        self.at = at.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

/// The ETag that tells one version of a file from another, byte for byte.
fn strong_etag(h: &HeaderMap) -> Option<HeaderValue> {
    h.get(header::ETAG)
        .filter(|v| !v.as_bytes().starts_with(b"W/"))
        .cloned()
}
