//! The file routes: `/gen` (generated), `/files` (real files), `/form` (only for a form post that
//! carries its field).

use super::*;

/// `/{route}/{size}[/{name}]` from the path parameters.
fn file_path(route: &str, params: &HashMap<String, String>) -> (String, Option<String>, String) {
    let size = params.get("size").cloned().unwrap_or_default();
    let name = params.get("name").cloned();
    let path = format!(
        "/{route}/{size}{}",
        name.as_ref().map(|x| format!("/{x}")).unwrap_or_default()
    );
    (size, name, path)
}

pub(super) async fn generated(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    Path(params): Path<HashMap<String, String>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let (size, name, path) = file_path("gen", &params);
    let entry = shared.begin(peer, &method, path, query.clone(), &headers, &[]);
    let query = query.unwrap_or_default();
    serve(shared, entry, &method, &size, name.as_deref(), &query).await
}

/// `GET /files/{name}[?no_range=1]`: a real file from `Config::files` (404 without one, or for a
/// name that leaves that folder), whole or one range of it; `no_range=1`: always whole, no
/// `Accept-Ranges` (a server that sends no parts, for Download File Info's Preview).
pub(super) async fn files(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    Path(name): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let no_range = query
        .as_deref()
        .is_some_and(|q| q.split('&').any(|kv| kv == "no_range=1"));
    let entry = shared.begin(peer, &method, format!("/files/{name}"), None, &headers, &[]);
    let inside = !name
        .split(['/', '\\'])
        .any(|c| c == ".." || c.contains(':'));
    let data = match shared.files.as_ref().filter(|_| inside) {
        Some(dir) => tokio::fs::read(dir.join(&name)).await.ok(),
        None => None,
    };
    let Some(data) = data else {
        shared.record(entry, 404, "error");
        return (StatusCode::NOT_FOUND, "no such file\n").into_response();
    };
    let size = data.len() as u64;
    let range = entry
        .range
        .as_deref()
        .filter(|_| !no_range)
        .and_then(|r| http_range_header::parse_range_header(r).ok())
        .and_then(|r| r.validate(size).ok())
        .filter(|v| v.len() == 1)
        .map(|v| (*v[0].start(), *v[0].end() + 1));
    let (start, end, status) = match range {
        Some((s, e)) => (s, e, StatusCode::PARTIAL_CONTENT),
        None => (0, size, StatusCode::OK),
    };
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, end - start);
    if !no_range {
        builder = builder.header(header::ACCEPT_RANGES, "bytes");
    }
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", end - 1),
        );
    }
    shared.record(entry, status.as_u16(), "files");
    if method == Method::HEAD {
        return builder.body(Body::empty()).unwrap();
    }
    builder
        .body(Body::from(data[start as usize..end as usize].to_vec()))
        .unwrap()
}

/// `POST /form/{size}[/{name}]?need=FIELD=VALUE&see_other=1&<as /gen>`: the file, only for a
/// POST whose form carries `FIELD=VALUE` (default `token=abc`); 405 to any other method, 403 to
/// a form without it; with `see_other`, 303 to the file on /gen instead.
pub(super) async fn form(
    State(shared): State<Arc<Shared>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    Path(params): Path<HashMap<String, String>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (size, name, path) = file_path("form", &params);
    let entry = shared.begin(peer, &method, path, query.clone(), &headers, &body);
    if method != Method::POST {
        shared.record(entry, 405, "method");
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "POST")],
            "POST a form here\n",
        )
            .into_response();
    }
    let pairs: Vec<(String, String)> =
        match serde_urlencoded::from_str(query.as_deref().unwrap_or("")) {
            Ok(p) => p,
            Err(e) => {
                shared.record(entry, 400, "error");
                return (StatusCode::BAD_REQUEST, format!("{e}\n")).into_response();
            }
        };
    let mut need = "token=abc".to_owned();
    let mut see_other = false;
    let mut rest = Vec::new();
    for (k, v) in pairs {
        match k.as_str() {
            "need" => need = v,
            "see_other" => see_other = parse_flag(&v).unwrap_or(false),
            _ => rest.push((k, v)),
        }
    }
    let rest = serde_urlencoded::to_string(rest).unwrap_or_default();
    let (field, value) = need.split_once('=').unwrap_or((&need, ""));
    let fields = form_fields(entry.req_content_type.as_deref(), &body);
    if !fields.iter().any(|(k, v)| k == field && v == value) {
        shared.record(entry, 403, "form");
        return (StatusCode::FORBIDDEN, format!("the form lacks {need}\n")).into_response();
    }
    if see_other {
        let to = format!(
            "/gen/{size}{}{}{rest}",
            name.as_ref().map(|x| format!("/{x}")).unwrap_or_default(),
            if rest.is_empty() { "" } else { "?" }
        );
        shared.record(entry, 303, "see_other");
        return (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response();
    }
    serve(shared, entry, &method, &size, name.as_deref(), &rest).await
}

/// A form body's fields: `application/x-www-form-urlencoded` (also when no type is given),
/// `multipart/form-data` (text values) or `text/plain` (`name=value` lines).
pub(crate) fn form_fields(content_type: Option<&str>, body: &[u8]) -> Vec<(String, String)> {
    let ct = content_type.unwrap_or("");
    let mime = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match mime.as_str() {
        "multipart/form-data" => multipart_fields(ct, body),
        "text/plain" => String::from_utf8_lossy(body)
            .lines()
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        _ => serde_urlencoded::from_bytes(body).unwrap_or_default(),
    }
}

fn multipart_fields(ct: &str, body: &[u8]) -> Vec<(String, String)> {
    let Some(boundary) = ct
        .split(';')
        .find_map(|p| p.trim().strip_prefix("boundary="))
        .map(|b| b.trim_matches('"'))
    else {
        return Vec::new();
    };
    let delim = format!("--{boundary}");
    let text = String::from_utf8_lossy(body);
    let mut out = Vec::new();
    for part in text.split(delim.as_str()).skip(1) {
        if part.starts_with("--") {
            break; // the closing delimiter
        }
        let part = part.strip_prefix("\r\n").unwrap_or(part);
        let Some((head, value)) = part.split_once("\r\n\r\n") else {
            continue;
        };
        let name = head
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("content-disposition:"))
            .and_then(|l| {
                l.split(';')
                    .find_map(|p| p.trim().strip_prefix("name="))
                    .map(|n| n.trim_matches('"').to_owned())
            });
        if let Some(name) = name {
            out.push((name, value.strip_suffix("\r\n").unwrap_or(value).to_owned()));
        }
    }
    out
}
