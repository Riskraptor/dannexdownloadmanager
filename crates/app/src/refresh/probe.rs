//! A look at a new link before it is matched: a request for its first byte, which tells its size
//! (`Content-Range`), its name (`Content-Disposition`) and its version (ETag, Last-Modified), and
//! where its redirects end. Only its headers are read.

use std::time::Duration;

use reqwest::header::{self, HeaderMap, HeaderValue};
use url::Url;

use super::Seen;

/// How long a look may take.
const LOOK: Duration = Duration::from_secs(20);

/// What a look at a link found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probed {
    /// Where its redirects ended.
    pub final_url: Url,
    pub size: Option<u64>,
    /// The server's name for the file (Content-Disposition), if it gave one.
    pub given_name: Option<String>,
    /// The name its address gives.
    pub url_name: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

impl Probed {
    /// As matching sees it: the server's name, else `browser_name` (the browser's for its
    /// download), else the address's.
    pub fn seen(&self, browser_name: Option<&str>) -> Seen {
        let name = self
            .given_name
            .clone()
            .or_else(|| {
                browser_name
                    .map(str::to_owned)
                    .filter(|n| !n.trim().is_empty())
            })
            .unwrap_or_else(|| self.url_name.clone());
        Seen {
            name: Some(name),
            size: self.size,
            etag: self.etag.clone(),
            last_modified: self.last_modified.clone(),
        }
    }
}

/// Look at `url` with the download's request (`headers`: its referrer, cookies, login; `opts`:
/// its proxy, DNS, User-Agent): `GET` with `Range: bytes=0-0`. A web page instead of a file, or
/// a refusal, is an error (in English, for the log; the person sees the outcome).
pub async fn probe(
    url: Url,
    mut headers: HeaderMap,
    opts: mdm_engine::Options,
) -> Result<Probed, String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("{}: not a web address", url.scheme()));
    }
    let client = mdm_engine::http_client(&opts, &url).map_err(|e| e.to_string())?;
    headers.insert(header::RANGE, HeaderValue::from_static("bytes=0-0"));
    // The person's own cookies for its site (Options -> Sites Logins), beside the browser's.
    if let Some(jar) = &opts.cookies {
        jar.attach(&mut headers, &url);
    }
    if let Ok(agent) = HeaderValue::from_str(&opts.user_agent) {
        headers.insert(header::USER_AGENT, agent);
    }
    let resp = client
        .get(url)
        .headers(headers)
        .timeout(LOOK)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("the server answered {status}"));
    }
    let h = resp.headers();
    let text = |name: header::HeaderName| {
        h.get(name)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let disposition = text(header::CONTENT_DISPOSITION);
    // A web page where a file was expected: an expired link's notice, a sign-in wall.
    let page = text(header::CONTENT_TYPE).is_some_and(|t| t.starts_with("text/html"))
        && disposition.is_none();
    if page {
        return Err("the server sent a web page".into());
    }
    let size = if status == reqwest::StatusCode::PARTIAL_CONTENT {
        text(header::CONTENT_RANGE).and_then(|r| total_of(&r))
    } else {
        resp.content_length()
    };
    let final_url = resp.url().clone();
    let given_name = disposition
        .as_deref()
        .filter(|cd| cd.contains("filename"))
        .map(|cd| mdm_engine::naming::file_name(Some(cd), &final_url));
    Ok(Probed {
        url_name: mdm_engine::naming::file_name(None, &final_url),
        given_name,
        size,
        etag: text(header::ETAG),
        last_modified: text(header::LAST_MODIFIED),
        final_url,
    })
}

/// The whole length in `bytes 0-0/12345` (None for `*`).
pub(super) fn total_of(range: &str) -> Option<u64> {
    range.rsplit_once('/')?.1.trim().parse().ok()
}
