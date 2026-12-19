//! The HTTP client of DDM's own requests for torrents (web seeds, trackers' scrapes, torrent
//! cache websites when Torrent settings ask them): through the session's adapter
//! (`Config::bind`) and its SOCKS5 proxy when one is set, with DDM's TLS setup
//! (`mdm_engine::tls`) and the session's client name. A redirect is followed only to an address
//! DDM may ask (`trackers::allowed`: never into this computer or the local network, unless
//! `local`, for tests); a cache website's never.

use std::time::Duration;

/// The client name DDM gives (major and minor only, as to peers, #40).
pub(crate) fn user_agent() -> String {
    format!(
        "DannexDownloadManager/{}.{}",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    )
}

/// A request's failure in words with its causes ("error sending request" alone hides whether
/// the connection, its TLS or the name failed), without its address: DDM's log names no
/// download (a crash report carries the log's end).
pub(crate) fn failure(e: reqwest::Error) -> String {
    let mut causes = Vec::new();
    let mut cause = std::error::Error::source(&e);
    while let Some(c) = cause {
        causes.push(c.to_string());
        cause = c.source();
    }
    let mut text = e.without_url().to_string();
    for more in causes {
        // hyper repeats its cause's words in its own at times.
        if !text.ends_with(&more) {
            text.push_str(": ");
            text.push_str(&more);
        }
    }
    text
}

/// `proxy`: send it through `cfg.proxy` (a scrape goes where the trackers' announces go; web
/// seeds are used only while the session listens, never through a proxy).
pub(crate) fn client(cfg: &crate::Config, local: bool, proxy: bool) -> Option<reqwest::Client> {
    let redirects = reqwest::redirect::Policy::custom(move |attempt| {
        let to = attempt.url().as_str().to_owned();
        let ok = local || crate::trackers::allowed(&to, true);
        if attempt.previous().len() >= 10 || !ok {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });
    build(cfg, local, proxy, redirects)
}

/// [`client`] that follows no redirect, through `cfg.proxy`: torrent cache websites' (`cache`),
/// whose redirect is no file (an unknown torrent sent elsewhere, an HTTPS address sent to a
/// plain HTTP one that would show what is asked to everyone on the way).
pub(crate) fn no_redirects(cfg: &crate::Config) -> Option<reqwest::Client> {
    let local = cfg.offline || cfg.caches.is_some();
    build(cfg, local, true, reqwest::redirect::Policy::none())
}

fn build(
    cfg: &crate::Config,
    local: bool,
    proxy: bool,
    redirects: reqwest::redirect::Policy,
) -> Option<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .user_agent(user_agent())
        .redirect(redirects)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30));
    if proxy && let Some(p) = &cfg.proxy {
        b = b.proxy(reqwest::Proxy::all(p).ok()?);
    } else if cfg.direct {
        b = b.no_proxy();
    }
    // A name that leads to this computer or the local network isn't asked either.
    if !local {
        let through = cfg.proxy.as_deref().filter(|_| proxy);
        b = b.dns_resolver(std::sync::Arc::new(crate::guard::Guard::new(
            through, cfg.direct,
        )));
    }
    match &cfg.bind {
        Some(crate::Bind::Address(ip)) => b = b.local_address(*ip),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some(crate::Bind::Device { name, .. }) => b = b.interface(name),
        _ => {}
    }
    mdm_engine::tls::configure(b).build().ok()
}
