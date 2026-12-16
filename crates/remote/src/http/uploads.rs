//! `/api/upload`: a paired device sends this computer a file (`crate::uploads` keeps them,
//! `crate::receiving` follows each moment by moment).
//!
//! - `POST /api/upload` `{name, size, mime, folder?, batch?, batch_files?, sha256?}`: where it goes
//!   is asked of the app (its category's folder, or the phone's own, numbered as a download's;
//!   under `folder` for a folder sent as a folder); `507 {"why":"no-space"}` when it can't fit; a
//!   very large file (or one that would nearly fill its drive) is asked about first: the answer
//!   waits a few seconds for the person, then `503 waiting-for-ok` (post again later; `event:
//!   upload-answer` says when), or `403 refused`; the same file from the same device again goes
//!   on with what came (resumed).
//! - `PUT /api/upload/{id}` with `Content-Range: bytes a-b/size`: a piece, written straight to the
//!   disk as it comes; any order, again after a drop. The last one has it checked (its SHA-256,
//!   against the phone's when it gave one: `422 checksum-mismatch` drops what came) and puts the
//!   file in place.
//! - `GET /api/upload/{id}`: what came; `DELETE`: cancelled.
//!
//! Each answer says how the request came (`via`: `local`, `direct`, `relay`).

use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use super::{HowCame, Paired, S, error, json};
use crate::receiving::Via;
use crate::uploads::{self, Upload};

/// How long `POST /api/upload` waits for the person's answer about a file before it says to post
/// again later (a phone's request gives up after 15 s).
const ASK_WAIT: Duration = Duration::from_secs(8);

fn status_json(u: &Upload, via: Via) -> Response {
    let mut status = u.status();
    status.via = Some(via.as_str().to_owned());
    json(serde_json::to_string(&status).unwrap_or_default())
}

/// Where the app puts a file named `name` (in `folder`) of `size` bytes from `device`
/// (`approved`: the person said to take it).
/// `part` given the name `dest`, never over a file that has it: a hard link (refused when the
/// name is taken), then the part's own name removed; a taken name gives the next free numbered
/// one beside it. A drive without hard links (FAT32, exFAT): renamed after a last look. Where it
/// went.
fn put_new(part: &std::path::Path, dest: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let dir = dest.parent().unwrap_or(std::path::Path::new("."));
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_owned();
    let mut to = dest.to_path_buf();
    for _ in 0..8 {
        match std::fs::hard_link(part, &to) {
            Ok(()) => {
                let _ = std::fs::remove_file(part);
                return Ok(to);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                to = mdm_engine::naming::unique_path(dir, &name);
            }
            Err(_) if to.exists() => to = mdm_engine::naming::unique_path(dir, &name),
            Err(_) => {
                std::fs::rename(part, &to)?;
                return Ok(to);
            }
        }
    }
    Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
}

async fn place(
    s: &super::State,
    (name, folder): (&str, Option<&str>),
    size: u64,
    (device, device_id): (&str, &str),
    approved: bool,
) -> Option<mdm_ipc::phone::UploadPlace> {
    let cmd = mdm_ipc::Command {
        upload: Some(mdm_ipc::phone::UploadAsk {
            name: name.to_owned(),
            size,
            device: device.to_owned(),
            device_id: device_id.to_owned(),
            folder: folder.map(str::to_owned),
            approved,
        }),
        ..Default::default()
    };
    let answer = super::ask_app(&s.inner, cmd).await?;
    serde_json::from_str(&answer).ok()
}

/// A SHA-256 as the phone gave it, if it is one: lowercase hex.
fn sha256_of(given: Option<&str>) -> Option<String> {
    let h = given?.trim().to_ascii_lowercase();
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(h)
}

/// The person's answer about question `id`, waited for [`ASK_WAIT`] at most.
async fn answer_of(s: &super::State, id: &str) -> Option<bool> {
    let until = Instant::now() + ASK_WAIT;
    loop {
        match s.inner.asks.lock().unwrap().get(id) {
            Some(a) if a.answer.is_some() => return a.answer,
            None => return None,
            Some(_) => {}
        }
        if Instant::now() >= until {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn refused() -> Response {
    error(StatusCode::FORBIDDEN, "refused")
}

/// The person hasn't answered yet: post again later.
fn waiting() -> Response {
    let mut res = error(StatusCode::SERVICE_UNAVAILABLE, "waiting-for-ok");
    res.headers_mut()
        .insert(header::RETRY_AFTER, header::HeaderValue::from_static("5"));
    res
}

pub(super) async fn start(
    s: S,
    Paired(device): Paired,
    HowCame(via): HowCame,
    axum::Json(b): axum::Json<mdm_ipc::phone::UploadStart>,
) -> Response {
    if b.size > uploads::SIZE_MOST {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "too-large");
    }
    let name = uploads::clean_name(&b.name);
    let folder = b.folder.as_deref().and_then(uploads::clean_folder);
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
    let again =
        s.inner
            .uploads
            .lock()
            .unwrap()
            .resumable(&device, &name, folder.as_deref(), b.size);
    if let Some(u) = again {
        {
            let mut t = s.inner.tracker.lock().unwrap();
            t.begin(&u.id, u.have.is_empty(), Instant::now());
            t.via(&u.id, via);
        }
        s.inner.sink.wake();
        return status_json(&u, via);
    }
    if s.inner.uploads.lock().unwrap().open_of(&device) >= uploads::OPEN_MOST {
        return error(StatusCode::TOO_MANY_REQUESTS, "too-many-uploads");
    }
    // Asked about before: refused stays refused (a while), taken is taken.
    let asked = s
        .inner
        .asks
        .lock()
        .unwrap()
        .find(&device, &name, folder.as_deref(), b.size);
    let mut approved = match asked.as_ref().and_then(|a| a.answer) {
        Some(false) => return refused(),
        Some(true) => true,
        None => false,
    };
    let Some(placed) = place(
        &s,
        (&name, folder.as_deref()),
        b.size,
        (&dev.name, &dev.id),
        approved,
    )
    .await
    else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
    };
    if let Some(free) = placed.free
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
    let dest = std::path::PathBuf::from(&placed.path);
    // A very large file, or a nearly full drive: the person says first.
    let why = placed.confirm.as_deref().and_then(crate::asks::Why::parse);
    if let (false, Some(why)) = (approved, why) {
        let into = dest
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = s.inner.asks.lock().unwrap().ask(
            (&dev.id, &dev.name),
            &name,
            folder.as_deref(),
            b.size,
            placed.free,
            &into,
            why,
        );
        tracing::info!("remote control: asking whether to take a file from a paired device");
        s.inner.sink.wake();
        match answer_of(&s, &id).await {
            Some(true) => approved = true,
            Some(false) => return refused(),
            None => return waiting(),
        }
    }
    // Taken: its question is done (the same file sent again later is asked about again).
    if approved {
        let mut asks = s.inner.asks.lock().unwrap();
        if let Some(a) = asks.find(&device, &name, folder.as_deref(), b.size) {
            asks.done(&a.id);
        }
    }
    // The part file is made now, new: a folder it can't be written to says so at once, and a
    // part of that name already there (another device's file of the same name, sent at the
    // same moment and waiting for its approval) is never emptied: the app gives another name.
    let mut dest = dest;
    let mut part = uploads::part_of(&dest);
    let mut tries = 0;
    loop {
        // Its folder, and the part's: DDM's own temporary folder (on the same drive) when the
        // part waits there, as a download's does, which may not be made yet.
        for dir in [dest.parent(), part.parent()].into_iter().flatten() {
            let _ = tokio::fs::create_dir_all(dir).await;
        }
        let made = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .await;
        match made {
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 4 => {
                tries += 1;
                let Some(again) = place(
                    &s,
                    (&name, folder.as_deref()),
                    b.size,
                    (&dev.name, &dev.id),
                    true,
                )
                .await
                else {
                    return error(StatusCode::SERVICE_UNAVAILABLE, "no-answer");
                };
                dest = std::path::PathBuf::from(&again.path);
                part = uploads::part_of(&dest);
            }
            Err(e) => {
                tracing::warn!("remote control: an upload can't be written ({e})");
                return error(StatusCode::INSUFFICIENT_STORAGE, "cannot-write");
            }
        }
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
        folder,
        batch: b.batch.map(|m| m.chars().take(64).collect()),
        batch_files: b.batch_files,
        sha256: sha256_of(b.sha256.as_deref()),
        got: None,
    };
    s.inner.uploads.lock().unwrap().add(u.clone());
    {
        let mut t = s.inner.tracker.lock().unwrap();
        t.begin(&u.id, true, Instant::now());
        t.via(&u.id, via);
    }
    tracing::info!(
        "remote control: a file from a paired device started ({})",
        via.as_str()
    );
    // The app shows it at once (its row, its window, the tray's notification).
    s.inner.sink.wake();
    // An empty file is whole at once.
    if u.size == 0 {
        return finish(&s, u, via).await;
    }
    status_json(&u, via)
}

pub(super) async fn status(
    s: S,
    Paired(device): Paired,
    HowCame(via): HowCame,
    Path(id): Path<String>,
) -> Response {
    match s.inner.uploads.lock().unwrap().get(&id, &device) {
        Some(u) => status_json(&u, via),
        None => error(StatusCode::NOT_FOUND, "no-such-upload"),
    }
}

pub(super) async fn cancel(s: S, Paired(device): Paired, Path(id): Path<String>) -> Response {
    {
        let mut list = s.inner.uploads.lock().unwrap();
        if list.get(&id, &device).is_none() {
            return error(StatusCode::NOT_FOUND, "no-such-upload");
        }
        list.remove(&id);
    }
    s.inner.tracker.lock().unwrap().forget(&id);
    tracing::info!("remote control: a paired device cancelled a file it was sending");
    s.inner.sink.wake();
    StatusCode::NO_CONTENT.into_response()
}

/// A piece: written at its place as it comes; what came of it is kept even when the connection
/// drops midway (the device sends the rest again).
pub(super) async fn piece(
    s: S,
    Paired(device): Paired,
    HowCame(via): HowCame,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some(u) = s.inner.uploads.lock().unwrap().get(&id, &device) else {
        return error(StatusCode::NOT_FOUND, "no-such-upload");
    };
    if u.complete {
        return status_json(&u, via);
    }
    let range = headers
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(uploads::content_range);
    let Some((from, last, _)) = range.filter(|r| r.2 == u.size) else {
        return error(StatusCode::RANGE_NOT_SATISFIABLE, "bad-range");
    };
    s.inner.tracker.lock().unwrap().via(&id, via);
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
        // How it is going (speed, the last byte) and its checksum, as the bytes come.
        s.inner
            .tracker
            .lock()
            .unwrap()
            .came(&id, from + written, &chunk[..n], Instant::now());
        written += n as u64;
        if n < chunk.len() {
            failed = Some(error(StatusCode::BAD_REQUEST, "longer-than-its-range"));
            break;
        }
    }
    let _ = f.flush().await;
    drop(f);
    // What came is kept, whole or not (no longer counted as coming).
    let kept = s
        .inner
        .uploads
        .lock()
        .unwrap()
        .received(&id, from, from + written);
    s.inner.tracker.lock().unwrap().recorded(&id, written);
    let Some(u) = kept else {
        return error(StatusCode::NOT_FOUND, "no-such-upload");
    };
    if let Some(e) = failed {
        return e;
    }
    if written < want {
        return error(StatusCode::BAD_REQUEST, "cut-short");
    }
    if u.whole() {
        return finish(&s, u, via).await;
    }
    status_json(&u, via)
}

/// Every byte came: checked (its SHA-256, against the phone's when it gave one), then the file
/// takes its name (another one if the name was taken meanwhile), the app lists it, it is
/// remembered, the device hears it (events).
async fn finish(s: &super::State, u: Upload, via: Via) -> Response {
    let (hasher, from) = {
        let mut t = s.inner.tracker.lock().unwrap();
        t.checking(&u.id, true);
        t.take_hash(&u.id)
    };
    s.inner.sink.wake();
    let part = u.part.clone();
    let got =
        tokio::task::spawn_blocking(move || crate::receiving::finish_hash(hasher, &part, from))
            .await;
    let got = match got {
        Ok(Ok(h)) => h,
        _ => {
            s.inner.tracker.lock().unwrap().checking(&u.id, false);
            tracing::warn!("remote control: an upload can't be read back to check it");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-read");
        }
    };
    if u.sha256.as_ref().is_some_and(|want| *want != got) {
        s.inner.uploads.lock().unwrap().reset(&u.id);
        s.inner.tracker.lock().unwrap().mismatch(&u.id);
        s.inner.sink.wake();
        tracing::warn!(
            "remote control: a file from a paired device didn't match its checksum: sent again"
        );
        return error(StatusCode::UNPROCESSABLE_ENTITY, "checksum-mismatch");
    }
    let mut dest = u.dest.clone();
    if tokio::fs::metadata(&dest).await.is_ok()
        && let Some(p) = place(
            s,
            (&u.name, u.folder.as_deref()),
            u.size,
            (&u.device_name, &u.device),
            true,
        )
        .await
    {
        dest = p.path.into();
    }
    // Its name taken, never by replacing a file there (one that came meanwhile, a question about
    // a new name unanswered): a hard link the system refuses over a taken name, then the next
    // free numbered name; a drive without hard links gets the rename after a last look.
    let (part, want) = (u.part.clone(), dest.clone());
    let placed = tokio::task::spawn_blocking(move || put_new(&part, &want))
        .await
        .map_err(std::io::Error::other)
        .and_then(|r| r);
    let dest = match placed {
        Ok(at) => at,
        Err(e) => {
            s.inner.tracker.lock().unwrap().checking(&u.id, false);
            tracing::warn!("remote control: an upload can't take its name ({e})");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot-write");
        }
    };
    s.inner
        .uploads
        .lock()
        .unwrap()
        .finished(&u.id, &dest, Some(got.clone()));
    s.inner.tracker.lock().unwrap().checking(&u.id, false);
    s.inner
        .history
        .lock()
        .unwrap()
        .add(crate::history::Received {
            device: u.device.clone(),
            device_name: u.device_name.clone(),
            name: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| u.name.clone()),
            folder: u.folder.clone(),
            size: u.size,
            path: dest.clone(),
            sha256: Some(got.clone()),
            verified: u.sha256.is_some(),
            at: crate::devices::now().max(0) as u64,
            via: Some(via.as_str().to_owned()),
            batch: u.batch.clone(),
        });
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
    done.got = Some(got);
    let mut status = done.status();
    status.via = Some(via.as_str().to_owned());
    crate::events::send(
        &s.inner,
        Some(&u.device),
        "upload",
        serde_json::to_string(&status).unwrap_or_default(),
    );
    json(serde_json::to_string(&status).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    /// A file from a phone takes its name only where nothing has it: one that came there
    /// meanwhile (the browser's download of the same name) stays as it was, and the phone's file
    /// takes the next free numbered name.
    #[test]
    fn an_upload_never_replaces_a_file_that_came_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("photo.jpg.ddm.part");
        std::fs::write(&part, b"phone").unwrap();
        let dest = dir.path().join("photo.jpg");
        std::fs::write(&dest, b"browser").unwrap();
        let at = super::put_new(&part, &dest).unwrap();
        assert_eq!(at, dir.path().join("photo (1).jpg"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"browser");
        assert_eq!(std::fs::read(&at).unwrap(), b"phone");
        assert!(!part.exists());
    }
}
