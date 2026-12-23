//! A manifest or a playlist fetched as the stream's player fetched it, within its time and size,
//! each redirect followed by hand (a client for each hop's server: its proxy and network
//! adapter are that server's).

use super::*;

/// The most a manifest or a playlist may hold.
pub const MAX_TEXT: usize = 8 * 1024 * 1024;
const MAX_REDIRECTS: usize = 8;

/// Why a text couldn't be had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Its address is dead or refused (401, 403, 404, 410): the status.
    Dead(u16),
    /// The network failed (no connection, one dropped, no answer in time).
    Network(String),
    /// Anything else (another status, too big, not text).
    Other(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Dead(s) => write!(f, "the server answered {s}"),
            Refused::Network(e) | Refused::Other(e) => f.write_str(e),
        }
    }
}

/// The text at `url` and the address it came from (after redirects), asked as `asked` says
/// (`own`: the stream's own address, which the browser's cookie header was for).
pub async fn text(
    url: &Url,
    own: &Url,
    asked: &Asked,
    opts: &mdm_engine::Options,
) -> Result<(Url, String), Refused> {
    // As the browser's page read it, when it was handed over with the stream (a playlist its
    // server answers once).
    if let Some(given) = given_text(url) {
        return Ok(given);
    }
    let (url, mut resp) = answer(url, own, asked, opts).await?;
    let coding = resp.coding();
    let mut body = Vec::new();
    let mut known = coding.is_some();
    while let Some(chunk) = resp.chunk().await.map_err(Refused::Network)? {
        if body.len() + chunk.len() > MAX_TEXT {
            return Err(Refused::Other("too big for a manifest".into()));
        }
        body.extend_from_slice(&chunk);
        // A page or a file (what a player loaded may be either) is known from its first bytes:
        // never read whole, it is no manifest.
        if !known && body.len() >= START_LEN {
            known = true;
            if !may_be_manifest(&body) {
                return Ok((url, String::new()));
            }
        }
    }
    let body = crate::pieces::uncoded(body, coding, MAX_TEXT).map_err(Refused::Other)?;
    let text =
        String::from_utf8_lossy(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&body)).into_owned();
    Ok((url, text))
}

/// The bytes at `url`, `most` at most, asked as `asked` says (a video's picture, its subtitles;
/// `own` as for [`text`]).
pub(crate) async fn bytes(
    url: &Url,
    own: &Url,
    asked: &Asked,
    opts: &mdm_engine::Options,
    most: usize,
) -> Result<Vec<u8>, Refused> {
    let (_, mut resp) = answer(url, own, asked, opts).await?;
    let coding = resp.coding();
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(Refused::Network)? {
        if body.len() + chunk.len() > most {
            return Err(Refused::Other("it is too big".into()));
        }
        body.extend_from_slice(&chunk);
    }
    crate::pieces::uncoded(body, coding, most).map_err(Refused::Other)
}

/// The answer to `url` and the address it came from, its redirects followed.
async fn answer(
    url: &Url,
    own: &Url,
    asked: &Asked,
    opts: &mdm_engine::Options,
) -> Result<(Url, crate::pieces::Answer), Refused> {
    let mut opts = opts.clone();
    if let Some(agent) = &asked.user_agent {
        opts.user_agent = agent.clone();
    }
    let mut url = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Refused::Other("not a web address".into()));
        }
        let client =
            mdm_engine::hop_client(&opts, &url).map_err(|e| Refused::Other(e.to_string()))?;
        let mut headers = reqwest::header::HeaderMap::new();
        for (k, v) in asked.request_headers(&url, own) {
            if let (false, Ok(k), Ok(v)) = (
                k.eq_ignore_ascii_case("user-agent"),
                reqwest::header::HeaderName::from_bytes(k.as_bytes()),
                reqwest::header::HeaderValue::from_str(&v),
            ) {
                headers.insert(k, v);
            }
        }
        // The person's own cookies for it (Options → Sites Logins), after the browser's.
        if let Some(jar) = &opts.cookies {
            jar.attach(&mut headers, &url);
        }
        let resp = crate::pieces::get(&client, &opts, &url, headers)
            .await
            .map_err(Refused::Network)?;
        let status = resp.status().as_u16();
        match status {
            301 | 302 | 303 | 307 | 308 => {
                let to = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|l| l.to_str().ok())
                    .ok_or_else(|| Refused::Other("a redirect to nowhere".into()))?;
                url = url
                    .join(to)
                    .map_err(|_| Refused::Other("a redirect to a bad address".into()))?;
            }
            200..=299 => {
                // (The way a browser connects, its redirects were followed.)
                return Ok((resp.url().clone(), resp));
            }
            401 | 403 | 404 | 410 => return Err(Refused::Dead(status)),
            _ => return Err(Refused::Other(format!("the server answered {status}"))),
        }
    }
    Err(Refused::Other("too many redirects".into()))
}

/// How much of an answer tells a manifest from a page or a file.
const START_LEN: usize = 512;

/// Whether `start`, an answer's first bytes, may begin a manifest as [`kind_of`] knows one: an
/// HLS playlist's `#EXTM3U`, or XML (a declaration, a comment, a tag that may be `MPD`), after a
/// byte-order mark and blanks. A web page (`<!doctype html>`, `<html>`) or a file's bytes never
/// do.
pub(crate) fn may_be_manifest(start: &[u8]) -> bool {
    let s = start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start);
    let s = &s[s.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
    if s.starts_with(b"#EXTM3U") || s.starts_with(b"<?") {
        return true;
    }
    // A comment before the MPD element, or the element itself (`<MPD`, `<dash:MPD`).
    if s.starts_with(b"<!--") {
        return true;
    }
    let Some(tag) = s.strip_prefix(b"<") else {
        return false;
    };
    let name: Vec<u8> = tag
        .iter()
        .take_while(|b| !b.is_ascii_whitespace() && **b != b'>' && **b != b'/')
        .copied()
        .collect();
    let local = name.rsplit(|b| *b == b':').next().unwrap_or(&[]);
    local == b"MPD" || tag.len() == name.len()
}
