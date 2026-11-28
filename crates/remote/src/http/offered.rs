//! Files offered to the paired devices (Send to phone): listed with the downloads for the
//! device that asks, saved from their own address (its key is the permission: a browser's
//! download carries no token), in the parts a resumed download asks for.

use axum::body::Body;
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::{Paired, S, json};
use crate::sent;

/// The app's list answer `answer` with the files offered to `device` added (`sent`).
pub(super) async fn with_offers(s: &super::State, device: &str, answer: Response) -> Response {
    if !answer.status().is_success() {
        return answer;
    }
    let Ok(body) = axum::body::to_bytes(answer.into_body(), 16 << 20).await else {
        return super::error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
    };
    let mut list: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return json(String::from_utf8_lossy(&body).into_owned()),
    };
    let shown = s.inner.sent.lock().unwrap().shown_to(device);
    if let Some(obj) = list.as_object_mut() {
        obj.insert(
            "sent".into(),
            serde_json::to_value(shown).unwrap_or_default(),
        );
    }
    json(list.to_string())
}

#[derive(Deserialize)]
pub(super) struct DoneBody {
    id: String,
}

/// The device saved or dismissed an offer: no longer shown to it.
pub(super) async fn done(
    s: S,
    Paired(device): Paired,
    axum::Json(b): axum::Json<DoneBody>,
) -> Response {
    s.inner.sent.lock().unwrap().done(&b.id, &device);
    StatusCode::NO_CONTENT.into_response()
}

/// An offered file: whole, or the part `Range` asks for (unless `If-Range` says the file
/// changed since the download began).
pub(super) async fn file(
    s: S,
    Path((id, key, _name)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    let found = s.inner.sent.lock().unwrap().get(&id, &key);
    let Some((path, name)) = found else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(mut f) = tokio::fs::File::open(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = f.metadata().await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let size = meta.len();
    let tag = sent::etag(&meta);
    let header_str = |n: header::HeaderName| headers.get(n).and_then(|v| v.to_str().ok());
    let current = header_str(header::IF_RANGE).is_none_or(|v| v.trim() == tag);
    let range = if current {
        sent::range(header_str(header::RANGE), size)
    } else {
        None
    };
    let (status, start, len) = match range {
        None => (StatusCode::OK, 0, size),
        Some(Ok((a, b))) => (StatusCode::PARTIAL_CONTENT, a, b - a + 1),
        Some(Err(())) => {
            let mut res = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
                res.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return res;
        }
    };
    if start > 0 {
        use tokio::io::AsyncSeekExt;
        if f.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    use tokio::io::AsyncReadExt;
    let stream = tokio_util::io::ReaderStream::with_capacity(f.take(len), 256 << 10);
    let mut res = Response::new(Body::from_stream(stream));
    *res.status_mut() = status;
    let h = res.headers_mut();
    let mut set = |n: header::HeaderName, v: String| {
        if let Ok(v) = HeaderValue::from_str(&v) {
            h.insert(n, v);
        }
    };
    set(header::CONTENT_TYPE, sent::media_type(&name).into());
    set(header::CONTENT_LENGTH, len.to_string());
    set(header::CONTENT_DISPOSITION, sent::disposition(&name));
    set(header::ACCEPT_RANGES, "bytes".into());
    set(header::ETAG, tag);
    if status == StatusCode::PARTIAL_CONTENT {
        set(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", start + len - 1),
        );
    }
    res
}
