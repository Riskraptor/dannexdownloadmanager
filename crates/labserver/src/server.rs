//! The lab HTTP server: generated files with Range support, a request log, and fault injection.
//!
//! Routes (every parameter is listed by `GET /`, [`HELP`]):
//! - `GET|HEAD /gen/{size}[/{name}]?seed=N&<file params>&<faults>` — deterministic content (see
//!   `content`); the file params shape its headers (`cd`, `cdstar`, `inline`)
//! - `POST /form/{size}[/{name}]?need=FIELD=VALUE[&see_other=1]&<as /gen>` — the same file, only
//!   for a form post that carries `FIELD=VALUE`
//! - `GET /files/{name}` — a real file from `--files DIR` (Range too; 404 without it): archives
//!   for the link grabber's tests
//! - `GET /redirect?to=URL[&ttl_ms=N][&uses=N][&code=3xx]` — a redirect (302 unless `code` says)
//!   to `URL` (cross-host redirects, credential scoping); with `ttl_ms` the target gets
//!   `expires=<unix ms>` and answers 403 after it (signed CDN links); with `uses` it is a link of
//!   its own that answers 403 after N requests (a link that expires however slow the machine)
//! - `GET /hop?to=URL&how=meta|header[&wait=S][&cookie=N=V]` — a page that sends the browser on to
//!   `URL` itself (`<meta http-equiv="refresh">` or a `Refresh` header), as download sites' waiting pages do
//! - `GET /fresh?file=PATH[&budget=SIZE]` — a file host's download page whose link is a fresh
//!   signed link each time, expiring after SIZE bytes (`budget=`); `/fresh/go` redirects to one
//! - `GET /page`, `/formpage`, `/cookie`, `/assets/*` — web pages for the browser tests (`pages`)
//! - `GET /hls/*`, `/dash/*` — adaptive streams (`streams`); `/hls2/*`, `/dash2/*` the same with
//!   no `.m3u8`/`.mpd` in their addresses, served as text/plain or octet-stream (#171)
//! - `GET /tube/_stream`, `/tube/{id}/{file}` — a streaming site's one-time page and its stream
//!   in disguise, its network going away for a while (`tube`)
//! - Google Drive's addresses on its own host names (`drive`): links, the virus-scan and quota
//!   pages, Docs exports, the sign-in page
//! - `GET /site/…`, `/robots.txt` — a small web site for the site grabber's tests (`site`)
//! - `GET /_log` — the request log as JSON; `DELETE /_log` clears it
//!
//! Every request is logged except `/`, `/_log` and `/redirect` (the engine's tests read the log
//! as the requests that reached the files, the redirect hop excluded).

use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use axum::body::{Body, HttpBody};
use axum::extract::{ConnectInfo, Path, RawQuery, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use bytes::Bytes;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::content;
use crate::faults::{Faults, every, has_cookie, parse_flag};
use crate::{debrid, drive, media, pages, streams, tube};

mod clients;
mod files;
mod help;
mod links;
mod log;
mod query;
mod routes;
mod serve;
mod slots;
mod state;
#[cfg(test)]
mod tests;
mod tls;
mod transfer;

pub use self::clients::Client;
pub use self::help::*;
pub use self::log::*;
pub(crate) use self::query::*;
pub(crate) use self::serve::*;
pub use self::slots::*;
pub use self::state::*;

// What only the parts share (each takes it, and this module's imports, with `use super::*`).
use self::clients::{Dead, Line};
use self::files::*;
use self::links::*;
use self::routes::*;
use self::tls::*;
use self::transfer::*;

/// A running lab server. Stops when dropped.
pub struct LabServer {
    addr: SocketAddr,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
    /// Over HTTPS (`Config::tls`): the test CA's certificate (DER).
    ca: Option<Vec<u8>>,
}

impl LabServer {
    pub async fn start(cfg: Config) -> io::Result<Self> {
        let listener = TcpListener::bind(cfg.bind).await?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            faults: RwLock::new(cfg.faults),
            faults_changed: Notify::new(),
            pending: Arc::default(),
            rss_dir: cfg.rss_dir,
            started: Instant::now(),
            requests: AtomicU64::new(0),
            sent_total: AtomicU64::new(0),
            seq: AtomicU64::new(0),
            used_once: Mutex::default(),
            link_uses: Mutex::default(),
            link_bytes: Mutex::default(),
            conn_reqs: Mutex::default(),
            active: Mutex::default(),
            clients: RwLock::default(),
            log: Mutex::default(),
            on_log: cfg.on_log,
            drive_uuids: Mutex::default(),
            files: cfg.files,
            browser_tls: Mutex::default(),
        });
        let tls = match cfg.tls {
            true => Some(crate::ftp::certificate().map_err(io::Error::other)?),
            false => None,
        };
        let app = routes(&shared);
        let ca = tls.as_ref().map(|(_, ca)| ca.clone());
        let task = match tls {
            None => tokio::spawn(async move {
                let svc = app.into_make_service_with_connect_info::<SocketAddr>();
                if let Err(e) = axum::serve(listener, svc).await {
                    eprintln!("labserver: {e}");
                }
            }),
            Some((mut config, _)) => {
                if cfg.h2 {
                    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
                }
                let rate = cfg.conn_rate.filter(|r| *r > 0);
                tokio::spawn(serve_tls(
                    listener,
                    app,
                    Arc::new(config),
                    shared.clone(),
                    rate,
                ))
            }
        };
        Ok(LabServer {
            addr,
            shared,
            task,
            ca,
        })
    }

    /// Over HTTPS (`Config::tls`): the test CA's certificate (DER); a client trusting it trusts
    /// this server as `localhost`.
    pub fn ca_der(&self) -> Option<Vec<u8>> {
        self.ca.clone()
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// `http://<addr><path>`; `path` starts with `/`.
    /// The address of `path` (starting with `/`): `http://127.0.0.1:port`, or over HTTPS
    /// `https://localhost:port` (the certificate's name).
    pub fn url(&self, path: &str) -> String {
        match self.ca {
            None => format!("http://{}{}", self.addr, path),
            Some(_) => format!("https://localhost:{}{}", self.addr.port(), path),
        }
    }

    pub fn log(&self) -> Vec<LogEntry> {
        self.shared.log.lock().unwrap().clone()
    }

    pub fn clear_log(&self) {
        self.shared.log.lock().unwrap().clear();
    }

    /// Resolves once every request begun so far is in the log, and has given back its
    /// `max_conns` slot. A response is logged when its body is dropped, which can trail the
    /// client: after a download is stopped, the server sees its connections close only as it
    /// next writes to them.
    pub async fn settled(&self) {
        let pending = &self.shared.pending;
        loop {
            let changed = pending.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if pending.count.load(Ordering::SeqCst) == 0 {
                return;
            }
            changed.await;
        }
    }

    /// Take one of `ip`'s `max_conns` slots, as another client's response would, until the
    /// guard is dropped: a test holds a slot for exactly as long as it needs.
    pub fn hold_slot(&self, ip: IpAddr) -> SlotHold {
        SlotHold {
            _slot: ActiveSlot::take(&self.shared, ip),
        }
    }

    /// The server-wide faults (`--faults`, [`Config::faults`]).
    pub fn faults(&self) -> Faults {
        self.shared.faults()
    }

    /// Change the server-wide faults for the requests from now on, and lift a `stall_at` that
    /// responses are waiting at.
    pub fn set_faults(&self, faults: Faults) {
        *self.shared.faults.write().unwrap() = faults;
        self.shared.faults_changed.notify_waiters();
    }

    /// Resolves when the server task ends (only on error; runs until dropped otherwise).
    pub async fn wait(&mut self) {
        let _ = (&mut self.task).await;
    }
}

impl Drop for LabServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
