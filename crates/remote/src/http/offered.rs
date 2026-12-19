//! Files offered to the paired devices (Send to phone): listed with the downloads for the
//! device that asks, saved from their own address (its key is the permission: a browser's
//! download carries no token), in the parts a resumed download asks for.

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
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
    super::outbox::look_at_offers(&s.inner).await;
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
    super::files::serve(&path, &name, &headers, sent::disposition(&name)).await
}
