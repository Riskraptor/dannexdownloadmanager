//! The page's own files, built into DDM: the page (also at `/share`, where a phone's share
//! sheet opens it), its scripts and style, the icons, the installed app's manifest and service
//! worker, and the authority's certificate a phone installs to trust DDM (`/ca.crt`).

use std::sync::Arc;

use axum::Router;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use super::State;

/// A file of the page: where it is served and what it is.
struct Asset {
    path: &'static str,
    kind: &'static str,
    body: &'static [u8],
}

const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const PNG: &str = "image/png";

macro_rules! web {
    ($file:literal) => {
        include_bytes!(concat!("../../web/", $file))
    };
}

/// Every file, by its path. The scripts run in this order, in one scope (`index.html`).
const ASSETS: &[Asset] = &[
    Asset {
        path: "/",
        kind: HTML,
        body: web!("index.html"),
    },
    // A link shared from another app (the manifest's `share_target`): the page, which reads it.
    Asset {
        path: "/share",
        kind: HTML,
        body: web!("index.html"),
    },
    Asset {
        path: "/app.css",
        kind: "text/css; charset=utf-8",
        body: web!("app.css"),
    },
    Asset {
        path: "/js/core.js",
        kind: JS,
        body: web!("js/core.js"),
    },
    Asset {
        path: "/js/pair.js",
        kind: JS,
        body: web!("js/pair.js"),
    },
    Asset {
        path: "/js/list.js",
        kind: JS,
        body: web!("js/list.js"),
    },
    Asset {
        path: "/js/add.js",
        kind: JS,
        body: web!("js/add.js"),
    },
    Asset {
        path: "/js/share.js",
        kind: JS,
        body: web!("js/share.js"),
    },
    Asset {
        path: "/js/sent.js",
        kind: JS,
        body: web!("js/sent.js"),
    },
    Asset {
        path: "/js/install.js",
        kind: JS,
        body: web!("js/install.js"),
    },
    Asset {
        path: "/js/main.js",
        kind: JS,
        body: web!("js/main.js"),
    },
    Asset {
        path: "/sw.js",
        kind: JS,
        body: web!("sw.js"),
    },
    Asset {
        path: "/manifest.webmanifest",
        kind: "application/manifest+json",
        body: web!("manifest.webmanifest"),
    },
    // The app's icon (art/), for the page's tab.
    Asset {
        path: "/icon.png",
        kind: PNG,
        body: include_bytes!("../../../app/assets/icons/app/mdm-256.png"),
    },
    Asset {
        path: "/icon-192.png",
        kind: PNG,
        body: web!("icon-192.png"),
    },
    Asset {
        path: "/icon-512.png",
        kind: PNG,
        body: web!("icon-512.png"),
    },
    // Full-bleed: a launcher cuts it to its own shape.
    Asset {
        path: "/icon-maskable.png",
        kind: PNG,
        body: web!("icon-maskable.png"),
    },
    Asset {
        path: "/apple-touch-icon.png",
        kind: PNG,
        body: web!("apple-touch-icon.png"),
    },
];

/// `router` with every file's route and the certificate's.
pub(super) fn routes(router: Router<Arc<State>>) -> Router<Arc<State>> {
    let mut router = router.route("/ca.crt", get(certificate));
    for a in ASSETS {
        router = router.route(
            a.path,
            get(move || async move { ([(header::CONTENT_TYPE, a.kind)], a.body).into_response() }),
        );
    }
    router
}

/// The authority's certificate, which a phone installs to trust DDM's page (it is public: it
/// proves nothing to anyone but the phone that installs it).
async fn certificate(s: axum::extract::State<Arc<State>>) -> Response {
    let ca = s.inner.state.lock().unwrap().ca.clone();
    let Some(ca) = ca else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut res = (*ca).clone().into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/x-x509-ca-cert"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"Dannex-Download-Manager.crt\""),
    );
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The service worker keeps exactly the page's own files.
    #[test]
    fn the_worker_keeps_the_page() {
        let sw = std::str::from_utf8(web!("sw.js")).unwrap();
        let list = sw
            .split("const PAGE = [")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        for item in list.split(',') {
            let item = item.trim().trim_matches('\'');
            let path = format!("/{}", item.trim_start_matches("./"));
            assert!(
                ASSETS.iter().any(|a| a.path == path),
                "the worker keeps {item}, which isn't served"
            );
        }
        let page = std::str::from_utf8(web!("index.html")).unwrap();
        for a in ASSETS.iter().filter(|a| a.path.starts_with("/js/")) {
            assert!(
                page.contains(&format!("src=\"{}\"", &a.path[1..])),
                "{}",
                a.path
            );
            assert!(list.contains(&a.path[1..]), "the worker keeps {}", a.path);
        }
    }
}
