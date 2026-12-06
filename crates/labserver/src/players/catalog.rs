//! The players lab's pages: what each plays and how, its title (which names the file), and what
//! DDM should make of it (`/players/list.json`, read by tools/extension/e2e.mjs).

use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use super::{Rules, host_of, other_host};

/// What a page is and what DDM should make of it.
#[derive(Serialize)]
pub(crate) struct Page {
    /// Its address: `/players/{name}`.
    pub name: &'static str,
    /// Its `<title>`: the downloaded file is named after it.
    pub title: &'static str,
    /// What it is, in plain words (docs/players-checked.md).
    pub about: &'static str,
    /// Its rules, as given to its address (`super::Rules`).
    pub rules: &'static str,
    /// The button shows over its player.
    pub button: bool,
    /// The stream is downloaded whole (a live one isn't: it has no end).
    pub download: bool,
    /// The file's type.
    pub ext: &'static str,
    /// Where its player is: `#id`, `frame:#id` (in the page's `#frame`), `shadow:#host` (the
    /// `<video>` in that element's open shadow root).
    pub player: &'static str,
    /// How long the clicked player's video is, in seconds.
    pub secs: u32,
    /// The videos the menu's "Download all" downloads (its players' streams), each one's length
    /// in seconds; none: not offered (one stream).
    pub all: &'static [u32],
    #[serde(skip)]
    body: fn(&Ctx) -> String,
}

/// A page being made: its stream's id, its host, the media's host, its rules' query.
pub(crate) struct Ctx {
    id: String,
    host: String,
    other: String,
    q: String,
    rules: Rules,
}

impl Ctx {
    /// The address of the media's `file` (`master`: the master playlist, by its address with or
    /// without an extension).
    fn media(&self, file: &str) -> String {
        let path = match file {
            "master" if self.rules.noext => format!("aes/0/{}", self.rules.hex()),
            "master" => "master.m3u8".into(),
            other => other.to_owned(),
        };
        let q = if self.q.is_empty() {
            String::new()
        } else {
            format!("?{}", self.q)
        };
        esc(&format!(
            "http://{}/players/m/{}/{path}{q}",
            self.other, self.id
        ))
    }

    /// Another stream of the same page's: the same rules, another id (and `extra` rules).
    fn other_stream(&self, suffix: &str, extra: &str, file: &str) -> String {
        let q = [self.q.as_str(), extra]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("&");
        let r = Rules::of(Some(&q), Some(&format!("{}{suffix}", self.id))).unwrap_or_default();
        let ctx = Ctx {
            id: r.id.clone(),
            host: self.host.clone(),
            other: self.other.clone(),
            q: Rules::query(Some(&q)),
            rules: r,
        };
        ctx.media(file)
    }

    /// A page of this lab in a frame: `/players/{name}` on `host`, as a frame (no title).
    fn frame(&self, host: &str, name: &str) -> String {
        let q = if self.q.is_empty() {
            String::new()
        } else {
            format!("&{}", self.q)
        };
        esc(&format!(
            "http://{host}/players/{name}?id={}&frame=1{q}",
            self.id
        ))
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

const VIDEO: &str = "<video id=player width=640 height=360 controls muted></video>";

fn script(mode: &str, src: &str, more: &str) -> String {
    format!("<script src=/assets/players.js data-mode={mode} data-src=\"{src}\"{more}></script>")
}

fn progressive(c: &Ctx) -> String {
    format!("{VIDEO}{}", script("file", &c.media("clip.mp4"), ""))
}
fn hls(c: &Ctx) -> String {
    format!("{VIDEO}{}", script("fetch", &c.media("master"), ""))
}
fn native(c: &Ctx) -> String {
    format!("{VIDEO}{}", script("native", &c.media("master"), ""))
}
fn live(c: &Ctx) -> String {
    format!("{VIDEO}{}", script("live", &c.media("master"), ""))
}
fn mse(c: &Ctx) -> String {
    format!("{VIDEO}{}", script("mse", &c.media("master"), ""))
}
fn dash(c: &Ctx) -> String {
    format!(
        "{VIDEO}{}",
        script("mse", &c.media("manifest.mpd"), " data-kind=dash")
    )
}
fn frame(c: &Ctx) -> String {
    format!(
        "<iframe id=frame src=\"{}\" width=640 height=360 style=\"border:0\"></iframe>",
        c.frame(&c.host, "hls")
    )
}
fn xframe(c: &Ctx) -> String {
    format!(
        "<iframe id=frame src=\"{}\" width=640 height=360 style=\"border:0\" \
         allow=autoplay></iframe>",
        c.frame(&c.other, "hls")
    )
}
fn shadow(c: &Ctx) -> String {
    format!(
        "<div id=box></div>{}",
        script("fetch", &c.media("master"), " data-root=box")
    )
}
fn with_worker(c: &Ctx) -> String {
    format!(
        "{VIDEO}{}",
        script("fetch", &c.media("master"), " data-worker=/players/sw.js")
    )
}
fn small(c: &Ctx) -> String {
    format!(
        "<p>Two players nobody sees: one of 2 by 2 pixels, one not shown.</p>\
         <video id=player width=2 height=2 muted></video>\
         <video id=gone width=640 height=360 style=\"display:none\" muted></video>{}{}",
        script("fetch", &c.media("master"), ""),
        script(
            "fetch",
            &c.other_stream("-gone", "", "master"),
            " data-video=gone"
        ),
    )
}
fn many(c: &Ctx) -> String {
    format!(
        "{VIDEO}<video id=second width=640 height=360 controls muted></video>{}{}",
        script("fetch", &c.media("master"), ""),
        script(
            "mse",
            &c.other_stream("-2", "fmt=cmaf&pieces=3", "master"),
            " data-video=second"
        ),
    )
}
fn swap(c: &Ctx) -> String {
    format!(
        "{VIDEO}{}",
        script(
            "fetch",
            &c.media("master"),
            &format!(
                " data-swap=\"{}\" data-swap-mode=mse",
                c.other_stream("-b", "fmt=cmaf&pieces=3", "master")
            )
        )
    )
}

/// Every page, in the order the table lists them.
pub(crate) const PAGES: &[Page] = &[
    Page {
        name: "progressive",
        title: "Harbor Lights progressive - Players Lab",
        about: "A plain MP4 the <video> plays itself, from another origin that wants the page as Referer",
        rules: "guard=1",
        button: true,
        download: true,
        ext: "mp4",
        player: "#player",
        secs: 16,
        all: &[],
        body: progressive,
    },
    Page {
        name: "hls",
        title: "Harbor Lights HLS - Players Lab",
        about: "HLS (master and media playlists, MPEG-TS pieces) fetched by the page's player (hls.js's way), from another origin that wants the page's Referer and Origin",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: hls,
    },
    Page {
        name: "owner",
        title: "Harbor Lights owner case - Players Lab",
        about: "The owner's case copied: addresses with no extension (/aes/0/<hex>), AES-128 with its key on the page's host behind the page's cookie, a CDN that wants the page's Referer, Origin and a browser's User-Agent and refuses more than 4 connections",
        rules: "guard=1&origin=1&ua=1&key=1&cookie=1&noext=1&conns=4&slow_ms=40",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: hls,
    },
    Page {
        name: "native",
        title: "Harbor Lights native - Players Lab",
        about: "The same stream played by the browser itself (<video src=playlist>, Chrome and Safari; Firefox fetches it as hls.js does), its playlists served as application/octet-stream with no extension",
        rules: "guard=1&ua=1&key=1&cookie=1&noext=1&ptype=octet",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: native,
    },
    Page {
        name: "live",
        title: "Harbor Lights live - Players Lab",
        about: "A live HLS stream (a window of pieces that moves on, no end)",
        rules: "guard=1&live=1",
        button: true,
        download: false,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: live,
    },
    Page {
        name: "cmaf",
        title: "Harbor Lights CMAF - Players Lab",
        about: "fMP4 (CMAF) HLS fed to a MediaSource (it plays), from another origin",
        rules: "guard=1&origin=1&fmt=cmaf",
        button: true,
        download: true,
        ext: "mp4",
        player: "#player",
        secs: 16,
        all: &[],
        body: mse,
    },
    Page {
        name: "dash",
        title: "Harbor Lights DASH - Players Lab",
        about: "DASH (a template of fMP4 pieces) fed to a MediaSource (dash.js's way), from another origin",
        rules: "guard=1&origin=1&fmt=cmaf",
        button: true,
        download: true,
        ext: "mp4",
        player: "#player",
        secs: 16,
        all: &[],
        body: dash,
    },
    Page {
        name: "once",
        title: "Harbor Lights once - Players Lab",
        about: "Playlists that answer once (the player's request), then 404",
        rules: "once=1",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: hls,
    },
    Page {
        name: "token",
        title: "Harbor Lights token - Players Lab",
        about: "Pieces at signed addresses that expire 90 s after the playlist gave them",
        rules: "guard=1&expire=90",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: hls,
    },
    Page {
        name: "frame",
        title: "Harbor Lights frame - Players Lab",
        about: "The HLS player in a frame of the page's own origin, the frame with no title",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "ts",
        player: "frame:#player",
        secs: 16,
        all: &[],
        body: frame,
    },
    Page {
        name: "xframe",
        title: "Harbor Lights embedded - Players Lab",
        about: "The HLS player embedded from another origin (a cross-origin frame with no title; the page has it)",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "ts",
        player: "frame:#player",
        secs: 16,
        all: &[],
        body: xframe,
    },
    Page {
        name: "shadow",
        title: "Harbor Lights shadow - Players Lab",
        about: "The player's <video> in an open shadow root (a web component's)",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "ts",
        player: "shadow:#box",
        secs: 16,
        all: &[],
        body: shadow,
    },
    Page {
        name: "worker",
        title: "Harbor Lights worker - Players Lab",
        about: "The player's requests carried by the page's service worker (the browser sees them with no tab)",
        rules: "guard=1",
        button: true,
        download: true,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: with_worker,
    },
    Page {
        name: "small",
        title: "Harbor Lights hidden - Players Lab",
        about: "Two players nobody sees (2 by 2 pixels, not shown): no button over either",
        rules: "guard=1",
        button: false,
        download: false,
        ext: "ts",
        player: "#player",
        secs: 16,
        all: &[],
        body: small,
    },
    Page {
        name: "many",
        title: "Harbor Lights two players - Players Lab",
        about: "Two players on one page (HLS with MPEG-TS, 16 s, then CMAF, 12 s): the second's button gives the second's stream",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "mp4",
        player: "#second",
        secs: 12,
        all: &[16, 12],
        body: many,
    },
    Page {
        name: "swap",
        title: "Harbor Lights swapped - Players Lab",
        about: "A player that swaps its stream after a moment (MPEG-TS, 16 s, then CMAF, 12 s): the button gives the one it plays now; the page loaded both (Download all)",
        rules: "guard=1&origin=1",
        button: true,
        download: true,
        ext: "mp4",
        player: "#player",
        secs: 12,
        all: &[16, 12],
        body: swap,
    },
];

/// `GET /players/`: the pages, each with its address.
pub(crate) async fn index() -> Response {
    let mut body = String::from(
        "<!doctype html><meta charset=utf-8><title>Players lab</title>\
         <link rel=stylesheet href=/assets/page.css><body><h1>Players lab</h1><ul>",
    );
    for p in PAGES {
        body += &format!(
            "<li><a href=\"/players/{n}?id=try-{n}&amp;{q}\">{n}</a>: {a}</li>",
            n = p.name,
            q = esc(p.rules),
            a = esc(p.about)
        );
    }
    body += "</ul>";
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

/// `GET /players/list.json`.
pub(crate) async fn list() -> Response {
    axum::Json(PAGES).into_response()
}

/// `GET /players/{name}?id=ID&<rules>`: the page (`frame=1`: as a frame, no title); the page's
/// cookie is set for its key (`cookie`).
pub(crate) async fn page(
    Path(name): Path<String>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(p) = PAGES.iter().find(|p| p.name == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Its rules as given, else its own.
    let raw = raw.unwrap_or_default();
    let given = if raw.split('&').any(|kv| {
        let k = kv.split('=').next().unwrap_or("");
        k != "id" && k != "frame" && !k.is_empty()
    }) {
        raw.clone()
    } else {
        format!("{raw}&{}", p.rules)
    };
    let Some(rules) = Rules::of(Some(&given), None) else {
        return (
            StatusCode::BAD_REQUEST,
            "id=ID (letters, digits, - and _)\n",
        )
            .into_response();
    };
    let host = host_of(&headers);
    let ctx = Ctx {
        id: rules.id.clone(),
        other: other_host(&host),
        host,
        q: Rules::query(Some(&given)),
        rules,
    };
    let in_frame = raw.split('&').any(|kv| kv == "frame=1");
    let title = if in_frame {
        String::new()
    } else {
        format!("<title>{}</title>", esc(p.title))
    };
    let style = if in_frame {
        "<style>body{margin:0}</style>"
    } else {
        "<link rel=stylesheet href=/assets/page.css>"
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8>{title}{style}<body>{}",
        (p.body)(&ctx)
    );
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response();
    if ctx.rules.cookie {
        let cookie = format!("plkey={}; Path=/; SameSite=Lax", ctx.id);
        if let Ok(v) = header::HeaderValue::from_str(&cookie) {
            r.headers_mut().insert(header::SET_COOKIE, v);
        }
    }
    r
}

/// The `worker` page's service worker: every request of its pages fetched again by it.
const WORKER: &str = "\"use strict\";\n\
self.addEventListener(\"install\", () => self.skipWaiting());\n\
self.addEventListener(\"activate\", (e) => e.waitUntil(self.clients.claim()));\n\
self.addEventListener(\"fetch\", (e) => {\n\
  if (new URL(e.request.url).pathname.startsWith(\"/players/m/\")) e.respondWith(fetch(e.request));\n\
});\n";

/// `GET /players/sw.js`.
pub(crate) async fn worker() -> Response {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        WORKER,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_own_name_and_title() {
        let mut names: Vec<_> = PAGES.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PAGES.len());
        for p in PAGES {
            assert!(Rules::of(Some(p.rules), Some("x")).is_some(), "{}", p.name);
            assert!(p.title.contains("Harbor Lights"), "{}", p.name);
        }
    }

    #[test]
    fn a_page_s_media_is_on_the_other_host() {
        let r = Rules::of(Some("guard=1&noext=1"), Some("ab")).unwrap();
        let c = Ctx {
            id: "ab".into(),
            host: "127.0.0.1:9".into(),
            other: "localhost:9".into(),
            q: "guard=1&noext=1".into(),
            rules: r,
        };
        let body = native(&c);
        assert!(body.contains("http://localhost:9/players/m/ab/aes/0/"));
        assert!(body.contains("?guard=1&amp;noext=1"));
        assert!(frame(&c).contains("http://127.0.0.1:9/players/hls?id=ab&amp;frame=1"));
        assert!(xframe(&c).contains("http://localhost:9/players/hls?id=ab&amp;frame=1"));
    }
}
