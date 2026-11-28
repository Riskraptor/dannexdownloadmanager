//! Mirrors as MirrorBrain and mirrorbits serve them, for the engine's multi-source tests and
//! benchmarks (never real ones): `/mirrorbrain/{size}/{name}` redirects to one of its mirrors
//! with every mirror in `Link: rel=duplicate` headers, the file's SHA-256 in `Digest` and a
//! Metalink beside it (`{name}.meta4`); and the same headers on a `/gen` file itself (`dup=`,
//! `digest=`, `describedby=`). The mirrors are other lab servers (or other `/gen` addresses):
//! a slow main server with fast mirrors, a mirror with another file of the same size (another
//! `seed`), one that dies mid-way (`die_after`), each a lab server of its own.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::{ConnectInfo, Path, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use sha2::Digest as _;

use crate::content;
use crate::server::Shared;

/// Each file's SHA-256 worked out so far, by seed and size.
type Hashes = HashMap<(u64, u64), Vec<u8>>;

/// SHA-256 of file `seed` of `size` bytes, worked out once per file.
pub(crate) fn whole_sha256(seed: u64, size: u64) -> Vec<u8> {
    static DONE: Mutex<Option<Hashes>> = Mutex::new(None);
    if let Some(d) = DONE
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(&(seed, size)))
    {
        return d.clone();
    }
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut at = 0;
    while at < size {
        let n = (size - at).min(buf.len() as u64) as usize;
        content::fill(seed, at, &mut buf[..n]);
        h.update(&buf[..n]);
        at += n as u64;
    }
    let d = h.finalize().to_vec();
    DONE.lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert((seed, size), d.clone());
    d
}

/// `Digest: SHA-256=…` (RFC 3230) for file `seed` of `size` bytes.
pub(crate) fn digest_header(seed: u64, size: u64) -> HeaderValue {
    let b64 = base64::engine::general_purpose::STANDARD.encode(whole_sha256(seed, size));
    HeaderValue::from_str(&format!("SHA-256={b64}")).expect("ascii")
}

/// RFC 6249's `Link: <URL>; rel=duplicate; pri=K` for each of `urls` (from 1), and a
/// `rel=describedby` Metalink when there is one.
pub(crate) fn link_headers(h: &mut HeaderMap, urls: &[String], metalink: Option<&str>) {
    for (k, u) in urls.iter().enumerate() {
        if let Ok(v) = HeaderValue::from_str(&format!("<{u}>; rel=duplicate; pri={}", k + 1)) {
            h.append(header::LINK, v);
        }
    }
    if let Some(m) = metalink
        && let Ok(v) = HeaderValue::from_str(&format!(
            "<{m}>; rel=describedby; type=\"application/metalink4+xml\""
        ))
    {
        h.append(header::LINK, v);
    }
}

/// `GET|HEAD /mirrorbrain/{size}/{name}?seed=N&to=URL&to=URL...&pick=K&digest=0&meta4=1&links=0`:
/// 302 to mirror K (default 1) of the `to`s, with them all as duplicates, the file's SHA-256
/// (unless `digest=0`), its Metalink as `describedby` (`meta4=1`); `links=0` sends neither the
/// links nor the hash (a redirector that only redirects). `{name}.meta4`: that Metalink, the
/// `to`s its sources, with piece hashes when `pieces=SIZE`.
pub(crate) async fn redirector(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    Path((size_param, name)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let path = format!("/mirrorbrain/{size_param}/{name}");
    let entry = shared.begin(peer, &method, path, query.clone(), &headers, &[]);
    let pairs: Vec<(String, String)> = query
        .as_deref()
        .and_then(|q| serde_urlencoded::from_str(q).ok())
        .unwrap_or_default();
    let get = |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let to: Vec<String> = pairs
        .iter()
        .filter(|(k, _)| k == "to")
        .map(|(_, v)| v.clone())
        .collect();
    let (Some(size), false) = (content::parse_size(&size_param), to.is_empty()) else {
        shared.record(entry, 404, "error");
        return (StatusCode::NOT_FOUND, "no size or no mirror\n").into_response();
    };
    let seed: u64 = get("seed").and_then(|s| s.parse().ok()).unwrap_or(0);
    if let Some(file) = name.strip_suffix(".meta4") {
        let doc = metalink(
            file,
            size,
            seed,
            &to,
            get("pieces").and_then(content::parse_size),
        );
        shared.record(entry, 200, "meta4");
        return ([(header::CONTENT_TYPE, "application/metalink4+xml")], doc).into_response();
    }
    let pick = get("pick")
        .and_then(|p| p.parse::<usize>().ok())
        .filter(|p| (1..=to.len()).contains(p))
        .unwrap_or(1);
    let mut h = HeaderMap::new();
    h.insert(
        header::LOCATION,
        HeaderValue::from_str(&to[pick - 1]).expect("url"),
    );
    if get("links") != Some("0") {
        let meta = (get("meta4") == Some("1")).then(|| {
            format!(
                "/mirrorbrain/{size_param}/{name}.meta4?{}",
                query.as_deref().unwrap_or("")
            )
        });
        link_headers(&mut h, &to, meta.as_deref());
        if get("digest") != Some("0") {
            h.insert("digest", digest_header(seed, size));
        }
    }
    shared.record(entry, 302, "redirect");
    (StatusCode::FOUND, h).into_response()
}

/// A Metalink 4 document of file `name` (`size` bytes, `seed`) at `urls`, with its SHA-256 and,
/// with `pieces`, its pieces' SHA-256.
fn metalink(name: &str, size: u64, seed: u64, urls: &[String], pieces: Option<u64>) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    let mut doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<metalink xmlns=\"urn:ietf:params:xml:ns:metalink\">\n\
         <file name=\"{}\">\n<size>{size}</size>\n<hash type=\"sha-256\">{}</hash>\n",
        esc(name.rsplit('/').next().unwrap_or(name)),
        hex::encode(whole_sha256(seed, size))
    );
    if let Some(len) = pieces.filter(|p| *p > 0) {
        doc.push_str(&format!("<pieces length=\"{len}\" type=\"sha-256\">\n"));
        let mut buf = vec![0u8; len as usize];
        let mut at = 0;
        while at < size {
            let n = (size - at).min(len) as usize;
            content::fill(seed, at, &mut buf[..n]);
            doc.push_str(&format!(
                "<hash>{}</hash>\n",
                hex::encode(sha2::Sha256::digest(&buf[..n]))
            ));
            at += n as u64;
        }
        doc.push_str("</pieces>\n");
    }
    for (k, u) in urls.iter().enumerate() {
        doc.push_str(&format!("<url priority=\"{}\">{}</url>\n", k + 1, esc(u)));
    }
    doc.push_str("</file>\n</metalink>\n");
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_hash_is_the_files() {
        let mut data = vec![0u8; 100_000];
        content::fill(3, 0, &mut data);
        assert_eq!(
            whole_sha256(3, 100_000),
            sha2::Sha256::digest(&data).to_vec()
        );
        let mut h = HeaderMap::new();
        link_headers(
            &mut h,
            &["http://a.test/f".into(), "http://b.test/f".into()],
            Some("/m.meta4"),
        );
        let links: Vec<_> = h.get_all(header::LINK).iter().collect();
        assert_eq!(links.len(), 3);
        assert_eq!(links[1], "<http://b.test/f>; rel=duplicate; pri=2");
        let doc = metalink("x/f.bin", 10, 3, &["http://a.test/f".into()], Some(4));
        assert_eq!(doc.matches("<hash>").count(), 3);
        assert!(doc.contains("name=\"f.bin\""));
    }
}
