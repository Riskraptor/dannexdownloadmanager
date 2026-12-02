//! The HTTP client of DDM's own requests for torrents (web seeds, trackers' scrapes): through
//! the session's adapter (`Config::bind`) and its SOCKS5 proxy when one is set, with DDM's TLS
//! setup (`mdm_engine::tls`) and the session's client name. A redirect is followed only to an
//! address DDM may ask (`trackers::allowed`: never into this computer or the local network,
//! unless `local`, for tests).

use std::time::Duration;

/// The client name DDM gives (major and minor only, as to peers, #40).
pub(crate) fn user_agent() -> String {
    format!(
        "DannexDownloadManager/{}.{}",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    )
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
    let mut b = reqwest::Client::builder()
        .user_agent(user_agent())
        .redirect(redirects)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30));
    if proxy && let Some(p) = &cfg.proxy {
        b = b.proxy(reqwest::Proxy::all(p).ok()?);
    }
    match &cfg.bind {
        Some(crate::Bind::Address(ip)) => b = b.local_address(*ip),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some(crate::Bind::Device { name, .. }) => b = b.interface(name),
        _ => {}
    }
    mdm_engine::tls::configure(b).build().ok()
}
