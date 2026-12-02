//! `/api/upload`: a paired device sends this computer a file (`crate::uploads` keeps them).
//!
//! - `POST /api/upload` `{name, size, mime}`: where it goes is asked of the app (its category's
//!   folder, numbered as a download's); `507 {"why":"no-space"}` when it can't fit; the same
//!   file from the same device again goes on with what came (resumed).
//! - `PUT /api/upload/{id}` with `Content-Range: bytes a-b/size`: a piece, written straight to the
//!   disk as it comes; any order, again after a drop. The last one puts the file in place.
//! - `GET /api/upload/{id}`: what came; `DELETE`: cancelled.

use axum::body::Body;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use super::{Paired, S, error, json};
use crate::uploads::{self, Upload};

fn status_json(u: &Upload) -> Response {
    json(serde_json::to_string(&u.status()).unwrap_or_default())
}

/// Where the app puts a file named `name` of `size` bytes from `device`.
async fn place(
    s: &super::State,
    name: &str,
    size: u64,
    (device, device_id): (&str, &str),
) -> Option<mdm_ipc::phone::UploadPlace> {
    let cmd = mdm_ipc::Command {
        upload: Some(mdm_ipc::phone::UploadAsk {
            name: name.to_owned(),
            size,
            device: device.to_owned(),
            device_id: device_id.to_owned(),
        }),
        ..Default::default()
    };
    let answer = super::ask_app(&s.inner, cmd).await?;
    serde_json::from_str(&answer).ok()
}

pub(super) async fn start(
    s: S,
    Paired(device): Paired,
    axum::Json(b): axum::Json<mdm_ipc::phone::UploadStart>,
) -> Response {
    if b.size > uploads::SIZE_MOST {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "too-large");
    }
    let name = uploads::clean_name(&b.name);
    let Some(dev) = s
        .inner
        .devices
        .lock()
        .unwrap()
        .list()
        .into_iter()
        .find(|d| d.id == device)
    else {
        return error(StatusCode::UNAUTHORIZED, "not-paired");
    };
    // The same file again from the same device: it goes on.
    if let Some(u) = s
        .inner
        .uploads
        .lock()
        .unwrap()
        .resumable(&device, &name, b.size)
    {
        return status_json(&u);
    }
    if s.inner.uploads.lock().unwrap().open_of(&device) >= uploads::OPEN_MOST {
        return error(StatusCode::TOO_MANY_REQUESTS, "too-many-uploads");
    }
    let Some(place) = place(&s, &name, b.size, (&dev.name, &dev.id)).await else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
    };
    if let Some(free) = place.free
        && free < b.size.saturating_add(16 << 20)
    {
        let body = mdm_ipc::phone::NoSpace {
            why: "no-space".into(),
            need: b.size,
            free,
        };
        return (
            StatusCode::INSUFFICIENT_STORAGE,
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::to_string(&body).unwrap_or_default(),
        )
            .into_response();
    }
    let dest = std::path::PathBuf::from(&place.path);
    let part = uploads::part_of(&dest);
    if let Some(dir) = dest.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    // The part file is made now: a folder it can't be written to says so at once.
    if let Err(e) = tokio::fs::File::create(&part).await {
        tracing::warn!("remote control: an upload can't be written ({e})");
        return error(StatusCode::INSUFFICIENT_STORAGE, "cannot-write");
    }
    let u = Upload {
        id: crate::sent::random_hex(8),
        device: device.clone(),
        device_name: dev.name.clone(),
        name,
        size: b.size,
        mime: b.mime.map(|m| m.chars().take(100).collect()),
        dest,
        part,
        have: Vec::new(),
        complete: false,
        at: crate::devices::now().max(0) as u64,
    };
    s.inner.uploads.lock().unwrap().add(u.clone());
    // An empty file is whole at once.
    if u.size == 0 {
        return finish(&s, u).await;
    }
    status_json(&u)
}

pub(super) async fn status(s: S, Paired(device): Paired, Path(id): Path<String>) -> Response {
    match s.inner.uploads.lock().unwrap().get(&id, &device) {
        Some(u) => status_json(&u),
        None => error(StatusCode::NOT_FOUND, "no-such-upload"),
    }
}

pub(super) async fn cancel(s: S, Paired(device): Paired, Path(id): Path<String>) -> Response {
    let mut list = s.inner.uploads.lock().unwrap();
    if list.get(&id, &device).is_none() {
        return error(StatusCode::NOT_FOUND, "no-such-upload");
    }
    list.remove(&id);
    StatusCode::NO_CONTENT.into_response()
}

/// A piece: written at its place as it comes; what came of it is kept even when the connection
/// drops midway (the device sends the rest again).
pub(super) async fn piece(
    s: S,
    Paired(device): Paired,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some(u) = s.inner.uploads.lock().unwrap().get(&id, &device) else {
        return error(StatusCode::NOT_FOUND, "no-such-upload");
    };
    if u.complete {
        return status_json(&u);
    }
    let range = headers
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(uploads::content_range);
    let Some((from, last, total)) = range.filter(|r| r.2 == u.size) else {
        return error(StatusCode::RANGE_NOT_SATISFIABLE, "bad-range");
    };
    let want = last - from + 1;
    let Ok(mut f) = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&u.part)
        .await
    else {
        return error(StatusCode::GONE, "part-gone");
    };
    if f.seek(std::io::SeekFrom::Start(from)).await.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write");
    }
    let mut written: u64 = 0;
    let mut stream = body.into_data_stream();
    let mut failed = None;
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            failed = Some(error(StatusCode::BAD_REQUEST, "cut-short"));
            break;
        };
        let n = (chunk.len() as u64).min(want - written) as usize;
        if f.write_all(&chunk[..n]).await.is_err() {
            failed = Some(error(StatusCode::INSUFFICIENT_STORAGE, "cannot-write"));
            break;
        }
        written += n as u64;
        if n < chunk.len() {
            failed = Some(error(StatusCode::BAD_REQUEST, "longer-than-its-range"));
            break;
        }
    }
    let _ = f.flush().await;
    drop(f);
    // What came is kept, whole or not.
    let Some(u) = s
        .inner
        .uploads
        .lock()
        .unwrap()
        .received(&id, from, from + written)
    else {
        return error(StatusCode::NOT_FOUND, "no-such-upload");
    };
    let _ = total;
    if let Some(e) = failed {
        return e;
    }
    if written < want {
        return error(StatusCode::BAD_REQUEST, "cut-short");
    }
    if u.whole() {
        return finish(&s, u).await;
    }
    status_json(&u)
}

/// Every byte came: the file takes its name (another one if the name was taken meanwhile), the
/// app lists it, the device hears it (events).
async fn finish(s: &super::State, u: Upload) -> Response {
    let mut dest = u.dest.clone();
    if tokio::fs::metadata(&dest).await.is_ok()
        && let Some(p) = place(s, &u.name, u.size, (&u.device_name, &u.device)).await
    {
        dest = p.path.into();
    }
    if let Err(e) = tokio::fs::rename(&u.part, &dest).await {
        tracing::warn!("remote control: an upload can't take its name ({e})");
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write");
    }
    s.inner.uploads.lock().unwrap().finished(&u.id, &dest);
    let cmd = mdm_ipc::Command {
        upload_done: Some(mdm_ipc::phone::UploadDone {
            path: dest.to_string_lossy().into_owned(),
            size: u.size,
            device: u.device_name.clone(),
            device_id: u.device.clone(),
        }),
        ..Default::default()
    };
    let _ = super::ask_app(&s.inner, cmd).await;
    tracing::info!("remote control: a file came from a paired device");
    let mut done = u.clone();
    done.complete = true;
    done.dest = dest.clone();
    done.have = vec![(0, u.size)];
    let status = done.status();
    crate::events::send(
        &s.inner,
        Some(&u.device),
        "upload",
        serde_json::to_string(&status).unwrap_or_default(),
    );
    json(serde_json::to_string(&status).unwrap_or_default())
}
