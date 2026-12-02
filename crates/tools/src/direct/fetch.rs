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
        let mut req = client.get(url.clone());
        for (k, v) in asked.headers(&url, own) {
            if !k.eq_ignore_ascii_case("user-agent") {
                req = req.header(k, v);
            }
        }
        let mut resp = req
            .send()
            .await
            .map_err(|e| Refused::Network(e.to_string()))?;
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
                let mut body = Vec::new();
                while let Some(chunk) = resp
                    .chunk()
                    .await
                    .map_err(|e| Refused::Network(e.to_string()))?
                {
                    if body.len() + chunk.len() > MAX_TEXT {
                        return Err(Refused::Other("too big for a manifest".into()));
                    }
                    body.extend_from_slice(&chunk);
                }
                let text =
                    String::from_utf8_lossy(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&body))
                        .into_owned();
                return Ok((url, text));
            }
            401 | 403 | 404 | 410 => return Err(Refused::Dead(status)),
            _ => return Err(Refused::Other(format!("the server answered {status}"))),
        }
    }
    Err(Refused::Other("too many redirects".into()))
}
