//! A streaming site as people meet one, played here so that DDM is never tested against a real
//! one: a player page that answers once (`/tube/_stream?id=ID`, then 404), whose HLS stream's
//! pieces live on another host (`localhost` for `127.0.0.1` and the other way round) under names
//! and types that lie (`s_12.jpg` served as `image/jpeg`, `.png`, `.html`), sometimes behind a
//! real picture's header, and whose network goes away for a while in the middle of a download.
//!
//! `GET /tube/_stream?id=ID&<params>` is the page (a `<video>` and `assets/stream.js`, which loads
//! the master playlist and the first pieces, as a player buffers); every other request of the
//! stream carries the same params:
//! - `GET /tube/{id}/index.m3u8` (or `index.png`, served as `image/png`: `disguise=png`) the master
//!   playlist: one variant, `video.m3u8`;
//! - `GET /tube/{id}/video.m3u8` its media playlist, the pieces' absolute addresses on the other
//!   host;
//! - `GET /tube/{id}/s_{i}.{jpg|png|html}` piece `i`: MPEG-TS (the lab's silent AAC, its PTS going
//!   on from piece to piece), served under the type its name says;
//! - `GET /tube/{id}/key.bin` the AES-128 key (`aes=1`).
//!
//! Params: `pieces=K` (12; at most 2000), `ext=jpg|png|html` (jpg), `prefix=png|jpg` (a picture's
//! header before each piece's bytes), `outage=N:SECS` (when piece N is first asked for, every piece
//! asked for in the next SECS seconds has its connection dropped: the network gone), `bad=N`
//! (piece N's first answer is a web page, 200 OK: "Access denied"), `expire=SECS` (the pieces'
//! addresses expire SECS seconds after the media playlist gave them: 403), `once=0` (the page
//! answers every time, not once), `manifest_once=1` (the playlists answer once, then 404: the
//! stream's addresses dead), `aes=1` (the pieces encrypted, IV their sequence numbers),
//! `key_once=1` (the key answers once, then 403), `slow_ms=N` (each piece answered N ms late),
//! `split=1` (the media playlist on the other host, a CDN's, its pieces back on the page's host,
//! the key on the page's host: a site whose key is behind its own session), `key_cookie=1` (the
//! key answers only a request with the page as its Referer and the site's `tubekey=1` cookie,
//! as a key behind a session or a bot check does; the page sets that cookie), `key_refuse=1` (the
//! key answers nobody: a key the player had before), `key_browser=1` (the key answers only a
//! browser's request, one with `Sec-Fetch-Mode`: a bot check that lets no program through),
//! `auth=TOKEN` (letters and digits: the playlists and the key answer only a request with
//! `Authorization: Bearer TOKEN`, which the page's player sends to its own host: a site whose
//! stream is behind a token its script holds, 401 to anyone else; answered `no-store`, so no
//! cache gives them without it), `key_player=1` (the key answers only a request with the header
//! its player's script adds to its key requests alone, `X-Tube-Player: lab`, and only once for
//! each read of the media playlist, `no-store`: a music site's key, answered to its player just
//! after it read the song's playlist, refused to anyone else and to a second ask, kept by no
//! cache), `key_elsewhere=1` (the playlist's key address, key.bin, answers no one; the page's
//! player asks for the key at another, kk.bin: a music site whose playlists all name one key
//! address while its player asks each song's own).
//!
//! And what servers do to pieces besides: `gone=N,N…` (those pieces are 404 for ever: lost on the
//! CDN while the others are there), `guard=1` or `guard=plain` (the pieces answer only a browser's
//! request, one with `Sec-Fetch-Mode`: a bot check, its 403 saying so or saying nothing),
//! `guard=all` (the playlists too), `gzip=key|quiet|list|pieces` (the key, the playlists or the
//! pieces sent compressed though nobody asked; `quiet`: the key, without saying so), `file=1` (the
//! pieces are parts of one file, all.ts, by `EXT-X-BYTERANGE`), `file=whole` (its server ignores
//! the ranges and sends it whole, 200), `file=short` (the first answer for each part is half of
//! it), `cut=N` (piece N's first answer stops in the middle, its length never said), `subs=1`
//! (subtitles in three languages, the last one's files gone: `stream_subs`), `words=MS` (their
//! lists come after so many ms).
//! Every answer allows any origin (the page's player fetches the other host's pieces).

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::streams::{SEGMENT_SECS, ts_segment};

/// A piece's length: a few hundred bytes of TS packets (the silent sound) and filler.
pub const PIECE_LEN: usize = 188 * 32;
/// The key of `aes=1`.
pub const TUBE_KEY: [u8; 16] = *b"ddm-lab-tube-key";
/// The most pieces a stream may have.
const MAX_PIECES: u32 = 2000;
/// `key_player`: the header the page's player adds to its key requests.
pub const PLAYER_HEADER: &str = "x-tube-player";

/// What one stream (one id) went through: the page served, the outage, the pieces answered
/// badly once, the playlists and key served.
#[derive(Default)]
struct Seen {
    page: bool,
    outage_from: Option<Instant>,
    bad_done: HashSet<u32>,
    cut_done: HashSet<u32>,
    /// `file=short`: the parts answered in half, by where they start.
    short_done: HashSet<usize>,
    masters: u32,
    playlists: u32,
    keys: u32,
    /// `key_player`: key answers left, one for each read of the media playlist.
    armed: u32,
}

/// `n` as it was, counted once more.
fn bump(n: &mut u32) -> u32 {
    let was = *n;
    *n += 1;
    was
}

/// Every id's, for this process (the tests give each run an id of its own).
static SEEN: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Default::default);

fn seen<T>(id: &str, f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut all = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    f(all.entry(id.to_owned()).or_default())
}

/// The params, as given (a bad query reads as none).
struct Params {
    raw: String,
    id: String,
    pieces: u32,
    ext: String,
    prefix: Option<String>,
    outage: Option<(u32, u64)>,
    bad: Option<u32>,
    expire: Option<u64>,
    once: bool,
    manifest_once: bool,
    aes: bool,
    key_once: bool,
    slow_ms: u64,
    words_ms: u64,
    split: bool,
    key_cookie: bool,
    key_refuse: bool,
    key_browser: bool,
    key_player: bool,
    key_elsewhere: bool,
    auth: Option<String>,
    gone: HashSet<u32>,
    /// `guard`, `gzip`, `file`: as given.
    guard: String,
    gzip: String,
    file: String,
    cut: Option<u32>,
}

impl Params {
    fn of(q: Option<String>, id: Option<&str>) -> Option<Params> {
        let raw = q.unwrap_or_default();
        let m: HashMap<String, String> = serde_urlencoded::from_str(&raw).unwrap_or_default();
        let id = id
            .map(str::to_owned)
            .or_else(|| m.get("id").cloned())
            .filter(|i| {
                !i.is_empty()
                    && i.len() <= 40
                    && i.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })?;
        let num = |k: &str| m.get(k).and_then(|v| v.parse::<u64>().ok());
        let flag = |k: &str, default: bool| {
            m.get(k)
                .and_then(|v| crate::faults::parse_flag(v))
                .unwrap_or(default)
        };
        let ext = match m.get("ext").map(String::as_str) {
            Some(e @ ("png" | "html" | "jpg" | "ts")) => e.to_owned(),
            _ => "jpg".to_owned(),
        };
        let outage = m.get("outage").and_then(|o| {
            let (n, secs) = o.split_once(':')?;
            Some((n.parse().ok()?, secs.parse().ok()?))
        });
        Some(Params {
            id,
            pieces: num("pieces").unwrap_or(12).clamp(1, u64::from(MAX_PIECES)) as u32,
            ext,
            prefix: m
                .get("prefix")
                .filter(|p| matches!(p.as_str(), "png" | "jpg"))
                .cloned(),
            outage,
            bad: num("bad").map(|n| n as u32),
            expire: num("expire"),
            once: flag("once", true),
            manifest_once: flag("manifest_once", false),
            aes: flag("aes", false),
            key_once: flag("key_once", false),
            split: flag("split", false),
            key_cookie: flag("key_cookie", false),
            key_refuse: flag("key_refuse", false),
            key_browser: flag("key_browser", false),
            key_player: flag("key_player", false),
            key_elsewhere: flag("key_elsewhere", false),
            slow_ms: num("slow_ms").unwrap_or(0).min(10_000),
            words_ms: num("words").unwrap_or(0).min(10_000),
            gone: m.get("gone").map_or_else(HashSet::new, |g| {
                g.split(',').filter_map(|n| n.parse().ok()).collect()
            }),
            guard: m.get("guard").cloned().unwrap_or_default(),
            gzip: m.get("gzip").cloned().unwrap_or_default(),
            file: m.get("file").cloned().unwrap_or_default(),
            cut: num("cut").map(|n| n as u32),
            auth: m
                .get("auth")
                .filter(|a| {
                    !a.is_empty() && a.len() <= 64 && a.chars().all(|c| c.is_ascii_alphanumeric())
                })
                .cloned(),
            raw,
        })
    }

    /// `auth`: does the request carry the site's token as its player sends it?
    fn authorized(&self, headers: &HeaderMap) -> bool {
        self.auth.as_ref().is_none_or(|token| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v == format!("Bearer {token}"))
        })
    }

    /// The query the stream's own addresses carry (the params, without `id` and `exp`).
    fn query(&self) -> String {
        let pairs: Vec<(String, String)> =
            serde_urlencoded::from_str(&self.raw).unwrap_or_default();
        let kept: Vec<(String, String)> = pairs
            .into_iter()
            .filter(|(k, _)| k != "id" && k != "exp")
            .collect();
        serde_urlencoded::to_string(kept).unwrap_or_default()
    }
}

/// Every answer: any origin may read it.
fn open(mut r: Response) -> Response {
    r.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    r
}

fn typed(ty: &'static str, body: impl Into<Body>) -> Response {
    open(([(header::CONTENT_TYPE, ty)], body.into()).into_response())
}

fn gone() -> Response {
    open(StatusCode::NOT_FOUND.into_response())
}

/// The other host of `host` (`127.0.0.1:P` ↔ `localhost:P`): where the pieces are.
fn other_host(host: &str) -> String {
    match host.strip_prefix("127.0.0.1") {
        Some(port) => format!("localhost{port}"),
        None => match host.strip_prefix("localhost") {
            Some(port) => format!("127.0.0.1{port}"),
            None => host.to_owned(),
        },
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `GET /tube/_stream?id=ID&…`: the player page, once (`once=0`: every time).
pub(crate) async fn page(RawQuery(q): RawQuery) -> Response {
    let Some(p) = Params::of(q, None) else {
        return gone();
    };
    let first = seen(&p.id, |s| !std::mem::replace(&mut s.page, true));
    if p.once && !first {
        return gone();
    }
    let manifest = if p.raw.contains("disguise=png") {
        "index.png"
    } else {
        "index.m3u8"
    };
    // `auth`: the player sends the site's token with its own requests to the page's host;
    // `key_player`: its own header with its key requests.
    let mut auth = p
        .auth
        .as_ref()
        .map(|a| format!(" data-auth={a}"))
        .unwrap_or_default();
    if p.key_player {
        auth += " data-player-header=lab";
    }
    // `key_elsewhere`: the player asks for its key at its own address.
    if p.key_elsewhere {
        auth += &format!(
            " data-key-at=\"/tube/{}/kk.bin?{}\"",
            p.id,
            p.query().replace('&', "&amp;").replace('"', "&quot;")
        );
    }
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Lab tube {id}</title>\
         <link rel=stylesheet href=/assets/page.css><body>\
         <video id=player width=640 height=360 controls></video>\
         <script src=/assets/stream.js data-manifest=\"/tube/{id}/{manifest}?{q}\" \
         data-kind=hls data-player=player data-buffer=2{auth}></script>",
        id = p.id,
        q = p.query().replace('&', "&amp;").replace('"', "&quot;"),
    );
    let mut r = open(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response());
    // The site's session, which its key wants (`key_cookie`).
    if p.key_cookie {
        r.headers_mut().insert(
            header::SET_COOKIE,
            header::HeaderValue::from_static("tubekey=1; Path=/"),
        );
    }
    r
}

/// `GET /tube/{id}/{file}`: the stream's playlists, its pieces and its key.
pub(crate) async fn file(
    Path((id, file)): Path<(String, String)>,
    RawQuery(q): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(p) = Params::of(q, Some(&id)) else {
        return gone();
    };
    if file.starts_with("subs_") {
        tokio::time::sleep(Duration::from_millis(p.words_ms)).await;
        return crate::stream_subs::file(&file).map_or_else(gone, |(ty, text)| typed(ty, text));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("127.0.0.1")
        .to_owned();
    // The playlists and the key answer only the site's token (`auth`); the pieces, on the other
    // host, anyone.
    if matches!(
        file.as_str(),
        "index.m3u8" | "index.png" | "video.m3u8" | "key.bin"
    ) && !p.authorized(&headers)
    {
        return open(StatusCode::UNAUTHORIZED.into_response());
    }
    let playlist = matches!(file.as_str(), "index.m3u8" | "index.png" | "video.m3u8");
    // A bot check in front (`guard`): no program gets through.
    let guarded = match p.guard.as_str() {
        "" => false,
        "all" => file != "key.bin",
        _ => !playlist && file != "key.bin",
    };
    if guarded && !headers.contains_key("sec-fetch-mode") {
        let mut r = open(StatusCode::FORBIDDEN.into_response());
        if p.guard != "plain" {
            r.headers_mut().insert(
                "cf-mitigated",
                header::HeaderValue::from_static("challenge"),
            );
        }
        return r;
    }
    let mut r = match file.as_str() {
        "index.m3u8" | "index.png" => {
            if p.manifest_once && seen(&p.id, |s| bump(&mut s.masters)) > 0 {
                return gone();
            }
            let text = format!(
                "#EXTM3U\n#EXT-X-VERSION:3\n{}#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=1280x720,\
                 CODECS=\"avc1.4d401f,mp4a.40.2\"\n{}video.m3u8?{}\n",
                if p.raw.contains("subs=1") {
                    crate::stream_subs::media(&p.query())
                } else {
                    String::new()
                },
                // `split`: on the other host (a CDN's), by its full address.
                if p.split {
                    format!("http://{}/tube/{}/", other_host(&host), p.id)
                } else {
                    String::new()
                },
                p.query()
            );
            let ty = if file == "index.png" {
                "image/png"
            } else {
                "application/vnd.apple.mpegurl"
            };
            listed(&p, ty, text)
        }
        "video.m3u8" => {
            if p.manifest_once && seen(&p.id, |s| bump(&mut s.playlists)) > 0 {
                return gone();
            }
            if p.key_player {
                seen(&p.id, |s| s.armed = 1);
            }
            let exp = p.expire.map(|s| now_secs() + s);
            let other = other_host(&host);
            let mut text = format!(
                "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{SEGMENT_SECS}\n\
                 #EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
            );
            if p.aes {
                // On the page's own host, as a site keeps its keys (`split`: the playlist is on
                // the other one).
                let keys = if p.split { other.clone() } else { host.clone() };
                text += &format!(
                    "#EXT-X-KEY:METHOD=AES-128,URI=\"http://{keys}/tube/{}/key.bin?{}\"\n",
                    p.id,
                    p.query()
                );
            }
            let q = p.query();
            for i in 0..p.pieces {
                let exp = exp.map(|e| format!("&exp={e}")).unwrap_or_default();
                if !p.file.is_empty() {
                    text += &format!(
                        "#EXTINF:{SEGMENT_SECS}.000,\n#EXT-X-BYTERANGE:{PIECE_LEN}@{}\n\
                         http://{other}/tube/{}/all.ts?{q}{exp}\n",
                        i as usize * PIECE_LEN,
                        p.id
                    );
                    continue;
                }
                text += &format!(
                    "#EXTINF:{SEGMENT_SECS}.000,\nhttp://{other}/tube/{}/s_{i}.{}?{q}{exp}\n",
                    p.id, p.ext
                );
            }
            text += "#EXT-X-ENDLIST\n";
            listed(&p, "application/vnd.apple.mpegurl", text)
        }
        "all.ts" if !p.file.is_empty() => one_file(&p, &headers),
        "key.bin" if p.key_elsewhere => open(StatusCode::FORBIDDEN.into_response()),
        "kk.bin" if p.key_elsewhere => typed("application/octet-stream", TUBE_KEY.to_vec()),
        "key.bin" => {
            let n = seen(&p.id, |s| bump(&mut s.keys));
            if (p.key_once && n > 0) || p.key_refuse {
                return open(StatusCode::FORBIDDEN.into_response());
            }
            if p.key_browser && !headers.contains_key("sec-fetch-mode") {
                return open(StatusCode::FORBIDDEN.into_response());
            }
            if p.key_player {
                let player = headers
                    .get(PLAYER_HEADER)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v == "lab");
                let armed = seen(&p.id, |s| std::mem::take(&mut s.armed)) > 0;
                if !player || !armed {
                    return open(StatusCode::FORBIDDEN.into_response());
                }
            }
            if p.key_cookie {
                let has = |name: header::HeaderName, f: &dyn Fn(&str) -> bool| {
                    headers
                        .get(name)
                        .and_then(|v| v.to_str().ok())
                        .is_some_and(f)
                };
                let session = has(header::COOKIE, &|c| {
                    c.split(';').any(|kv| kv.trim() == "tubekey=1")
                });
                let from_page = has(header::REFERER, &|r| r.contains("/tube/_stream"));
                if !session || !from_page {
                    return open(StatusCode::FORBIDDEN.into_response());
                }
            }
            match p.gzip.as_str() {
                "key" => coded(typed("application/octet-stream", gzip(&TUBE_KEY))),
                "quiet" => typed("application/octet-stream", gzip(&TUBE_KEY)),
                _ => typed("application/octet-stream", TUBE_KEY.to_vec()),
            }
        }
        _ => piece(&p, &file, &headers).await,
    };
    // What a token opens is kept by no cache: asked again, it wants the token again; nor is a key
    // given once (`key_player`): a cache can't give it to anyone else.
    if (p.auth.is_some() && !file.starts_with("s_"))
        || ((p.key_player || p.key_elsewhere) && file.ends_with(".bin"))
    {
        r.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("no-store"),
        );
    }
    r
}

/// `r`, its body compressed, said so.
fn coded(mut r: Response) -> Response {
    r.headers_mut().insert(
        header::CONTENT_ENCODING,
        header::HeaderValue::from_static("gzip"),
    );
    r
}

/// `data` as a gzip file (stored, not made smaller: what matters here is its form).
fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    let mut blocks = data.chunks(0xffff).peekable();
    while let Some(b) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let len = b.len() as u16;
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(b);
    }
    out.extend(crate::web::crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// A playlist's answer (`gzip=list`: compressed).
fn listed(p: &Params, ty: &'static str, text: String) -> Response {
    match p.gzip.as_str() {
        "list" => coded(typed(ty, gzip(text.as_bytes()))),
        _ => typed(ty, text),
    }
}

/// `all.ts`: every piece in one file, its parts asked for with `Range` (`file`).
fn one_file(p: &Params, headers: &HeaderMap) -> Response {
    let all: Vec<u8> = (0..p.pieces)
        .flat_map(|i| ts_segment(0, i, PIECE_LEN))
        .collect();
    let range = headers
        .get(header::RANGE)
        .and_then(|r| r.to_str().ok()?.strip_prefix("bytes=")?.split_once('-'))
        .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
        .filter(|(a, b)| a <= b && *a < all.len());
    let Some((start, end)) = range.filter(|_| p.file != "whole") else {
        return typed("video/mp2t", all);
    };
    let mut end = (end + 1).min(all.len());
    if p.file == "short" && end - start > 1 && seen(&p.id, |s| s.short_done.insert(start)) {
        end = start + (end - start) / 2;
    }
    let mut r = typed("video/mp2t", all[start..end].to_vec());
    *r.status_mut() = StatusCode::PARTIAL_CONTENT;
    let of = format!("bytes {start}-{}/{}", end - 1, all.len());
    if let Ok(v) = header::HeaderValue::from_str(&of) {
        r.headers_mut().insert(header::CONTENT_RANGE, v);
    }
    r
}

/// Piece `s_{i}.{ext}`.
async fn piece(p: &Params, file: &str, headers: &HeaderMap) -> Response {
    let Some(i) = file
        .strip_prefix("s_")
        .and_then(|r| r.split_once('.'))
        .and_then(|(n, _)| n.parse::<u32>().ok())
        .filter(|i| *i < p.pieces)
    else {
        return gone();
    };
    let _ = headers;
    if p.gone.contains(&i) {
        return gone();
    }
    if p.slow_ms > 0 {
        tokio::time::sleep(Duration::from_millis(p.slow_ms)).await;
    }
    // A signed address past its time.
    let exp = p
        .raw
        .split('&')
        .find_map(|kv| kv.strip_prefix("exp="))
        .and_then(|e| e.parse::<u64>().ok());
    if exp.is_some_and(|e| now_secs() > e) {
        return open(StatusCode::FORBIDDEN.into_response());
    }
    // The network gone for a while, from the first time piece N is asked for.
    if let Some((n, secs)) = p.outage {
        let down = seen(&p.id, |s| {
            if s.outage_from.is_none() && i >= n {
                s.outage_from = Some(Instant::now());
            }
            s.outage_from
                .is_some_and(|t| t.elapsed() < Duration::from_secs(secs))
        });
        if down {
            return dropped();
        }
    }
    if p.bad == Some(i) && seen(&p.id, |s| s.bad_done.insert(i)) {
        return typed(
            "text/html; charset=utf-8",
            "<!doctype html><title>Access denied</title><h1>Access denied</h1>",
        );
    }
    let mut data = ts_segment(0, i, PIECE_LEN);
    if p.aes {
        data = crate::streams::aes_128(&data, &TUBE_KEY, &sequence_iv(i));
    }
    if let Some(kind) = &p.prefix {
        let mut with = if kind == "png" {
            PNG.to_vec()
        } else {
            JPEG.to_vec()
        };
        with.extend(data);
        data = with;
    }
    let ty = match p.ext.as_str() {
        "png" => "image/png",
        "html" => "text/html; charset=utf-8",
        "ts" => "video/mp2t",
        _ => "image/jpeg",
    };
    if p.cut == Some(i) && seen(&p.id, |s| s.cut_done.insert(i)) {
        // Its length never said: its end looks like any other's.
        data.truncate(data.len() / 2 + 50);
        let body =
            futures::stream::once(async { Ok::<_, std::io::Error>(bytes::Bytes::from(data)) });
        return typed(ty, Body::from_stream(body));
    }
    if p.gzip == "pieces" {
        return coded(typed(ty, gzip(&data)));
    }
    typed(ty, data)
}

/// A piece's IV when its playlist gives none: its sequence number.
fn sequence_iv(i: u32) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&u64::from(i).to_be_bytes());
    iv
}

/// An answer whose connection breaks before its body: the client sees the network fail.
fn dropped() -> Response {
    let body = Body::from_stream(futures::stream::once(async {
        Err::<bytes::Bytes, std::io::Error>(std::io::Error::other("tube: the network is down"))
    }));
    let mut r = open(([(header::CONTENT_TYPE, "image/jpeg")], body).into_response());
    r.extensions_mut()
        .insert(crate::server::Outcome("fault:network-down"));
    r
}

/// A 1×1 PNG (signature, IHDR, IDAT, IEND), as a site puts before a piece's bytes.
const PNG: [u8; 67] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

/// A JPEG's start and end markers around a JFIF header.
const JPEG: [u8; 22] = [
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xff, 0xd9,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_host_swaps_the_loopback_names() {
        assert_eq!(other_host("127.0.0.1:8080"), "localhost:8080");
        assert_eq!(other_host("localhost:8080"), "127.0.0.1:8080");
        assert_eq!(other_host("example.test"), "example.test");
    }

    #[test]
    fn a_gzip_file_is_made_as_its_form_says() {
        let file = gzip(b"ddm");
        assert_eq!(file[..4], [0x1f, 0x8b, 8, 0]);
        assert_eq!(file[10..18], [1, 3, 0, 0xfc, 0xff, b'd', b'd', b'm']);
        assert_eq!(file[22..], [3, 0, 0, 0]);
    }

    #[test]
    fn params_keep_the_stream_s_own() {
        let p = Params::of(
            Some("id=a1&pieces=300&ext=png&outage=200:5&expire=30&exp=9".into()),
            None,
        )
        .unwrap();
        assert_eq!(
            (p.id.as_str(), p.pieces, p.ext.as_str()),
            ("a1", 300, "png")
        );
        assert_eq!(p.outage, Some((200, 5)));
        assert_eq!(p.query(), "pieces=300&ext=png&outage=200%3A5&expire=30");
        assert!(Params::of(Some("id=../x".into()), None).is_none());
    }
}
