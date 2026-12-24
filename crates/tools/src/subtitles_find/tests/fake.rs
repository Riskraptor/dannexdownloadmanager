//! The providers against fake servers on this computer (Gestdown's and OpenSubtitles' answers as
//! they give them): search, rank, fetch and check; a provider down or slow never holding the
//! other; offline said so; 429s waited for; a refused key and a used-up day; searches kept.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::super::*;
use super::zip_of;

/// A request the fake server got.
pub(crate) struct Req {
    pub method: String,
    /// The path with its query.
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Its answer.
pub(crate) struct Resp {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    /// Held this long first (a provider that doesn't answer in time).
    pub delay: Duration,
}

pub(crate) fn json(status: u16, v: serde_json::Value) -> Resp {
    Resp {
        status,
        headers: vec![("Content-Type", "application/json".into())],
        body: v.to_string().into_bytes(),
        delay: Duration::ZERO,
    }
}

pub(crate) fn bytes(status: u16, body: Vec<u8>) -> Resp {
    Resp {
        status,
        headers: vec![("Content-Type", "application/octet-stream".into())],
        body,
        delay: Duration::ZERO,
    }
}

type Handler = Arc<dyn Fn(&Req) -> Resp + Send + Sync>;

/// A fake provider: its address and every request's method and path, in order.
pub(crate) struct Fake {
    pub addr: SocketAddr,
    pub hits: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

async fn read_req(s: &mut tokio::net::TcpStream) -> Option<Req> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = s.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let len: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Req {
        method,
        path,
        headers,
        body,
    })
}

/// Start a fake provider answering with `handler`.
pub(crate) async fn start(handler: impl Fn(&Req) -> Resp + Send + Sync + 'static) -> Fake {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let handler: Handler = Arc::new(handler);
    let h = hits.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let (handler, hits) = (handler.clone(), h.clone());
            tokio::spawn(async move {
                let Some(req) = read_req(&mut s).await else {
                    return;
                };
                hits.lock()
                    .unwrap()
                    .push(format!("{} {}", req.method, req.path));
                let resp = handler(&req);
                tokio::time::sleep(resp.delay).await;
                let mut out = format!(
                    "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp.status,
                    resp.body.len()
                );
                for (k, v) in &resp.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                let _ = s.write_all(out.as_bytes()).await;
                let _ = s.write_all(&resp.body).await;
                let _ = s.shutdown().await;
            });
        }
    });
    Fake { addr, hits }
}

/// An address nothing listens on, and what keeps it so: a port let go of may be another test's
/// server a moment later.
fn closed_port() -> (String, tokio::net::TcpSocket) {
    let held = tokio::net::TcpSocket::new_v4().unwrap();
    held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let a = held.local_addr().unwrap();
    (format!("http://{a}"), held)
}

fn config(gestdown: Option<String>, os: Option<OpenSubtitles>) -> Config {
    Config {
        net: crate::net(mdm_engine::Proxy::None),
        gestdown,
        opensubtitles: os,
        cache: None,
        timeout: Duration::from_millis(1500),
    }
}

fn os_account(base: &str) -> OpenSubtitles {
    OpenSubtitles {
        base: base.to_owned(),
        key: "test-key".into(),
        user: String::new(),
        password: String::new(),
    }
}

const SRT_EN: &str = "1\r\n00:00:01,000 --> 00:00:04,000\r\nWhere are you going?\r\n\r\n";

fn expanse() -> Query {
    Query {
        name: parse("The.Expanse.S02E05.1080p.WEB-DL-NTb.mkv", None, None),
        size: None,
        hash: None,
        langs: vec!["en".into()],
    }
}

/// Gestdown's answers for The Expanse 2×05 in English.
fn gestdown(r: &Req) -> Resp {
    let p = r.path.as_str();
    if p == "/shows/search/The%20Expanse" {
        return json(
            200,
            serde_json::json!({ "shows": [
                { "id": "x1", "name": "The Expanse Recap" },
                { "id": "ex", "name": "The Expanse", "nbSeasons": 6 },
            ]}),
        );
    }
    if p == "/subtitles/get/ex/2/5/eng" {
        let sub = |id: &str, version: &str, hi: bool| {
            serde_json::json!({
                "subtitleId": id, "version": version, "completed": true,
                "hearingImpaired": hi, "corrected": true, "hd": true,
                "downloadUri": format!("/subtitles/download/{id}"), "language": "English",
                "downloadCount": 120, "source": "Addic7ed", "release": null,
            })
        };
        return json(
            200,
            serde_json::json!({
                "matchingSubtitles": [
                    sub("tv", "HDTV KILLERS", false),
                    sub("web", "WEB-DL NTb", false),
                    sub("webhi", "WEB-DL NTb", true),
                    { "subtitleId": "wip", "version": "WEB", "completed": false,
                      "hearingImpaired": false, "downloadUri": "/subtitles/download/wip" },
                ],
                "episode": { "season": 2, "number": 5, "title": "Home", "show": "The Expanse" },
            }),
        );
    }
    if p == "/subtitles/download/web" {
        // Windows-1252, as many are.
        let (b, _, _) = encoding_rs::WINDOWS_1252
            .encode("1\r\n00:00:01,000 --> 00:00:04,000\r\nDéjà vu, Naomi.\r\n\r\n");
        return bytes(200, b.into_owned());
    }
    json(404, serde_json::json!({}))
}

#[tokio::test]
async fn a_series_episode_found_fetched_and_checked() {
    let g = start(gestdown).await;
    let cfg = config(Some(g.base()), None);
    let q = expanse();
    let found = search(&cfg, &q).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    let ids: Vec<&str> = found.candidates.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids[0], "/subtitles/download/web", "{ids:?}");
    assert!(
        !ids.iter().any(|i| i.ends_with("wip")),
        "unfinished ones left out"
    );
    assert!(found.clear, "timed to this release: taken by itself");
    let best = &found.candidates[0];
    assert_eq!(best.source(), "Addic7ed");
    assert_eq!(best.episode, Some((2, 5)));
    let sub = fetch(&cfg, &q, best).await.unwrap();
    assert_eq!(sub.format, Format::Srt);
    assert!(sub.text.contains("Déjà vu, Naomi."), "{}", sub.text);
    assert_eq!(sub.lang, "en");
    // A film isn't asked of Gestdown at all.
    let before = g.hits().len();
    let film = Query {
        name: parse("Sintel.2010.mkv", None, None),
        ..expanse()
    };
    assert!(search(&cfg, &film).await.candidates.is_empty());
    assert_eq!(g.hits().len(), before);
}

/// OpenSubtitles' answers for Sintel (by its hash, and by its name), the key checked, a login's
/// token wanted for downloads.
fn opensubtitles(r: &Req, base: &str) -> Resp {
    // The file's own link (a CDN's) is never sent the key; the API always is.
    if r.path.starts_with("/file/") && r.header("Api-Key").is_some() {
        return json(
            400,
            serde_json::json!({ "message": "the key went to the file's host" }),
        );
    }
    if !r.path.starts_with("/file/") && r.header("Api-Key") != Some("test-key") {
        return json(
            403,
            serde_json::json!({ "message": "You cannot consume this service" }),
        );
    }
    let item = |file_id: u64, release: &str, hash: bool, downloads: u64| {
        serde_json::json!({ "id": file_id.to_string(), "type": "subtitle", "attributes": {
            "language": "en", "download_count": downloads, "hearing_impaired": false,
            "foreign_parts_only": false, "machine_translated": false, "ai_translated": false,
            "ratings": 7.5, "release": release, "moviehash_match": hash,
            "feature_details": { "feature_type": "Movie", "year": 2010, "title": "Sintel",
                "movie_name": "2010 - Sintel" },
            "files": [ { "file_id": file_id, "file_name": release } ],
        }})
    };
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/subtitles?languages=en&moviehash=0123456789abcdef") => json(
            200,
            serde_json::json!({ "total_pages": 1, "data": [item(11, "Sintel.2010.720p", true, 50)] }),
        ),
        ("GET", "/subtitles?languages=en&query=sintel&type=movie&year=2010") => json(
            200,
            serde_json::json!({ "total_pages": 1, "data": [
                item(11, "Sintel.2010.720p", false, 50),
                item(12, "Sintel.2010.1080p.BluRay", false, 9000),
            ]}),
        ),
        ("POST", "/login") => {
            let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            if v["username"] == "me" && v["password"] == "pw" {
                json(
                    200,
                    serde_json::json!({ "token": "tok", "base_url": "evil.example.com" }),
                )
            } else {
                json(401, serde_json::json!({ "message": "bad" }))
            }
        }
        ("POST", "/download") => {
            if r.header("Authorization") != Some("Bearer tok") {
                return json(
                    406,
                    serde_json::json!({ "message": "used up", "reset_time_utc": "2026-11-29T00:00:00Z" }),
                );
            }
            let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            json(
                200,
                serde_json::json!({ "link": format!("{base}/file/{}.srt", v["file_id"]), "remaining": 19 }),
            )
        }
        ("GET", "/file/11.srt") => {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::Write::write_all(&mut gz, SRT_EN.as_bytes()).unwrap();
            bytes(200, gz.finish().unwrap())
        }
        _ => json(404, serde_json::json!({})),
    }
}

#[tokio::test]
async fn opensubtitles_by_hash_and_name_with_the_persons_own_key() {
    let base = Arc::new(Mutex::new(String::new()));
    let b = base.clone();
    let o = start(move |r| opensubtitles(r, &b.lock().unwrap())).await;
    *base.lock().unwrap() = o.base();
    let mut account = os_account(&o.base());
    let cfg = config(None, Some(account.clone()));
    let q = Query {
        name: parse("Sintel.2010.720p.mkv", None, None),
        size: Some(1 << 30),
        hash: Some("0123456789ABCDEF".into()),
        langs: vec!["en".into()],
    };
    let found = search(&cfg, &q).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    // Synced to this file first, once (both searches found it), before the popular one.
    let ids: Vec<&str> = found.candidates.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["11", "12"]);
    assert!(found.candidates[0].hash_match);
    assert!(found.clear);
    // Without a login the day's downloads are used up (the fake's way); with one, it comes.
    assert_eq!(
        fetch(&cfg, &q, &found.candidates[0]).await,
        Err(Problem::Quota(Some("2026-11-29T00:00:00Z".into())))
    );
    account.user = "me".into();
    account.password = "pw".into();
    let cfg = config(None, Some(account.clone()));
    let sub = fetch(&cfg, &q, &found.candidates[0]).await.unwrap();
    assert_eq!(sub.text, SRT_EN.replace("\r\n", "\n"));
    // Another host the login names is never followed for a test's (or any) other server.
    assert!(o.hits().iter().all(|h| !h.contains("evil")));
    // A wrong password, a wrong key.
    account.password = "nope".into();
    account.user = "me2".into();
    let cfg = config(None, Some(account.clone()));
    assert_eq!(
        fetch(&cfg, &q, &found.candidates[0]).await,
        Err(Problem::KeyRefused)
    );
    let mut wrong = os_account(&o.base());
    wrong.key = "someone-elses".into();
    let other = Query {
        langs: vec!["de".into()],
        ..q.clone()
    };
    let found = search(&config(None, Some(wrong)), &other).await;
    assert_eq!(
        found.problems,
        [(Provider::OpenSubtitles, Problem::KeyRefused)]
    );
}

#[tokio::test]
async fn one_provider_down_never_holds_the_other() {
    let g = start(gestdown).await;
    let slow = start(|_| Resp {
        delay: Duration::from_secs(20),
        ..json(200, serde_json::json!({ "data": [] }))
    })
    .await;
    let cfg = config(Some(g.base()), Some(os_account(&slow.base())));
    let started = Instant::now();
    let found = search(&cfg, &expanse()).await;
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "{:?}",
        started.elapsed()
    );
    assert!(!found.candidates.is_empty());
    assert_eq!(
        found.problems,
        [(Provider::OpenSubtitles, Problem::Unavailable)]
    );
    assert!(!found.offline(2));
    // A server error is said as such.
    let broken = start(|_| json(500, serde_json::json!({}))).await;
    let cfg = config(Some(broken.base()), None);
    let found = search(&cfg, &expanse()).await;
    assert_eq!(found.problems, [(Provider::Gestdown, Problem::Unavailable)]);
}

#[tokio::test]
async fn offline_is_said_plainly() {
    let (gestdown, _held) = closed_port();
    let (os, _held_too) = closed_port();
    let mut cfg = config(Some(gestdown), Some(os_account(&os)));
    // Windows answers a closed port only after its retries (about 2 s).
    cfg.timeout = Duration::from_secs(8);
    let q = Query {
        hash: Some("0123456789abcdef".into()),
        ..expanse()
    };
    let found = search(&cfg, &q).await;
    assert!(found.offline(2), "{:?}", found.problems);
}

#[tokio::test]
async fn too_many_requests_are_waited_for_or_said() {
    let n = Arc::new(Mutex::new(0u32));
    let c = n.clone();
    let g = start(move |r| {
        let mut k = c.lock().unwrap();
        *k += 1;
        if *k == 1 {
            return Resp {
                headers: vec![("Retry-After", "1".into())],
                ..json(429, serde_json::json!({}))
            };
        }
        gestdown(r)
    })
    .await;
    let found = search(&config(Some(g.base()), None), &expanse()).await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    assert!(!found.candidates.is_empty());
    let first = g.hits();
    assert_eq!(first[0], first[1], "asked again after the wait");
    // A long wait asked: said, not waited.
    let busy = start(|_| Resp {
        headers: vec![("Retry-After", "120".into())],
        ..json(429, serde_json::json!({}))
    })
    .await;
    let found = search(&config(Some(busy.base()), None), &expanse()).await;
    assert_eq!(found.problems, [(Provider::Gestdown, Problem::RateLimited)]);
    assert_eq!(busy.hits().len(), 1);
}

#[tokio::test]
async fn searches_are_kept_for_a_while() {
    let g = start(gestdown).await;
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config(Some(g.base()), None);
    cfg.cache = Some(dir.path().to_owned());
    let q = expanse();
    let first = search(&cfg, &q).await;
    let asked = g.hits().len();
    assert!(asked >= 2);
    assert_eq!(search(&cfg, &q).await, first, "the same answer");
    assert_eq!(g.hits().len(), asked, "nothing asked again");
    // From the disk too (a later run), once memory forgot it.
    cache::clear_memory();
    assert_eq!(search(&cfg, &q).await.candidates, first.candidates);
    assert_eq!(g.hits().len(), asked);
    assert!(std::fs::read_dir(dir.path()).unwrap().count() >= 1);
    // Another language is another search.
    let fr = Query {
        langs: vec!["fr".into()],
        ..q
    };
    search(&cfg, &fr).await;
    assert!(g.hits().len() > asked);
}

#[tokio::test]
async fn a_season_pack_gives_the_episode_wanted() {
    let pack = zip_of(&[
        (
            "Show.S02E04.srt",
            b"1\n00:00:01,000 --> 00:00:02,000\nfour\n",
        ),
        (
            "Show.S02E05.srt",
            b"1\n00:00:01,000 --> 00:00:02,000\nfive\n",
        ),
        ("info.txt", b"x"),
    ]);
    let g = start(move |r| {
        if r.path == "/subtitles/download/sp_1" {
            return bytes(200, pack.clone());
        }
        gestdown(r)
    })
    .await;
    let cfg = config(Some(g.base()), None);
    let mut c = super::cand(Provider::Gestdown, "/subtitles/download/sp_1", "en", "pack");
    c.episode = Some((2, 5));
    let sub = fetch(&cfg, &expanse(), &c).await.unwrap();
    assert!(sub.text.contains("five") && !sub.text.contains("four"));
    // A web page where the file should be: refused.
    let html = start(|_| Resp {
        headers: vec![("Content-Type", "text/html; charset=utf-8".into())],
        ..bytes(200, b"<html>Sign in</html>".to_vec())
    })
    .await;
    let cfg = config(Some(html.base()), None);
    assert_eq!(fetch(&cfg, &expanse(), &c).await, Err(Problem::NotSubtitle));
}
