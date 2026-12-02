//! A download's file for a paired device (`GET /api/file/{id}`): DDM's phone app plays a video or
//! a song from the computer without copying it first. The app says where the download's file is
//! (`query: "file"`, [`mdm_ipc::api::FileAnswer`]): only a download in its list, never a path the
//! device gives, and never a path in the answer, only the bytes.
//!
//! One range at a time (seeking): 206 with `Content-Range`, 416 past the end, `If-Range` for a
//! finished file. A download still running is given as far as its main server's bytes have come
//! (`mdm_engine::sharing`: what other servers sent is checked before it is passed on), and the
//! rest as it comes: the answer waits for it, as a player buffering does, and is cut short when
//! nothing comes for a while (paused, failed), so the player asks again. Once the download is
//! complete, the same answer goes on from the finished file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;

use super::{Paired, S, error};
use crate::{Inner, sent};

/// The bytes read from the disk at once.
const CHUNK: usize = 256 << 10;
/// A running download that gives nothing new for this long ends its answer (cut short).
const STALL: Duration = Duration::from_secs(30);
/// How often a running download is looked at again while it has nothing new.
const POLL: Duration = Duration::from_millis(200);
/// How often the app is asked again where a download that stopped running is.
const ASK_EVERY: Duration = Duration::from_secs(2);

/// Where a download's file is, as the app says.
enum Where {
    Finished(PathBuf),
    Running(PathBuf),
}

/// The app's answer for download `id`: its file's name, size, and where it is; an error answer
/// (404 with the app's code) when it has nothing to read.
async fn locate(inner: &Inner, id: u64) -> Result<(String, Option<u64>, Where), Box<Response>> {
    let cmd = mdm_ipc::Command {
        query: Some("file".into()),
        ids: vec![id],
        ..Default::default()
    };
    let Some(answer) = super::ask_app(inner, cmd).await else {
        return Err(Box::new(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "no-answer",
        )));
    };
    match mdm_ipc::api::parse::<mdm_ipc::api::FileAnswer>(&answer) {
        Ok(Ok(f)) => match (f.path, f.part) {
            (Some(p), _) => Ok((f.file, f.size, Where::Finished(p.into()))),
            (None, Some(p)) => Ok((f.file, f.size, Where::Running(p.into()))),
            (None, None) => Err(Box::new(error(StatusCode::NOT_FOUND, "not-ready"))),
        },
        Ok(Err(e)) => {
            let code = e.code.unwrap_or_else(|| "not-found".into());
            Err(Box::new(error(StatusCode::NOT_FOUND, &code)))
        }
        Err(_) => Err(Box::new(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "no-answer",
        ))),
    }
}

pub(super) async fn file(
    s: S,
    _: Paired,
    extract::Path(id): extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(id) = id.trim().parse::<u64>() else {
        return error(StatusCode::NOT_FOUND, "no-such-download");
    };
    let (name, size, at) = match locate(&s.inner, id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    match at {
        Where::Finished(path) => serve(&path, &name, &headers, sent::inline(&name)).await,
        Where::Running(part) => running(s.0.clone(), id, part, &name, size, &headers),
    }
}

/// The part of a file of `size` bytes the request asks for: (status, first byte, length), or the
/// 416 answer.
fn part_asked(
    headers: &HeaderMap,
    size: u64,
    current: bool,
) -> Result<(StatusCode, u64, u64), Box<Response>> {
    let asked = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let range = if current {
        sent::range(asked, size)
    } else {
        None
    };
    match range {
        None => Ok((StatusCode::OK, 0, size)),
        Some(Ok((a, b))) => Ok((StatusCode::PARTIAL_CONTENT, a, b - a + 1)),
        Some(Err(())) => {
            let mut res = error(StatusCode::RANGE_NOT_SATISFIABLE, "bad-range");
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
                res.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            Err(Box::new(res))
        }
    }
}

/// The headers every file answer has: its type, length, range, how it is saved.
fn headed(
    mut res: Response,
    name: &str,
    status: StatusCode,
    at: u64,
    len: u64,
    size: u64,
    disposition: String,
) -> Response {
    *res.status_mut() = status;
    let h = res.headers_mut();
    let mut set = |n: header::HeaderName, v: String| {
        if let Ok(v) = HeaderValue::from_str(&v) {
            h.insert(n, v);
        }
    };
    set(header::CONTENT_TYPE, sent::media_type(name).into());
    set(header::CONTENT_LENGTH, len.to_string());
    set(header::CONTENT_DISPOSITION, disposition);
    set(header::ACCEPT_RANGES, "bytes".into());
    if status == StatusCode::PARTIAL_CONTENT {
        set(
            header::CONTENT_RANGE,
            format!("bytes {at}-{}/{size}", at + len - 1),
        );
    }
    res
}

/// A file on the disk (`name` for its type), whole or the part `Range` asks for, unless
/// `If-Range` says it changed since the player began; 404 when it isn't there.
pub(super) async fn serve(
    path: &Path,
    name: &str,
    headers: &HeaderMap,
    disposition: String,
) -> Response {
    let Ok(mut f) = tokio::fs::File::open(path).await else {
        return error(StatusCode::NOT_FOUND, "gone");
    };
    let Ok(meta) = f.metadata().await else {
        return error(StatusCode::NOT_FOUND, "gone");
    };
    if !meta.is_file() {
        return error(StatusCode::NOT_FOUND, "gone");
    }
    let size = meta.len();
    let tag = sent::etag(&meta);
    let current = headers
        .get(header::IF_RANGE)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|v| v.trim() == tag);
    let (status, at, len) = match part_asked(headers, size, current) {
        Ok(x) => x,
        Err(r) => return *r,
    };
    if at > 0 {
        use tokio::io::AsyncSeekExt;
        if f.seek(std::io::SeekFrom::Start(at)).await.is_err() {
            return error(StatusCode::NOT_FOUND, "gone");
        }
    }
    use tokio::io::AsyncReadExt;
    let stream = tokio_util::io::ReaderStream::with_capacity(f.take(len), CHUNK);
    let mut res = headed(
        Response::new(Body::from_stream(stream)),
        name,
        status,
        at,
        len,
        size,
        disposition,
    );
    if let Ok(v) = HeaderValue::from_str(&tag) {
        res.headers_mut().insert(header::ETAG, v);
    }
    res
}

/// A download under way: its size as its download knows it, the part asked for as it comes.
fn running(
    s: Arc<super::State>,
    id: u64,
    part: PathBuf,
    name: &str,
    size: Option<u64>,
    headers: &HeaderMap,
) -> Response {
    let Some(r) = mdm_engine::sharing::of(&part) else {
        // Paused, or a download whose bytes aren't read as they come (a torrent, a video
        // being fetched by yt-dlp): its file once it is finished.
        return error(StatusCode::NOT_FOUND, "not-ready");
    };
    let size = Some(r.facts().size)
        .filter(|s| *s > 0)
        .or(size)
        .unwrap_or(0);
    drop(r);
    if size == 0 {
        return error(StatusCode::NOT_FOUND, "not-ready");
    }
    let (status, at, len) = match part_asked(headers, size, true) {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let live = Live {
        inner: s.inner.clone(),
        id,
        part,
        size,
        finished: None,
        at,
        end: at + len,
        last: Instant::now(),
        asked: Instant::now(),
    };
    let body = Body::from_stream(futures::stream::unfold(live, Live::step));
    headed(
        Response::new(body),
        name,
        status,
        at,
        len,
        size,
        sent::inline(name),
    )
}

/// A running download's bytes as they come.
struct Live {
    inner: Arc<Inner>,
    id: u64,
    /// Its `.ddm.part`, and the finished file once it is complete.
    part: PathBuf,
    size: u64,
    finished: Option<tokio::fs::File>,
    /// The next byte to give, and the end of the part asked for (excluded).
    at: u64,
    end: u64,
    /// When bytes came last, and when the app was last asked where the download is.
    last: Instant,
    asked: Instant,
}

impl Live {
    /// The next bytes, waiting for them; an error cuts the answer short (nothing came for
    /// [`STALL`], or the file can't be read).
    async fn step(mut self) -> Option<(std::io::Result<Bytes>, Live)> {
        if self.at >= self.end {
            return None;
        }
        loop {
            match self.next().await {
                Ok(Some(b)) => {
                    self.at += b.len() as u64;
                    self.last = Instant::now();
                    return Some((Ok(b), self));
                }
                Ok(None) if self.last.elapsed() < STALL => tokio::time::sleep(POLL).await,
                Ok(None) => {
                    self.at = self.end;
                    let e = std::io::Error::new(std::io::ErrorKind::TimedOut, "no new bytes");
                    return Some((Err(e), self));
                }
                Err(e) => {
                    self.at = self.end;
                    return Some((Err(e), self));
                }
            }
        }
    }

    /// The bytes there are now at `at`: None while there are none yet.
    async fn next(&mut self) -> std::io::Result<Option<Bytes>> {
        let want = CHUNK.min((self.end - self.at) as usize);
        if self.finished.is_some() {
            return self.read_finished(want).await;
        }
        if let Some(r) = mdm_engine::sharing::of(&self.part) {
            let at = self.at;
            let Some(&(_, held_end)) = r.held().iter().find(|(a, b)| *a <= at && at < *b) else {
                return Ok(None);
            };
            let n = want.min((held_end - at) as usize);
            let bytes = tokio::task::spawn_blocking(move || r.read(at, n))
                .await
                .map_err(std::io::Error::other)??;
            return Ok((!bytes.is_empty()).then(|| bytes.into()));
        }
        // It stopped running: finished (the file in its place), paused or failed. The app is
        // asked again now and then.
        if self.asked.elapsed() < ASK_EVERY {
            return Ok(None);
        }
        self.asked = Instant::now();
        if let Ok((_, _, Where::Finished(path))) = locate(&self.inner, self.id).await {
            use tokio::io::AsyncSeekExt;
            let mut f = tokio::fs::File::open(&path).await?;
            // The same file, at its size: else the answer can't go on.
            if f.metadata().await?.len() != self.size {
                return Err(std::io::Error::other("the file changed"));
            }
            f.seek(std::io::SeekFrom::Start(self.at)).await?;
            self.finished = Some(f);
            return self.read_finished(want).await;
        }
        Ok(None)
    }

    /// Up to `want` bytes of the finished file, from where the answer is.
    async fn read_finished(&mut self, want: usize) -> std::io::Result<Option<Bytes>> {
        use tokio::io::AsyncReadExt;
        let Some(f) = &mut self.finished else {
            return Ok(None);
        };
        let mut buf = vec![0u8; want];
        let n = f.read(&mut buf).await?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf.truncate(n);
        Ok(Some(buf.into()))
    }
}
