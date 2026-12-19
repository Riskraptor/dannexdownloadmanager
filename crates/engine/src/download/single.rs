//! A file that comes on one connection: the server gives no length, takes no ranges, or sends the
//! file compressed (`coded`). And whether its end is the file's (`confirm_end`): a connection that
//! closes looks the same at the end of the file and half-way through it.

use std::sync::atomic::AtomicU64;

use reqwest::Version;

use super::*;

/// What came on the one connection (`single_stream`).
pub(super) struct Came {
    /// The file's bytes written.
    pub(super) size: u64,
    /// Nothing said whether they are all of it: the server gave no length and just closed the
    /// connection (`confirm_end`).
    pub(super) unsure: bool,
    /// The person ended it there: it is no whole file to check.
    pub(super) kept: bool,
}

/// How far a file being uncompressed is written, and why it couldn't be.
#[derive(Default)]
struct Written {
    at: AtomicU64,
    failed: Mutex<Option<io::Error>>,
}

/// The part file a compressed answer is uncompressed into (`Unpack`), from its start on.
struct PartFile {
    file: Arc<File>,
    written: Arc<Written>,
    cancel: CancellationToken,
}

impl io::Write for PartFile {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // A little compressed data may make a great deal: Stop ends it here too.
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("stopped"));
        }
        let at = self.written.at.load(Ordering::Relaxed);
        if let Err(e) = write_all_at(&self.file, at, data) {
            let kind = e.kind();
            *self.written.failed.lock().unwrap() = Some(e);
            return Err(kind.into());
        }
        self.written
            .at
            .store(at + data.len() as u64, Ordering::Relaxed);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Written {
    /// Why uncompressing stopped: the person, the disk, else the data itself, cut off or
    /// damaged on the way.
    fn why(&self, cancel: &CancellationToken) -> Error {
        if cancel.is_cancelled() {
            return Error::Cancelled;
        }
        match self.failed.lock().unwrap().take() {
            Some(e) => e.into(),
            None => Error::ShortBody,
        }
    }
}

/// Everything `body` brings, written to `file` from its start (uncompressed when it came
/// compressed, `coding`), at the download's speed limits.
pub(super) async fn single_stream(
    mut body: Body,
    coding: Option<Coding>,
    file: &Arc<File>,
    shared: &Arc<Shared>,
    opts: &Options,
    cancel: &CancellationToken,
) -> Result<Came, Error> {
    shared.conn(0, |c| c.status = ConnStatus::Receiving);
    // One of the connections its host counts (`crate::hosts`).
    let host = shared.seen.get().and_then(|s| s.last());
    let host = host.and_then(|u| u.host_str().map(str::to_owned));
    let limits = opts.host_limits.as_ref().zip(host);
    let _of_its_host = limits.map(|(l, h)| l.hold(&h, shared.number()));
    let expected = body.len();
    // Compressed data has an end of its own.
    let tells_its_end = body.tells_its_end() || coding.is_some();
    let written = Arc::new(Written::default());
    let mut unpack = coding.map(|c| {
        let part = PartFile {
            file: file.clone(),
            written: written.clone(),
            cancel: cancel.clone(),
        };
        Unpack::new(c, part)
    });
    let mut received = 0u64;
    let mut kept = false;
    loop {
        let next = tokio::select! {
            // Looked at first: a quick stream always has more.
            biased;
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            _ = shared.enough.cancelled(), if received > 0 => {
                kept = true;
                break;
            }
            n = body.chunk() => n,
        };
        let Some(chunk) = next? else { break };
        // Stop ends a limiter's wait too (under a low limit it is seconds long).
        let paid = async {
            shared.limiter.acquire(chunk.len() as u64).await;
            for l in opts.shared_limits() {
                l.acquire(chunk.len() as u64).await;
            }
        };
        tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            _ = paid => {}
        }
        let at = received;
        received += chunk.len() as u64;
        let pos = match unpack.take() {
            None => {
                let f = file.clone();
                tokio::task::spawn_blocking(move || write_all_at(&f, at, &chunk))
                    .await
                    .expect("writer panicked")?;
                received
            }
            Some(mut u) => {
                let (u, done) = tokio::task::spawn_blocking(move || {
                    let done = u.push(&chunk);
                    (u, done)
                })
                .await
                .expect("writer panicked");
                done.map_err(|_| written.why(cancel))?;
                unpack = Some(u);
                written.at.load(Ordering::Relaxed)
            }
        };
        let mut v = shared.view.lock().unwrap();
        v.downloaded = pos;
        if let Some(c) = v.connections.first_mut() {
            c.downloaded = pos;
        }
    }
    if kept {
        // What was compressed on its way has its last bytes still in the unpacking: not kept.
        let size = match unpack {
            None => received,
            Some(_) => written.at.load(Ordering::Relaxed),
        };
        shared.event(format!(
            "Ended as you asked: what had come is kept ({})",
            disk::human(size)
        ));
        return Ok(Came {
            size,
            unsure: false,
            kept,
        });
    }
    if expected.is_some_and(|e| e != received) {
        return Err(Error::ShortBody);
    }
    // Its end as the protocol says it: an FTP server that wouldn't say the size (no SIZE) tells
    // only on its control connection whether the transfer was whole (226) or cut off (426, 451),
    // the data connection closing the same either way.
    let whole = tokio::time::timeout(opts.read_timeout, body.done(true))
        .await
        .unwrap_or(false);
    if expected.is_none() && !whole {
        return Err(Error::ShortBody);
    }
    let size = match unpack {
        None => received,
        Some(u) => {
            tokio::task::spawn_blocking(move || u.end())
                .await
                .expect("writer panicked")
                .map_err(|_| written.why(cancel))?;
            written.at.load(Ordering::Relaxed)
        }
    };
    {
        let mut v = shared.view.lock().unwrap();
        v.downloaded = size;
        if let Some(c) = v.connections.first_mut() {
            c.downloaded = size;
            c.status = ConnStatus::Finished;
        }
    }
    Ok(Came {
        size,
        unsure: !tells_its_end,
        kept,
    })
}

/// Whether an HTTP answer says where it ends, so that one cut off shows as an error: by its
/// length, its chunks, or HTTP/2's own frames. Else its end is the connection's.
pub(crate) fn tells_its_end(version: Version, h: &HeaderMap, len: Option<u64>) -> bool {
    len.is_some()
        || version >= Version::HTTP_2
        || header_str(h, header::TRANSFER_ENCODING)
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
}

/// What the server says of a file that ended without a word (`confirm_end`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// There is nothing after it.
    Whole,
    /// There is more of it.
    CutShort,
    Unknown,
}

/// What an answer to "the byte after the last one that came" says of a file of `size` bytes.
fn end_by(head: &Head, size: u64) -> End {
    let by_total = |total: u64| match total.cmp(&size) {
        std::cmp::Ordering::Equal => End::Whole,
        std::cmp::Ordering::Greater => End::CutShort,
        // Another file, or a page about it.
        std::cmp::Ordering::Less => End::Unknown,
    };
    match head.status {
        // No such byte: the file ends before it (`Content-Range: bytes */SIZE` says where).
        StatusCode::RANGE_NOT_SATISFIABLE => header_str(&head.headers, header::CONTENT_RANGE)
            .and_then(|v| v.rsplit('/').next()?.trim().parse().ok())
            .map_or(End::Whole, by_total),
        StatusCode::PARTIAL_CONTENT => match parse_content_range(&head.headers) {
            Ok((start, ..)) if start == size => End::CutShort,
            _ => End::Unknown,
        },
        // No ranges: its length, if it gives one this time.
        StatusCode::OK => head.len.map_or(End::Unknown, by_total),
        _ => End::Unknown,
    }
}

/// Whether the file that came without a length, `size` bytes of it, is whole: the server is asked
/// once for the byte after its last one. A form is never sent again for it.
pub(super) async fn confirm_end(
    client: &Client,
    browser: Option<&crate::browserlike::Browser>,
    target: (&Url, &HeaderMap, Option<&Bytes>),
    size: u64,
    opts: &Options,
    cancel: &CancellationToken,
) -> Result<End, Error> {
    let (url, headers, post) = target;
    if post.is_some() {
        return Ok(End::Unknown);
    }
    let mut headers = headers.clone();
    headers.insert(header::RANGE, range_value(size, 1));
    let asked = async {
        Ok(match browser {
            Some(b) => b.get(0, url.clone(), headers, true, cancel).await?.0,
            None => Head::of(
                &build(client, url.clone(), None, &headers, opts.site_agent())
                    .send()
                    .await?,
            ),
        })
    };
    let wait = opts.read_timeout;
    cancellable(cancel, async {
        Ok(match tokio::time::timeout(wait, asked).await {
            Ok(Ok(head)) => end_by(&head, size),
            Ok(Err(Error::Cancelled)) => return Err(Error::Cancelled),
            Ok(Err(_)) | Err(_) => End::Unknown,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(status: u16, pairs: &[(&'static str, &'static str)], len: Option<u64>) -> Head {
        let mut headers = HeaderMap::new();
        for (k, v) in pairs {
            headers.insert(*k, HeaderValue::from_static(v));
        }
        Head {
            status: StatusCode::from_u16(status).unwrap(),
            headers,
            url: "http://h.test/f".parse().unwrap(),
            len,
        }
    }

    #[test]
    fn an_answer_that_ends_with_its_connection_is_told() {
        let none = HeaderMap::new();
        assert!(!tells_its_end(Version::HTTP_11, &none, None));
        assert!(!tells_its_end(Version::HTTP_10, &none, None));
        assert!(tells_its_end(Version::HTTP_11, &none, Some(0)));
        assert!(tells_its_end(Version::HTTP_2, &none, None));
        let chunked = head(200, &[("transfer-encoding", "Chunked")], None).headers;
        assert!(tells_its_end(Version::HTTP_11, &chunked, None));
    }

    #[test]
    fn the_byte_after_the_last_says_whether_a_file_is_whole() {
        let range = |v| [("content-range", v)];
        let of = |status, pairs: &[(&'static str, &'static str)], len| {
            end_by(&head(status, pairs, len), 1000)
        };
        assert_eq!(of(416, &range("bytes */1000"), Some(0)), End::Whole);
        assert_eq!(of(416, &[], Some(0)), End::Whole);
        assert_eq!(of(416, &range("bytes */5000"), Some(0)), End::CutShort);
        assert_eq!(
            of(206, &range("bytes 1000-1000/5000"), Some(1)),
            End::CutShort
        );
        assert_eq!(of(206, &range("bytes 0-0/5000"), Some(1)), End::Unknown);
        assert_eq!(of(200, &[], Some(1000)), End::Whole);
        assert_eq!(of(200, &[], Some(5000)), End::CutShort);
        assert_eq!(of(200, &[], Some(10)), End::Unknown);
        assert_eq!(of(200, &[], None), End::Unknown);
        assert_eq!(of(404, &[], Some(1000)), End::Unknown);
    }
}
