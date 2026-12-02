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

/// A fresh signed link to the file at `file` (a path of this server's, `/gen/4M/a.bin`): its
/// own `link=`, expiring once it has served `budget` bytes (`budget=`, 1M by default).
fn fresh_link(m: &HashMap<String, String>) -> Option<String> {
    static LINKS: AtomicU64 = AtomicU64::new(0);
    let file = m.get("file").filter(|f| f.starts_with('/'))?;
    let budget = m.get("budget").map_or("1M", String::as_str);
    let link = LINKS.fetch_add(1, Ordering::Relaxed);
    let sep = if file.contains('?') { '&' } else { '?' };
    Some(format!("{file}{sep}budget={budget}&link={link}"))
}

/// `/fresh?file=PATH[&budget=SIZE][&script=1][&opaque=1]`: a file host's download page, whose
/// link (`<a id=download>`) is a fresh signed link each time the page is fetched (`fresh_link`):
/// what Refresh download address takes a new address from. `script=1`: the page's script sets
/// the link (it isn't in the HTML, as on hosts that build it when the page has loaded);
/// `opaque=1`: the link is `/fresh/go`, which redirects to a fresh signed link (its address
/// doesn't name the file).
pub(super) async fn fresh(RawQuery(q): RawQuery) -> Response {
    let m = q
        .clone()
        .and_then(|q| serde_urlencoded::from_str::<HashMap<String, String>>(&q).ok())
        .unwrap_or_default();
    let flag = |k: &str| m.get(k).and_then(|v| parse_flag(v)).unwrap_or(false);
    let link = if flag("opaque") {
        format!("/fresh/go?{}", q.unwrap_or_default())
    } else {
        match fresh_link(&m) {
            Some(link) => link,
            None => return (StatusCode::BAD_REQUEST, "file=PATH needed\n").into_response(),
        }
    };
    let name = m
        .get("file")
        .and_then(|f| f.split('?').next())
        .and_then(|f| f.rsplit('/').next())
        .unwrap_or("the file");
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
    };
    let anchor = if flag("script") {
        format!(
            "<a id=download>Download {}</a><script>document.getElementById(\"download\")\
             .href = {};</script>",
            esc(name),
            serde_json::to_string(&link).unwrap_or_default()
        )
    } else {
        format!(
            "<a id=download href=\"{}\">Download {}</a>",
            esc(&link),
            esc(name)
        )
    };
    Html(format!(
        "<!doctype html><meta charset=utf-8><title>Download {}</title>\
         <h1>{}</h1><p>Your link is ready. {anchor}</p>",
        esc(name),
        esc(name)
    ))
    .into_response()
}

/// `/fresh/go?file=PATH[&budget=SIZE]`: 302 to a fresh signed link to `PATH` (`fresh`'s
/// `opaque=1` link).
pub(super) async fn fresh_go(RawQuery(q): RawQuery) -> Response {
    let m = q
        .and_then(|q| serde_urlencoded::from_str::<HashMap<String, String>>(&q).ok())
        .unwrap_or_default();
    match fresh_link(&m) {
        Some(to) => (StatusCode::FOUND, [(header::LOCATION, to)]).into_response(),
        None => (StatusCode::BAD_REQUEST, "file=PATH needed\n").into_response(),
    }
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
