//! A made-up podcast's feed for the app's subscription tests: its episodes come one by one
//! (`upto=N`, or one more every `grow` seconds after the feed was first asked for), each a file
//! the lab server makes (`/gen/<size>/episode-<n>.mp3`), with the iTunes tags; a request whose
//! ETag or date matches is answered 304 Not Modified, as a real feed host does. Never a real
//! feed.

use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// When the feed was first asked for (its growth counts from there).
static FIRST: OnceLock<Instant> = OnceLock::new();

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 2026-11-01 12:00 UTC: episode n is published n days after (fixed: the same feed on every
/// request).
const BASE: u64 = 1_793_534_400;

/// GET /podcast/feed.xml?upto=N&grow=S&size=200K&atom=1 — episodes 1..N (default 3, plus one
/// every S seconds after the first request), newest first, a day apart.
pub(crate) async fn feed(RawQuery(q): RawQuery, headers: HeaderMap) -> Response {
    let q: Vec<(String, String)> = q
        .and_then(|q| serde_urlencoded::from_str(&q).ok())
        .unwrap_or_default();
    let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let first = *FIRST.get_or_init(Instant::now);
    let grown = get("grow")
        .and_then(|g| g.parse::<u64>().ok())
        .filter(|g| *g > 0)
        .map_or(0, |g| first.elapsed().as_secs() / g);
    let upto = get("upto")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(3)
        .saturating_add(grown)
        .min(500);
    let size = get("size")
        .filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("200K");
    let etag = format!("\"ep-{upto}-{size}\"");
    let newest = SystemTime::UNIX_EPOCH + Duration::from_secs(BASE + upto * 86_400);
    let modified = httpdate::fmt_http_date(newest);
    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag))
        || (headers.get(header::IF_NONE_MATCH).is_none()
            && headers
                .get(header::IF_MODIFIED_SINCE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| httpdate::parse_http_date(v).ok())
                .is_some_and(|since| since >= newest));
    if unchanged {
        return (
            StatusCode::NOT_MODIFIED,
            [(header::ETAG, etag), (header::LAST_MODIFIED, modified)],
        )
            .into_response();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("127.0.0.1");
    let date = |n: u64| {
        httpdate::fmt_http_date(SystemTime::UNIX_EPOCH + Duration::from_secs(BASE + n * 86_400))
    };
    let atom = get("atom").is_some();
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    if atom {
        s.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\">\n<title>Lab Podcast</title>\n");
    } else {
        s.push_str("<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\">\n<channel>\n<title>Lab Podcast</title>\n<link>http://127.0.0.1/</link>\n");
    }
    for n in (1..=upto).rev() {
        let title = esc(&format!("Episode {n}: Lab notes"));
        let file = format!("http://{host}/gen/{size}/episode-{n}.mp3?seed={n}");
        if atom {
            let t = SystemTime::UNIX_EPOCH + Duration::from_secs(BASE + n * 86_400);
            let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            s.push_str(&format!(
                "<entry><id>lab-ep-{n}</id><title>{title}</title><published>{}</published>\
                 <link rel=\"enclosure\" type=\"audio/mpeg\" href=\"{}\"/><itunes:episode>{n}</itunes:episode></entry>\n",
                rfc3339(secs),
                esc(&file)
            ));
        } else {
            s.push_str(&format!(
                "<item><title>{title}</title><guid isPermaLink=\"false\">lab-ep-{n}</guid><pubDate>{}</pubDate>\
                 <enclosure url=\"{}\" type=\"audio/mpeg\"/><itunes:episode>{n}</itunes:episode>\
                 <itunes:season>1</itunes:season><itunes:duration>0:42</itunes:duration></item>\n",
                date(n),
                esc(&file)
            ));
        }
    }
    s.push_str(if atom {
        "</feed>\n"
    } else {
        "</channel>\n</rss>\n"
    });
    (
        [
            (
                header::CONTENT_TYPE,
                "application/rss+xml; charset=utf-8".to_owned(),
            ),
            (header::ETAG, etag),
            (header::LAST_MODIFIED, modified),
        ],
        s,
    )
        .into_response()
}

/// Unix seconds as RFC 3339 (UTC), from httpdate's civil date.
fn rfc3339(secs: u64) -> String {
    // httpdate writes "Sun, 01 Nov 2026 12:00:00 GMT": its parts, rearranged.
    let s = httpdate::fmt_http_date(SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    let p: Vec<&str> = s.split([' ', ',']).filter(|p| !p.is_empty()).collect();
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MON.iter().position(|m| *m == p[2]).unwrap_or(0) + 1;
    format!("{}-{mon:02}-{}T{}Z", p[3], p[1], p[4])
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_are_rfc3339() {
        assert_eq!(super::rfc3339(super::BASE), "2026-11-01T12:00:00Z");
    }
}
