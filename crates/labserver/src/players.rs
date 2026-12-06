//! The players lab: every kind of web player DDM's browser extension must catch, each page served
//! from one origin and its media from another (`127.0.0.1:P` ↔ `localhost:P`), so that a stream
//! is caught and downloaded as on a real site, never on one (tools/extension/e2e.mjs, `players`;
//! docs/players-checked.md has the table).
//!
//! - `GET /players/` lists the pages; `GET /players/list.json` the same as data, with what each
//!   should give (the e2e reads it);
//! - `GET /players/{page}?id=ID&<rules>` a page (`catalog`): its title names the file, its player
//!   (`assets/players.js`) plays what the page's rules make of the media;
//! - `GET /players/m/{id}/…` the media, on the other host (`media`): HLS master and media
//!   playlists of real MPEG-TS or fMP4 pieces (`assets/players/`, 16 s of the lab's clip), a DASH
//!   manifest of the fMP4 pieces, the clip itself;
//! - `GET /players/key/{id}` an AES-128 key, on the page's own host, as sites keep them;
//! - `GET /players/sw.js` the service worker of the `worker` page.
//!
//! The rules (query parameters; the media's addresses carry them on):
//! `guard=1` the playlists, pieces and key answer only a request with the page as its Referer;
//! `origin=1` and the page's origin as Origin (a fetch's, hls.js's: a `<video>`'s own requests
//! carry none); `ua=1` and a browser's User-Agent; `key=1` the pieces locked with AES-128;
//! `cookie=1` the key answers only with the page's cookie (`plkey=ID`, set by the page); `noext=1`
//! addresses with no extension, as `/aes/0/<hex>` (the master), `/aes/1/<hex>` (the media
//! playlist), `/aes/2/<hex>/<n>` (piece n); `ptype=mpegurl|text|octet|mp2t|none` the playlists'
//! Content-Type; `fmt=ts|cmaf`; `once=1` each playlist answers once, then 404; `expire=SECS`
//! the pieces' addresses signed, refused SECS seconds after the playlist gave them; `live=1` a
//! live playlist (a window of 3 pieces, no end); `conns=N` at most N pieces at once, 503 past
//! that (a server that refuses many connections); `slow_ms=N` each piece N ms late; `pieces=N`
//! the stream's first N pieces only (another video, of another length: N × 4 s).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

mod catalog;
mod media;

pub(crate) use catalog::{index, list, page, worker};
pub(crate) use media::{key, media};

/// A page's rules, as its query gives them (a bad one reads as none).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rules {
    pub id: String,
    pub guard: bool,
    pub origin: bool,
    pub ua: bool,
    pub key: bool,
    pub cookie: bool,
    pub noext: bool,
    pub ptype: String,
    pub cmaf: bool,
    pub once: bool,
    pub expire: Option<u64>,
    pub live: bool,
    pub conns: Option<u32>,
    pub slow_ms: u64,
    /// `pieces`; [`Rules::pieces`] reads it.
    pub pieces: Option<u32>,
}

const RULE_NAMES: [&str; 14] = [
    "guard", "origin", "ua", "key", "cookie", "noext", "ptype", "fmt", "once", "expire", "live",
    "conns", "slow_ms", "pieces",
];

impl Rules {
    pub(crate) fn of(q: Option<&str>, id: Option<&str>) -> Option<Rules> {
        let m: HashMap<String, String> =
            serde_urlencoded::from_str(q.unwrap_or("")).unwrap_or_default();
        let id = id
            .map(str::to_owned)
            .or_else(|| m.get("id").cloned())
            .filter(|i| {
                !i.is_empty()
                    && i.len() <= 48
                    && i.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })?;
        let flag = |k: &str| {
            m.get(k)
                .and_then(|v| crate::faults::parse_flag(v))
                .unwrap_or(false)
        };
        let num = |k: &str| m.get(k).and_then(|v| v.parse::<u64>().ok());
        Some(Rules {
            id,
            guard: flag("guard"),
            origin: flag("origin"),
            ua: flag("ua"),
            key: flag("key"),
            cookie: flag("cookie"),
            noext: flag("noext"),
            ptype: m
                .get("ptype")
                .filter(|t| matches!(t.as_str(), "mpegurl" | "text" | "octet" | "mp2t" | "none"))
                .cloned()
                .unwrap_or_else(|| "mpegurl".into()),
            cmaf: m.get("fmt").is_some_and(|f| f == "cmaf"),
            once: flag("once"),
            expire: num("expire").map(|s| s.clamp(1, 86_400)),
            live: flag("live"),
            conns: num("conns").map(|n| n.clamp(1, 64) as u32),
            slow_ms: num("slow_ms").unwrap_or(0).min(5_000),
            pieces: num("pieces").map(|n| n.clamp(1, u64::from(media::PIECES)) as u32),
        })
    }

    /// How many pieces the stream has when it ends (all of the clip's unless `pieces` says).
    pub(crate) fn pieces(&self) -> u32 {
        self.pieces.unwrap_or(media::PIECES)
    }

    /// The query the media's addresses carry: the rules alone, in a set order.
    pub(crate) fn query(raw: Option<&str>) -> String {
        let pairs: Vec<(String, String)> =
            serde_urlencoded::from_str(raw.unwrap_or("")).unwrap_or_default();
        let kept: Vec<(String, String)> = RULE_NAMES
            .iter()
            .filter_map(|n| pairs.iter().find(|(k, _)| k == n).cloned())
            .collect();
        serde_urlencoded::to_string(kept).unwrap_or_default()
    }

    /// The hex name the stream goes by in `noext` addresses (as a CDN's long hash).
    pub(crate) fn hex(&self) -> String {
        use sha2::Digest;
        hex::encode(&sha2::Sha256::digest(self.id.as_bytes())[..24])
    }
}

/// What one stream (one id) went through: its playlists answered, the pieces asked for at once.
#[derive(Default)]
pub(crate) struct Seen {
    pub masters: u32,
    pub playlists: u32,
    pub busy: u32,
    pub refused: u32,
}

static SEEN: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Default::default);

pub(crate) fn seen<T>(id: &str, f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut all = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    f(all.entry(id.to_owned()).or_default())
}

/// The other host of `host` (`127.0.0.1:P` ↔ `localhost:P`).
pub(crate) fn other_host(host: &str) -> String {
    match host.strip_prefix("127.0.0.1") {
        Some(port) => format!("localhost{port}"),
        None => match host.strip_prefix("localhost") {
            Some(port) => format!("127.0.0.1{port}"),
            None => host.to_owned(),
        },
    }
}

/// The request's Host.
pub(crate) fn host_of(headers: &HeaderMap) -> String {
    headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("127.0.0.1")
        .to_owned()
}

/// Every answer: any origin may read it (the page's player fetches the other host's media).
pub(crate) fn open(mut r: Response) -> Response {
    r.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    r
}

pub(crate) fn status(code: StatusCode) -> Response {
    open(code.into_response())
}

/// `GET /players/m/{*rest}` and `GET /players/key/{id}` share their checks: does the request
/// come as the page's player sends it (`guard`, `origin`, `ua`)? `page_host` is the page's.
pub(crate) fn from_page(r: &Rules, headers: &HeaderMap, page_host: &str) -> bool {
    let get = |n: header::HeaderName| headers.get(n).and_then(|v| v.to_str().ok());
    let page_origin = format!("http://{page_host}");
    if r.guard
        && !get(header::REFERER)
            .is_some_and(|v| v == page_origin || v.starts_with(&format!("{page_origin}/")))
    {
        return false;
    }
    // A fetch's Origin, when it carries one, is the page's; `origin`: one it must carry.
    match get(header::ORIGIN) {
        Some(o) if r.guard && o != page_origin => return false,
        None if r.origin => return false,
        _ => {}
    }
    if r.ua && !get(header::USER_AGENT).is_some_and(|ua| ua.starts_with("Mozilla/5.0")) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_read_their_query_and_carry_it_on() {
        let q = "id=ab-1&guard=1&origin=yes&key=1&noext=1&ptype=octet&conns=4&x=9&expire=0";
        let r = Rules::of(Some(q), None).unwrap();
        assert!(r.guard && r.origin && r.key && r.noext && !r.cookie);
        assert_eq!(
            (r.ptype.as_str(), r.conns, r.expire),
            ("octet", Some(4), Some(1))
        );
        assert_eq!(
            Rules::query(Some(q)),
            "guard=1&origin=yes&key=1&noext=1&ptype=octet&expire=0&conns=4"
        );
        assert!(Rules::of(Some("id=../x"), None).is_none());
        assert_eq!(r.hex().len(), 48);
        assert_eq!(r.pieces(), media::PIECES);
        let short = Rules::of(Some("id=a&pieces=3"), None).unwrap();
        assert_eq!(
            (short.pieces(), Rules::query(Some("pieces=3&q=1"))),
            (3, "pieces=3".into())
        );
        assert_eq!(
            Rules::of(Some("id=a&pieces=99"), None).unwrap().pieces(),
            media::PIECES
        );
    }

    #[test]
    fn the_page_s_requests_pass_and_a_program_s_do_not() {
        let r = Rules::of(Some("id=a&guard=1&origin=1&ua=1"), None).unwrap();
        let mut h = HeaderMap::new();
        h.insert(
            header::REFERER,
            "http://127.0.0.1:9/players/owner?id=a".parse().unwrap(),
        );
        h.insert(header::ORIGIN, "http://127.0.0.1:9".parse().unwrap());
        h.insert(
            header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0)".parse().unwrap(),
        );
        assert!(from_page(&r, &h, "127.0.0.1:9"));
        let mut no_origin = h.clone();
        no_origin.remove(header::ORIGIN);
        assert!(!from_page(&r, &no_origin, "127.0.0.1:9"));
        let mut other = h.clone();
        other.insert(header::REFERER, "http://127.0.0.1:9x/".parse().unwrap());
        assert!(!from_page(&r, &other, "127.0.0.1:9"));
        let mut program = h.clone();
        program.insert(header::USER_AGENT, "curl/8".parse().unwrap());
        assert!(!from_page(&r, &program, "127.0.0.1:9"));
    }
}
