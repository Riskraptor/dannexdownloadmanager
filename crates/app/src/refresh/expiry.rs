//! Which failures an expired link explains (Refresh download address is offered on them), and
//! when a signed address's time is up, as its own parameters say.

use url::Url;

use crate::model::{Item, Status};

/// Whether a run that ended on `failure` ended on an expired link: the server refused it (403),
/// no longer has it (404, 410), or sent a web page or a message instead of the file, or the redirected address
/// stopped working ([`mdm_engine::Error::LinkExpired`]); or `url` is a signed address whose time
/// was up at `now` (unix seconds) whatever the failure said.
pub fn expired(failure: Option<&mdm_engine::Error>, url: &Url, now: i64) -> bool {
    use mdm_engine::Error;
    let Some(failure) = failure else {
        return false;
    };
    let by_failure = match failure {
        Error::Status(s) => matches!(s.as_u16(), 403 | 404 | 410),
        Error::LinkExpired | Error::GotWebPage | Error::GotMessage(_) => true,
        _ => false,
    };
    by_failure || signed_expiry(url).is_some_and(|end| end <= now)
}

/// Whether the progress window and the error offer Refresh download address for `item`: a web
/// file's download whose last run ended on an expired link ([`expired`]), not running. A video's
/// or a gallery's address is its page (looked up again as it starts: Resume does it), a
/// torrent's has none.
pub fn offered(item: &Item) -> bool {
    item.status == Status::Error
        && item.live.is_none()
        && item.link_expired
        && matches!(item.url.scheme(), "http" | "https")
        && item.video.is_none()
        && item.torrent.is_none()
        && item.gallery.is_none()
        && item.remote.is_none()
}

/// When a signed address stops working, unix seconds, as its parameters say: Amazon S3's and
/// Google Cloud Storage's (`X-Amz-Date` + `X-Amz-Expires`, `X-Goog-Date` + `X-Goog-Expires`),
/// Azure's (`se=`, a date), CloudFront's and many sites' (`Expires=`, `expires=`, `exp=`, `e=`: unix
/// seconds or milliseconds), Akamai's token (`hdnts=exp=…~acl=…`). None for an address that
/// isn't signed so.
pub fn signed_expiry(url: &Url) -> Option<i64> {
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let get = |name: &str| {
        pairs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    // A date and a lifetime in seconds (AWS Signature Version 4, Google's V4 signing).
    for (date, lifetime) in [
        ("X-Amz-Date", "X-Amz-Expires"),
        ("X-Goog-Date", "X-Goog-Expires"),
    ] {
        if let (Some(d), Some(l)) = (get(date), get(lifetime))
            && let (Some(start), Ok(secs)) = (basic_date(d), l.parse::<i64>())
        {
            return Some(start + secs);
        }
    }
    // Azure's shared access signature: its end as an ISO 8601 date.
    if get("sig").is_some()
        && let Some(end) = get("se").and_then(iso_date)
    {
        return Some(end);
    }
    // An end in unix seconds (or milliseconds).
    for name in ["Expires", "exp", "e", "expiry", "expire"] {
        if let Some(t) = get(name).and_then(unix_time) {
            return Some(t);
        }
    }
    // Akamai's token: `exp=…` among its `~`-separated fields.
    for name in ["hdnts", "__token__", "hdnea"] {
        if let Some(token) = get(name)
            && let Some(t) = token
                .split('~')
                .find_map(|f| f.strip_prefix("exp="))
                .and_then(unix_time)
        {
            return Some(t);
        }
    }
    None
}

/// A unix time in seconds, or in milliseconds (13 digits and more); only one in this century's
/// range is taken for one (a small number is a count or an id).
fn unix_time(s: &str) -> Option<i64> {
    let n: i64 = s.parse().ok()?;
    let secs = if n >= 100_000_000_000 { n / 1000 } else { n };
    (946_684_800..4_102_444_800).contains(&secs).then_some(secs)
}

/// `20261202T101500Z` (ISO 8601's basic form, as AWS and Google sign with).
fn basic_date(s: &str) -> Option<i64> {
    chrono::NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| d.and_utc().timestamp())
}

/// `2026-12-02T10:15:00Z` (Azure's `se`; a day alone is taken at its start).
fn iso_date(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp())
        .ok()
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%MZ")
                .ok()
                .map(|d| d.and_utc().timestamp())
        })
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| d.and_utc().timestamp())
        })
}
