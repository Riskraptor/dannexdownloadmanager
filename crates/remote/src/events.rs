//! `GET /api/events`: what a paired device hears without asking (Server-Sent Events), while its
//! app holds it open: `outbox` (the files and links sent to it, whole, when they change), `list`
//! (the download list as `/api/list` gives it, when it changed, at most once a second: asked of
//! the app only while someone listens), `upload` (one of its uploads became whole), and `ping`
//! every 15 s while nothing else is said (so a connection that died is noticed on both sides).

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::Inner;

/// One event: for one device (its id) or every one.
#[derive(Clone, Debug)]
pub struct Event {
    pub to: Option<String>,
    pub name: &'static str,
    pub data: String,
}

/// How many events wait for a slow listener before the oldest are skipped (it then gets the
/// next whole state: each event says the whole of what it is about).
const BACKLOG: usize = 256;
/// A heartbeat this often.
const PING: Duration = Duration::from_secs(15);
/// The list is asked of the app this often while someone listens.
const LIST_EVERY: Duration = Duration::from_secs(1);

pub(crate) fn channel() -> tokio::sync::broadcast::Sender<Event> {
    tokio::sync::broadcast::channel(BACKLOG).0
}

/// Tells `to` (or every device) `name` with `data` (JSON).
pub(crate) fn send(inner: &Inner, to: Option<&str>, name: &'static str, data: String) {
    let _ = inner.events.send(Event {
        to: to.map(str::to_owned),
        name,
        data,
    });
}

fn frame(name: &str, data: &str) -> Bytes {
    // A data line can't hold a line break: JSON from serde has none.
    Bytes::from(format!(
        "event: {name}\ndata: {}\n\n",
        data.replace('\n', " ")
    ))
}

/// The stream for `device`: its outbox at once, then what happens.
pub(crate) fn stream(inner: Arc<Inner>, device: String) -> Response {
    let mut rx = inner.events.subscribe();
    watch_list(&inner);
    // The events go through a channel the response reads: the receiver and the waits live in a
    // task of their own, which ends when the device goes (the channel closes).
    let (tx, out) = tokio::sync::mpsc::channel::<Bytes>(64);
    let first = frame("outbox", &crate::http::outbox_json(&inner, &device));
    // The device is here while it listens (the app says so before sending it a file).
    let here = Listening::new(inner.clone(), device.clone());
    tokio::spawn(async move {
        let _here = here;
        if tx.send(first).await.is_err() {
            return;
        }
        loop {
            let got = tokio::time::timeout(PING, rx.recv()).await;
            let f = match got {
                Err(_) => frame("ping", "{}"),
                Ok(Ok(e)) if e.to.as_deref().is_none_or(|t| t == device) => frame(e.name, &e.data),
                Ok(Ok(_)) => continue,
                // Fell behind: the whole outbox again (lists come again by themselves).
                Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {
                    frame("outbox", &crate::http::outbox_json(&inner, &device))
                }
                Ok(Err(_)) => return,
            };
            if tx.send(f).await.is_err() {
                return;
            }
        }
    });
    let body = futures::stream::unfold(out, |mut out| async move {
        out.recv().await.map(|b| (Ok::<_, std::io::Error>(b), out))
    });
    let mut res = Response::new(Body::from_stream(body));
    *res.status_mut() = StatusCode::OK;
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, "text/event-stream".parse().unwrap());
    h.insert("x-accel-buffering", "no".parse().unwrap());
    res.into_response()
}

/// A device listening (its events open): counted while it lasts (`Inner::listening`), the app
/// woken as it comes and goes (Send to phone says whether the phone is here or away).
struct Listening {
    inner: Arc<Inner>,
    device: String,
}

impl Listening {
    fn new(inner: Arc<Inner>, device: String) -> Listening {
        *inner
            .listening
            .lock()
            .unwrap()
            .entry(device.clone())
            .or_default() += 1;
        inner.sink.wake();
        Listening { inner, device }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        let mut l = self.inner.listening.lock().unwrap();
        if let Some(n) = l.get_mut(&self.device) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                l.remove(&self.device);
            }
        }
        drop(l);
        // Seen until now: "away since" counts from here.
        self.inner.devices.lock().unwrap().touch(&self.device);
        self.inner.sink.wake();
    }
}

/// While anyone listens, the app's list is asked once a second and told when it changed.
fn watch_list(inner: &Arc<Inner>) {
    let mut running = inner.list_watch.lock().unwrap();
    if *running {
        return;
    }
    *running = true;
    let weak = Arc::downgrade(inner);
    inner.rt.spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(LIST_EVERY).await;
            let Some(inner) = weak.upgrade() else { return };
            if inner.events.receiver_count() == 0 {
                *inner.list_watch.lock().unwrap() = false;
                return;
            }
            let cmd = mdm_ipc::Command {
                query: Some("list".into()),
                ..Default::default()
            };
            let Some(list) = crate::http::ask_app(&inner, cmd).await else {
                continue;
            };
            if list != last {
                last = list.clone();
                send(&inner, None, "list", list);
            }
        }
    });
}
