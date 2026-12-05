//! Pages for what a browser's extension must catch as the browser does (tools/extension/e2e.mjs):
//! - `GET /catch/sw?manifest=PATH`: a player whose requests go through the page's service worker
//!   (`/catch/sw.js`): the browser sees them as the worker's, with no tab;
//! - `GET /catch/srcdoc?manifest=PATH`: a player in an inline frame (`<iframe srcdoc>`), which has
//!   no address of its own (`about:srcdoc`);
//! - `GET /catch/button?file=PATH`: a button whose script starts a download, no link naming it.
//!
//! `PATH` is an address on this server (it starts with `/`). Scripts are files
//! (`/assets/catch.js`, `/assets/stream.js`), never inline.

use axum::extract::RawQuery;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The page's worker: the stream's requests fetched again by it.
const WORKER: &str = "\"use strict\";\n\
self.addEventListener(\"install\", () => self.skipWaiting());\n\
self.addEventListener(\"activate\", (e) => e.waitUntil(self.clients.claim()));\n\
self.addEventListener(\"fetch\", (e) => {\n\
  const p = new URL(e.request.url).pathname;\n\
  if (p.startsWith(\"/hls/\") || p.startsWith(\"/tube/\")) e.respondWith(fetch(e.request));\n\
});\n";

/// Escapes text for HTML content and double-quoted attributes.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The query's `name`, if it is an address on this server.
fn path_of(q: Option<String>, name: &str) -> Option<String> {
    let pairs: Vec<(String, String)> = q
        .and_then(|q| serde_urlencoded::from_str(&q).ok())
        .unwrap_or_default();
    pairs
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
        .filter(|v| v.starts_with('/') && !v.starts_with("//") && v.len() <= 2000)
}

fn page(title: &str, body: &str) -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        format!(
            "<!doctype html><meta charset=utf-8><title>{}</title>\
             <link rel=stylesheet href=/assets/page.css><body>{body}",
            esc(title)
        ),
    )
        .into_response()
}

/// `GET /catch/sw?manifest=PATH`.
pub(crate) async fn worker_page(RawQuery(q): RawQuery) -> Response {
    let Some(manifest) = path_of(q, "manifest") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    page(
        "Lab service worker player",
        &format!(
            "<video id=player width=640 height=360 controls></video>\
             <script src=/assets/catch.js data-worker=/catch/sw.js data-stream=\"{}\"></script>",
            esc(&manifest)
        ),
    )
}

/// `GET /catch/sw.js`: the worker.
pub(crate) async fn worker() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        WORKER,
    )
        .into_response()
}

/// `GET /catch/srcdoc?manifest=PATH`.
pub(crate) async fn srcdoc_page(RawQuery(q): RawQuery) -> Response {
    let Some(manifest) = path_of(q, "manifest") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // The frame's own document, written into its attribute (escaped once more there).
    let inner = format!(
        "<!doctype html><link rel=stylesheet href=/assets/page.css><body>\
         <video id=player width=640 height=360 controls></video>\
         <script src=/assets/stream.js data-manifest=\"{}\" data-kind=hls data-player=player></script>",
        esc(&manifest)
    );
    page(
        "Lab inline frame player",
        &format!(
            "<iframe id=frame title=player width=680 height=400 srcdoc=\"{}\"></iframe>",
            esc(&inner)
        ),
    )
}

/// `GET /catch/button?file=PATH`.
pub(crate) async fn button_page(RawQuery(q): RawQuery) -> Response {
    let Some(file) = path_of(q, "file") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    page(
        "Lab download button",
        &format!(
            "<p><button id=get type=button>Download</button></p>\
             <script src=/assets/catch.js data-file=\"{}\"></script>",
            esc(&file)
        ),
    )
}
