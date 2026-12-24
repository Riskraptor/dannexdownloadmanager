//! DDM's loopback server for a torrent still downloading: any file of it (its videos, sounds and
//! subtitles), with HTTP ranges, read from librqbit as its pieces arrive (`Torrents::stream`:
//! seeking moves the pieces it asks for first). Only on 127.0.0.1, at a free port, behind a random
//! token: anything else is "not found". One server per player; it stops with the player, or with
//! DDM.

use std::collections::HashMap;
use std::io::SeekFrom;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;
use tokio_util::sync::CancellationToken;

/// What a file being played is read from: the torrent session's stream, a download's part file
/// (`web`), a debrid service's link, or anything that can open a file by its index (the tests).
pub trait Files: Send + Sync + 'static {
    /// The file at `index`, from its start, as its pieces come.
    fn open(&self, index: usize) -> futures_like::BoxFuture<std::io::Result<Box<dyn Stream>>>;

    /// How file `index` comes, for the words under the sign of a wait and the parts on the
    /// seek bar. None: nothing is said of it.
    fn coming(&self, _index: usize) -> Option<Coming> {
        None
    }

    /// File `index` on the disk, once it is all there.
    fn whole(&self, _index: usize) -> Option<std::path::PathBuf> {
        None
    }
}

/// How a file comes while it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Coming {
    pub size: u64,
    /// Its parts that are there, `[from, to)` in bytes, in order.
    pub parts: Vec<(u64, u64)>,
    /// Bytes a second.
    pub rate: f64,
    /// It comes from its start to its end only, wherever the player goes.
    pub in_order: bool,
    /// Why nothing comes, in words, when that is known.
    pub why: Option<String>,
}

/// A seekable reader of one file.
pub trait Stream: tokio::io::AsyncRead + tokio::io::AsyncSeek + Send + Unpin {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncSeek + Send + Unpin> Stream for T {}

/// A boxed future without another crate.
pub mod futures_like {
    pub type BoxFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;
}

/// The torrent session's files of one torrent.
pub struct TorrentFiles {
    pub torrents: Arc<mdm_torrent::Torrents>,
    pub hash: String,
}

/// The torrent streams the players may hold at once, every player together. librqbit's stream
/// holds one of the session's blocking permits for as long as it lives, and the session writes
/// each piece that comes under the same permits: with all of them held by streams waiting for
/// pieces, no piece could be written, and nothing would ever come. Half of them at most
/// (`mdm_torrent::BLOCKING_PERMITS`, 24: twelve streams), the other half for the writes.
pub(super) static STREAMS: tokio::sync::Semaphore =
    tokio::sync::Semaphore::const_new(mdm_torrent::BLOCKING_PERMITS / 2);

/// A stream with its place among [`STREAMS`], given back when it goes.
struct Held {
    inner: Box<dyn Stream>,
    _permit: tokio::sync::SemaphorePermit<'static>,
}

impl tokio::io::AsyncRead for Held {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl tokio::io::AsyncSeek for Held {
    fn start_seek(mut self: std::pin::Pin<&mut Self>, pos: SeekFrom) -> std::io::Result<()> {
        std::pin::Pin::new(&mut self.inner).start_seek(pos)
    }

    fn poll_complete(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<u64>> {
        std::pin::Pin::new(&mut self.inner).poll_complete(cx)
    }
}

/// Open torrent file `index` as a stream, once a place among [`STREAMS`] is free.
pub async fn torrent_stream(
    t: &mdm_torrent::Torrents,
    hash: &str,
    index: usize,
) -> std::io::Result<Box<dyn Stream>> {
    let permit = STREAMS
        .acquire()
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let inner = t
        .stream(hash, index)
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(Box::new(Held {
        inner: Box::new(inner),
        _permit: permit,
    }))
}

impl Files for TorrentFiles {
    fn open(&self, index: usize) -> futures_like::BoxFuture<std::io::Result<Box<dyn Stream>>> {
        let (t, hash) = (self.torrents.clone(), self.hash.clone());
        Box::pin(async move { torrent_stream(&t, &hash, index).await })
    }
}

/// What a page in the web browser shows (the fallback when the player can't be had): its title,
/// its line under the player, and the file it plays.
#[derive(Clone)]
pub struct Page {
    pub title: String,
    pub line: String,
    pub index: usize,
    pub name: String,
}

#[derive(Clone)]
struct Shared {
    files: Arc<dyn Files>,
    /// Each file's name and whether it is padding (never served), by index.
    names: Arc<Vec<(String, bool)>>,
    token: String,
    page: Option<Page>,
    /// Every answer's stream ends with it (the server stopped: its connections close at once,
    /// not when their next piece comes).
    root: CancellationToken,
    /// Each file's newest answer: a new request for a file ends the one before it (a player
    /// reads a file over one connection at a time; after a seek, the stream at the old place
    /// would keep its pieces asked for first until its next piece came and its write failed).
    newest: Arc<Mutex<HashMap<usize, CancellationToken>>>,
    places: Places,
    /// [`Tuning::one_reader`]: end the answer before for the same file.
    one_reader: bool,
}

/// The byte each file was last read from, by its index: where the player went in it.
#[derive(Clone, Default)]
pub struct Places(Arc<Mutex<HashMap<usize, u64>>>);

impl Places {
    pub fn of(&self, index: usize) -> Option<u64> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&index)
            .copied()
    }

    fn set(&self, index: usize, from: u64) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(index, from);
    }
}

/// What the server does to be fast (all of it in the app; the speed tests turn parts off to
/// measure them).
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// A new request for a file ends the answer before it, its pieces no longer asked for first.
    pub one_reader: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { one_reader: true }
    }
}

/// A running server; dropped (or [`Server::stop`]), it stops, its open streams with it.
pub struct Server {
    /// `http://127.0.0.1:<port>/<token>`.
    base: String,
    task: tokio::task::JoinHandle<()>,
    root: CancellationToken,
    places: Places,
}

/// A file's stream that ends (as if the file ended there) once `cancelled` is: its librqbit
/// stream is dropped then, and the pieces it asked for first with it.
struct Ending {
    inner: Box<dyn Stream>,
    cancelled: std::pin::Pin<Box<tokio_util::sync::WaitForCancellationFutureOwned>>,
}

impl tokio::io::AsyncRead for Ending {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        use std::future::Future;
        if self.cancelled.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(Ok(()));
        }
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl Server {
    /// The address of file `index` (`name` ends it, for the player's display and its guess of a
    /// subtitle's language: "Movie.en.srt").
    pub fn url(&self, index: usize, name: &str) -> String {
        format!("{}/{index}/{}", self.base, encode(name))
    }

    /// The web page that plays `Page::index` (the browser fallback).
    pub fn page_url(&self) -> String {
        format!("{}/page", self.base)
    }

    /// Where each file is read from, kept up to date.
    pub fn places(&self) -> Places {
        self.places.clone()
    }

    /// Its token (the tests ask with another).
    #[cfg(test)]
    pub fn token(&self) -> &str {
        self.base.rsplit('/').next().unwrap_or_default()
    }

    pub fn stop(&self) {
        self.root.cancel();
        self.task.abort();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Letters, digits and `.-_~` as they are; everything else percent-encoded (a name's dots stay,
/// so the player still sees its extension and language).
const NAME: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

pub fn encode(name: &str) -> String {
    utf8_percent_encode(name, NAME).to_string()
}

/// Start a server for `files` (named, by index, as `names`; padding never served) on 127.0.0.1
/// at a free port, with a new random token. Called from the window's thread: the listener is made
/// inside `rt`'s context (outside it, Tokio's `from_std` panics).
pub fn start(
    rt: &tokio::runtime::Handle,
    files: Arc<dyn Files>,
    names: Vec<(String, bool)>,
    page: Option<Page>,
    tuning: Tuning,
) -> std::io::Result<Server> {
    let (listener, address) = loopback_listener(rt)?;
    let token = hex::encode(rand::random::<[u8; 24]>());
    let root = CancellationToken::new();
    let places = Places::default();
    let state = Shared {
        files,
        names: Arc::new(names),
        token: token.clone(),
        page,
        root: root.clone(),
        newest: Arc::default(),
        places: places.clone(),
        one_reader: tuning.one_reader,
    };
    let app = Router::new()
        .route("/{token}/page", get(page_route))
        .route("/{token}/{index}/{name}", get(media))
        .with_state(state);
    let task = rt.spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::warn!("player: the stream's server stopped: {e}");
        }
    });
    Ok(Server {
        base: format!("http://{address}/{token}"),
        task,
        root,
        places,
    })
}

/// A listener on 127.0.0.1 at a free port, registered with `rt`'s reactor.
pub(super) fn loopback_listener(
    rt: &tokio::runtime::Handle,
) -> std::io::Result<(tokio::net::TcpListener, SocketAddr)> {
    let listener =
        std::net::TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?;
    let _in_runtime = rt.enter();
    Ok((tokio::net::TcpListener::from_std(listener)?, address))
}

/// `s` for HTML text and attributes.
pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

async fn page_route(State(s): State<Shared>, Path(token): Path<String>) -> Response {
    let Some(page) = s.page.as_ref().filter(|_| token == s.token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let tag = if browser_mime(&page.name).is_some_and(|m| m.starts_with("audio/")) {
        "audio"
    } else {
        "video"
    };
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>{}</title><style>body{{margin:0;background:#101216;color:#eee;font:16px system-ui;display:grid;place-items:center;min-height:100vh}}main{{width:min(96vw,1000px)}}video,audio{{width:100%;max-height:90vh}}p{{color:#b9c0ca}}</style><main><{tag} controls autoplay src='/{}/{}/{}'></{tag}><p>{}</p></main>",
        escape(&page.title),
        s.token,
        page.index,
        encode(&page.name),
        escape(&page.line)
    ))
    .into_response()
}

async fn media(
    State(s): State<Shared>,
    Path((token, index, _name)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    if token != s.token {
        return Err(StatusCode::NOT_FOUND);
    }
    let index: usize = index.parse().map_err(|_| StatusCode::NOT_FOUND)?;
    let (name, padding) = s.names.get(index).ok_or(StatusCode::NOT_FOUND)?;
    if *padding {
        return Err(StatusCode::NOT_FOUND);
    }
    // This answer ends with the server, and (one reader a file) when the next request for the
    // same file comes: the one before ends now, before this one takes its place among the
    // streams (`STREAMS`).
    let mine = s.root.child_token();
    if s.one_reader
        && let Some(before) = s
            .newest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(index, mine.clone())
    {
        before.cancel();
    }
    let mut stream = s.files.open(index).await.map_err(|e| {
        tracing::debug!("player: file {index} couldn't be opened: {e}");
        StatusCode::NOT_FOUND
    })?;
    let length = stream
        .seek(SeekFrom::End(0))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let (start, end) =
        range(headers.get(header::RANGE), length).ok_or(StatusCode::RANGE_NOT_SATISFIABLE)?;
    s.places.set(index, start);
    stream
        .seek(SeekFrom::Start(start))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let partial = headers.contains_key(header::RANGE);
    let reader = Ending {
        inner: stream,
        cancelled: Box::pin(mine.cancelled_owned()),
    };
    let mut response = Response::new(Body::from_stream(ReaderStream::with_capacity(
        reader.take(end - start),
        65_536,
    )));
    *response.status_mut() = if partial {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let h = response.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime(name)));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&(end - start).to_string())
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    );
    if partial {
        h.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {start}-{}/{}", end - 1, length))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
        );
    }
    Ok(response)
}

/// The bytes asked for, `start..end` (end exclusive), within the file (RFC 9110 §14.1.2): a last
/// byte past the end is the end; `bytes=-N` is the last N bytes. None: nothing of it can be sent.
pub(super) fn range(value: Option<&HeaderValue>, length: u64) -> Option<(u64, u64)> {
    let Some(value) = value else {
        return Some((0, length));
    };
    let value = value.to_str().ok()?.trim().strip_prefix("bytes=")?;
    // One range only (a player asks for one); several would need a multipart answer.
    let (start, end) = value.split_once('-')?;
    let (start, end) = if start.trim().is_empty() {
        let suffix = end.trim().parse::<u64>().ok()?;
        (length.saturating_sub(suffix), length)
    } else {
        let start = start.trim().parse::<u64>().ok()?;
        let end = if end.trim().is_empty() {
            length
        } else {
            end.trim()
                .parse::<u64>()
                .ok()?
                .saturating_add(1)
                .min(length)
        };
        (start, end)
    };
    (start < end).then_some((start, end))
}

fn extension(name: &str) -> String {
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// The type a web browser plays natively, or None (the browser fallback is only for these).
pub fn browser_mime(name: &str) -> Option<&'static str> {
    Some(match extension(name).as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        _ => return None,
    })
}

/// A file's content type (the player reads the content itself; this is a hint).
fn mime(name: &str) -> &'static str {
    if let Some(m) = browser_mime(name) {
        return m;
    }
    match extension(name).as_str() {
        "mkv" | "mka" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "srt" => "application/x-subrip",
        "vtt" => "text/vtt",
        "ass" | "ssa" => "text/x-ssa",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_checked_and_made_exclusive() {
        let r = |v: &'static str| range(Some(&HeaderValue::from_static(v)), 100);
        assert_eq!(range(None, 100), Some((0, 100)));
        assert_eq!(r("bytes=4-9"), Some((4, 10)));
        assert_eq!(r("bytes=4-"), Some((4, 100)));
        assert_eq!(r("bytes=100-"), None);
        // A last byte past the end is the end; the last N bytes.
        assert_eq!(r("bytes=90-5000"), Some((90, 100)));
        assert_eq!(r("bytes=-10"), Some((90, 100)));
        assert_eq!(r("bytes=-500"), Some((0, 100)));
        assert_eq!(r("bytes=-0"), None);
        assert_eq!(r("items=0-5"), None);
        // A file of several GB.
        let big = 7 * 1024 * 1024 * 1024u64 + 3;
        assert_eq!(
            range(Some(&HeaderValue::from_static("bytes=7516192768-")), big),
            Some((7_516_192_768, big))
        );
        assert_eq!(escape("<a&'\">"), "&lt;a&amp;&#39;&quot;&gt;");
    }

    #[test]
    fn names_keep_their_dots_and_types_follow_them() {
        assert_eq!(encode("Show S01E01.en.srt"), "Show%20S01E01.en.srt");
        assert_eq!(encode("a/b?c#d"), "a%2Fb%3Fc%23d");
        assert_eq!(encode("Été.mkv"), "%C3%89t%C3%A9.mkv");
        assert_eq!(mime("x.MKV"), "video/x-matroska");
        assert_eq!(mime("x.srt"), "application/x-subrip");
        assert_eq!(mime("x.mp4"), "video/mp4");
        assert_eq!(mime("x.bin"), "application/octet-stream");
        assert_eq!(browser_mime("x.mkv"), None);
        assert_eq!(browser_mime("x.webm"), Some("video/webm"));
    }

    /// Files in memory, by index (the session's stream in the app).
    struct Memory(Vec<Vec<u8>>);

    impl Files for Memory {
        fn open(&self, index: usize) -> futures_like::BoxFuture<std::io::Result<Box<dyn Stream>>> {
            let data = self.0.get(index).cloned();
            Box::pin(async move {
                data.map(|d| Box::new(std::io::Cursor::new(d)) as Box<dyn Stream>)
                    .ok_or_else(|| std::io::Error::other("no such file"))
            })
        }
    }

    /// One request on `addr` (HTTP/1.1, one connection): its status line, headers and body.
    fn get(addr: &str, path: &str, range: Option<&str>) -> (u16, String, Vec<u8>) {
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(addr).unwrap();
        let range = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
        write!(
            c,
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\n{range}Connection: close\r\n\r\n"
        )
        .unwrap();
        let mut all = Vec::new();
        c.read_to_end(&mut all).unwrap();
        let split = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&all[..split]).into_owned();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head, all[split + 4..].to_vec())
    }

    /// Several files of one torrent, any of them by index, with ranges; subtitles too; a wrong
    /// token, a padding file or an index out of range is "not found"; stopped, it answers no more.
    #[test]
    fn the_server_streams_any_file_with_ranges_behind_its_token() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let video: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let subs = b"1\n00:00:01,000 --> 00:00:02,000\nHello\n".to_vec();
        let files = Memory(vec![video.clone(), Vec::new(), subs.clone()]);
        let names = vec![
            ("Movie.mkv".to_owned(), false),
            ("_____padding_file_0".to_owned(), true),
            ("Movie.en.srt".to_owned(), false),
        ];
        let server = start(rt.handle(), Arc::new(files), names, None, Tuning::default()).unwrap();
        let url = server.url(0, "Movie.mkv");
        let rest = url.strip_prefix("http://").unwrap();
        let (addr, path) = rest.split_at(rest.find('/').unwrap());
        assert!(addr.starts_with("127.0.0.1:"), "{addr}");
        // The whole file.
        let (status, head, body) = get(addr, path, None);
        assert_eq!(status, 200, "{head}");
        assert_eq!(body, video);
        assert!(head.contains("accept-ranges: bytes"), "{head}");
        assert!(head.contains("video/x-matroska"), "{head}");
        // A range in the middle, and the end (a player reads a file's index there).
        let (status, head, body) = get(addr, path, Some("bytes=1000-1999"));
        assert_eq!(status, 206);
        assert_eq!(body, video[1000..2000]);
        assert!(
            head.contains("content-range: bytes 1000-1999/200000"),
            "{head}"
        );
        let (status, _, body) = get(addr, path, Some("bytes=-100"));
        assert_eq!(status, 206);
        assert_eq!(body, video[199_900..]);
        let (status, _, _) = get(addr, path, Some("bytes=200000-"));
        assert_eq!(status, 416);
        // The subtitles, by their own index.
        let sub_url = server.url(2, "Movie.en.srt");
        let sub_path = &sub_url[sub_url.find(addr).unwrap() + addr.len()..];
        let (status, head, body) = get(addr, sub_path, None);
        assert_eq!(status, 200);
        assert_eq!(body, subs);
        assert!(head.contains("application/x-subrip"), "{head}");
        // A wrong token, padding, an index out of range, the page (none given): not found.
        let wrong = path.replace(server.token(), &"0".repeat(48));
        assert_eq!(get(addr, &wrong, None).0, 404);
        let padding = path.replacen("/0/", "/1/", 1);
        assert_eq!(get(addr, &padding, None).0, 404);
        let beyond = path.replacen("/0/", "/9/", 1);
        assert_eq!(get(addr, &beyond, None).0, 404);
        let page = format!("/{}/page", server.token());
        assert_eq!(get(addr, &page, None).0, 404);
        // Stopped: nothing answers there any more.
        server.stop();
        drop(server);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let gone = std::net::TcpStream::connect(addr)
            .map(|mut c| {
                use std::io::{Read, Write};
                let _ = write!(c, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n");
                let mut b = [0u8; 16];
                c.read(&mut b).unwrap_or(0)
            })
            .unwrap_or(0);
        assert_eq!(gone, 0, "the server still answers");
    }

    /// A file whose pieces never come: its stream waits for ever (a torrent with no peer).
    struct Stalled;

    struct Never {
        pos: u64,
    }

    impl tokio::io::AsyncRead for Never {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Pending
        }
    }

    impl tokio::io::AsyncSeek for Never {
        fn start_seek(mut self: std::pin::Pin<&mut Self>, pos: SeekFrom) -> std::io::Result<()> {
            self.pos = match pos {
                SeekFrom::Start(p) => p,
                SeekFrom::End(e) => (1_000_000i64 + e) as u64,
                SeekFrom::Current(c) => (self.pos as i64 + c) as u64,
            };
            Ok(())
        }

        fn poll_complete(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<std::io::Result<u64>> {
            std::task::Poll::Ready(Ok(self.pos))
        }
    }

    impl Files for Stalled {
        fn open(&self, _index: usize) -> futures_like::BoxFuture<std::io::Result<Box<dyn Stream>>> {
            Box::pin(async { Ok(Box::new(Never { pos: 0 }) as Box<dyn Stream>) })
        }
    }

    /// Ask for `range` and read the answer's head: this returns once it came (the next question is
    /// then the newer one, however busy the computer). Then wait for its body: whether the server
    /// ended it within `wait`.
    fn ends_within(
        addr: &str,
        path: &str,
        range: &str,
        wait: std::time::Duration,
    ) -> std::sync::mpsc::Receiver<bool> {
        use std::io::{Read, Write};
        let (tx, rx) = std::sync::mpsc::channel();
        let mut c = std::net::TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(wait)).unwrap();
        write!(
            c,
            "GET {path} HTTP/1.1\r\nHost: x\r\nRange: {range}\r\n\r\n"
        )
        .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut one = [0u8; 1];
            c.read_exact(&mut one).unwrap();
            head.push(one[0]);
        }
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut ended = false;
            loop {
                match c.read(&mut buf) {
                    Ok(0) => {
                        ended = true;
                        break;
                    }
                    Ok(_) => continue,
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                        ended = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(ended);
        });
        rx
    }

    /// After a seek the player asks for the same file again: the answer before, still waiting for
    /// its pieces, ends at once (its stream let go, its pieces no longer first); stopping the
    /// server ends the one left, waiting or not.
    #[test]
    fn a_new_request_ends_the_one_before_and_stopping_ends_all() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let server = start(
            rt.handle(),
            Arc::new(Stalled),
            vec![("Movie.mkv".into(), false)],
            None,
            Tuning::default(),
        )
        .unwrap();
        let url = server.url(0, "Movie.mkv");
        let rest = url.strip_prefix("http://").unwrap();
        let (addr, path) = rest.split_at(rest.find('/').unwrap());
        let wait = std::time::Duration::from_secs(60);
        let first = ends_within(addr, path, "bytes=0-", wait);
        let second = ends_within(addr, path, "bytes=500000-", wait);
        assert!(first.recv().unwrap(), "the answer before still runs");
        server.stop();
        assert!(second.recv().unwrap(), "stopped, it still runs");
    }

    /// The listener is made from the window's thread, outside the runtime (2.0.0 panicked there:
    /// "there is no reactor running"), and answers on 127.0.0.1.
    #[test]
    fn the_player_listens_when_started_from_the_window_thread() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (listener, address) = loopback_listener(rt.handle()).unwrap();
        assert!(address.ip().is_loopback() && address.port() != 0);
        let accepted = rt.spawn(async move { listener.accept().await.map(|(_, from)| from) });
        let _client = std::net::TcpStream::connect(address).unwrap();
        let from = rt.block_on(accepted).unwrap().unwrap();
        assert!(from.ip().is_loopback());
    }

    /// The browser fallback's page plays the file it was made for, its texts escaped.
    #[test]
    fn the_browser_page_names_its_file() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let page = Page {
            title: "<Movie>".into(),
            line: "DDM & you".into(),
            index: 0,
            name: "Movie one.mp4".into(),
        };
        let server = start(
            rt.handle(),
            Arc::new(Memory(vec![b"x".to_vec()])),
            vec![("Movie one.mp4".into(), false)],
            Some(page),
            Tuning::default(),
        )
        .unwrap();
        let url = server.page_url();
        let rest = url.strip_prefix("http://").unwrap();
        let (addr, path) = rest.split_at(rest.find('/').unwrap());
        let (status, _, body) = get(addr, path, None);
        assert_eq!(status, 200);
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("<video controls autoplay"), "{body}");
        assert!(body.contains("/0/Movie%20one.mp4'"), "{body}");
        assert!(body.contains("&lt;Movie&gt;") && body.contains("DDM &amp; you"));
    }
}
