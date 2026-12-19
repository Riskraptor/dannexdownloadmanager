//! A paired device's outbox (PC → phone, `crate::sent` keeps it): `GET /api/outbox` what it has to
//! take (files and links), `GET /api/outbox/{id}` a file (ranges: a phone that loses the network
//! goes on where it was; how far it got is what the app shows), `DELETE /api/outbox/{id}` it has
//! it (received). And `GET /api/events`, what it hears without asking (`crate::events`).

use axum::body::Body;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::StreamExt;

use super::{Paired, S, error, json};
use crate::Inner;

/// Device `device`'s outbox as JSON (`[OutboxItem]`).
pub(crate) fn outbox_json(inner: &Inner, device: &str) -> String {
    let items = inner.sent.lock().unwrap().outbox(device);
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

/// Tells the devices whose outbox may have changed (`to`; None: every paired device).
pub(crate) fn tell_outbox(inner: &Inner, to: Option<&str>) {
    let devices: Vec<String> = match to {
        Some(d) => vec![d.to_owned()],
        None => inner
            .devices
            .lock()
            .unwrap()
            .list()
            .into_iter()
            .map(|d| d.id)
            .collect(),
    };
    for d in devices {
        let data = outbox_json(inner, &d);
        crate::events::send(inner, Some(&d), "outbox", data);
    }
}

/// The files offered are looked at when due, before a device is told of them: those gone are
/// left out (on a thread of its own: a drive can take seconds, and the server answers others).
pub(super) async fn look_at_offers(inner: &std::sync::Arc<Inner>) {
    if inner.offers_due() {
        let inner = inner.clone();
        let _ = tokio::task::spawn_blocking(move || inner.look_at_offers()).await;
    }
}

pub(super) async fn list(s: S, Paired(device): Paired) -> Response {
    // The phone app: it takes its files here, not from its list's `sent` too.
    s.inner.sent.lock().unwrap().takes_outbox(&device);
    look_at_offers(&s.inner).await;
    json(outbox_json(&s.inner, &device))
}

pub(super) async fn file(
    s: S,
    Paired(device): Paired,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let found = s.inner.sent.lock().unwrap().file_for(&id, &device);
    let Some((path, name)) = found else {
        return error(StatusCode::NOT_FOUND, "no-such-item");
    };
    let res = super::files::serve(&path, &name, &headers, crate::sent::disposition(&name)).await;
    if !res.status().is_success() {
        return res;
    }
    // How far it got: counted as the bytes go (the app shows the send's progress).
    let start = res
        .headers()
        .get(axum::http::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes "))
        .and_then(|v| v.split('-').next())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let (parts, body) = res.into_parts();
    let inner = s.inner.clone();
    let mut at = start;
    let counted = body.into_data_stream().map(move |chunk| {
        if let Ok(b) = &chunk {
            at += b.len() as u64;
            inner.sent.lock().unwrap().moved(&id, &device, at);
        }
        chunk
    });
    Response::from_parts(parts, Body::from_stream(counted))
}

pub(super) async fn received(s: S, Paired(device): Paired, Path(id): Path<String>) -> Response {
    s.inner.sent.lock().unwrap().done(&id, &device);
    tell_outbox(&s.inner, Some(&device));
    // The app shows it received.
    s.inner.sink.wake();
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn events(s: S, Paired(device): Paired) -> Response {
    s.inner.sent.lock().unwrap().takes_outbox(&device);
    crate::events::stream(s.inner.clone(), device)
}
