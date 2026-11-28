//! `/redirect` and `/hop`: links that send the client on, expire, or count their uses.

use super::*;

/// `/redirect?to=URL[&ttl_ms=N][&uses=N][&code=3xx]`: a redirect (302 unless `code` says) to
/// `URL`; with `ttl_ms`, to a signed link that expires; with `uses`, to a link of its own that
/// expires after that many requests.
pub(super) async fn redirect(RawQuery(q): RawQuery) -> Response {
    let mut m = q
        .and_then(|q| serde_urlencoded::from_str::<HashMap<String, String>>(&q).ok())
        .unwrap_or_default();
    let Some(mut to) = m.remove("to") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if let Some(ttl) = m.get("ttl_ms").and_then(|t| t.parse::<u64>().ok()) {
        let sep = if to.contains('?') { '&' } else { '?' };
        to = format!("{to}{sep}expires={}", unix_ms() + ttl);
    }
    if let Some(uses) = m.get("uses").and_then(|n| n.parse::<u64>().ok()) {
        static LINKS: AtomicU64 = AtomicU64::new(0);
        let sep = if to.contains('?') { '&' } else { '?' };
        let link = LINKS.fetch_add(1, Ordering::Relaxed);
        to = format!("{to}{sep}uses={uses}&link={link}");
    }
    let code = m
        .get("code")
        .and_then(|c| c.parse::<u16>().ok())
        .and_then(|c| StatusCode::from_u16(c).ok())
        .filter(StatusCode::is_redirection)
        .unwrap_or(StatusCode::FOUND);
    (code, [(header::LOCATION, to)]).into_response()
}

/// `/hop?to=URL&how=meta|header[&wait=S][&cookie=NAME=VALUE]`: a web page (200) that sends the
/// browser on to `URL` itself, as download sites' "your download starts in a moment" pages do:
/// with a `<meta http-equiv="refresh">` in it, or a `Refresh` header; `cookie` is set on the way.
pub(super) async fn hop(RawQuery(q): RawQuery) -> Response {
    let m = q
        .and_then(|q| serde_urlencoded::from_str::<HashMap<String, String>>(&q).ok())
        .unwrap_or_default();
    let Some(to) = m.get("to") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let wait = m.get("wait").map_or("0", String::as_str);
    let content = format!("{wait}; url={to}");
    let mut resp = match m.get("how").map(String::as_str) {
        Some("header") => (
            [(header::REFRESH, content)],
            Html("<p>Your download starts in a moment.</p>".to_owned()),
        )
            .into_response(),
        _ => Html(format!(
            "<!doctype html><title>Download</title><meta http-equiv=\"refresh\" \
             content=\"{}\"><p>Your download starts in a moment.</p>",
            content.replace('&', "&amp;").replace('"', "&quot;")
        ))
        .into_response(),
    };
    if let Some(cookie) = m.get("cookie").and_then(|c| c.parse().ok()) {
        resp.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    resp
}
