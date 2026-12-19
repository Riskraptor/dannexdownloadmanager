//! The network the helpers go through (#35, #36, #363): the route and DNS the app shares, the proxy
//! given to each run, and the relay that holds them to the chosen adapter.

use super::*;

/// Options → Proxy / Socks → Network adapter (#35) for the helpers and the media-server checks;
/// the app shares it as it changes ([`set_route`]).
static ROUTE: std::sync::RwLock<mdm_engine::Route> = std::sync::RwLock::new(mdm_engine::Route::Any);
/// Options → Connection → DNS (#36): what the relay looks the helpers' servers up with.
static DNS: std::sync::RwLock<Option<mdm_engine::DnsChoice>> = std::sync::RwLock::new(None);
/// The relay the helpers go through while an adapter is chosen, started when first needed.
static RELAY: Mutex<Option<Arc<crate::relay::Relay>>> = Mutex::new(None);

/// The network adapter the helpers and the media-server checks go through (the app's setting).
/// A change closes what the relay has open (it was held to the old route).
pub fn set_route(route: mdm_engine::Route) {
    if *ROUTE.read().unwrap() != route {
        *ROUTE.write().unwrap() = route;
        if let Some(relay) = RELAY.lock().unwrap().as_ref() {
            relay.route_changed();
        }
    }
}

pub fn route() -> mdm_engine::Route {
    ROUTE.read().unwrap().clone()
}

/// The DNS the helpers' servers are looked up with while an adapter is chosen (the app's
/// setting; the system's until set).
pub fn set_dns(dns: mdm_engine::DnsChoice) {
    if DNS.read().unwrap().as_ref() != Some(&dns) {
        *DNS.write().unwrap() = Some(dns);
    }
}

fn dns() -> mdm_engine::DnsChoice {
    DNS.read().unwrap().clone().unwrap_or_default()
}

/// Options -> Proxy / Socks for the helpers (#363): yt-dlp and gallery-dl go through the same proxy
/// as DDM's downloads. The app shares it as it changes ([`set_proxy`]).
/// None until then: the helpers keep to the system's and the environment's (a process without
/// the settings).
static PROXY: std::sync::RwLock<Option<mdm_engine::Proxy>> = std::sync::RwLock::new(None);

/// The proxy every helper run goes through (the app's setting).
pub fn set_proxy(proxy: mdm_engine::Proxy) {
    if PROXY.read().unwrap().as_ref() != Some(&proxy) {
        *PROXY.write().unwrap() = Some(proxy);
    }
}

/// Whether the proxy of a run depends on the address it is for.
pub(super) fn proxy_by_address() -> bool {
    use mdm_engine::Proxy;
    matches!(
        PROXY.read().unwrap().as_ref(),
        Some(Proxy::Pac { .. } | Proxy::Manual { .. })
    )
}

/// How the proxy for a helper's run is given to it. A login is never put on the command line,
/// where other programs can read it (the cookies neither): only in the environment.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProxyGiven {
    /// Nothing: the helper takes the system's and the environment's.
    Nothing,
    /// Straight to the site, whatever the system and the environment say.
    Direct,
    /// `--proxy URL`.
    Argument(String),
    /// `HTTP_PROXY` and the like: the address with its login.
    Environment(String),
}

/// The proxy for `url` under `proxy`, as a helper takes it. `None` proxy and an address the
/// setting doesn't cover (Manual with its scheme unticked; a script that says DIRECT) go straight
/// to the site, as a download does: told nothing, the helper would take the system's. A script
/// that gives no usable answer leaves it to the system's settings, as for a download.
pub(super) fn proxy_given(proxy: &mdm_engine::Proxy, url: Option<&url::Url>) -> ProxyGiven {
    use mdm_engine::{Proxy, pac};
    let system = |url: Option<&url::Url>| {
        // A helper's run with no address known yet (a page's looked-up info) asks for any.
        let any = url::Url::parse("https://example.com/").expect("a valid address");
        mdm_engine::net::system_proxy(url.unwrap_or(&any))
    };
    let plain = |p: Option<String>| p.map_or(ProxyGiven::Nothing, ProxyGiven::Argument);
    match proxy {
        Proxy::None => ProxyGiven::Direct,
        Proxy::System => plain(system(url)),
        Proxy::Pac { script } => {
            let first = url.and_then(|u| {
                pac::routes(script, u)
                    .ok()?
                    .into_iter()
                    .next()
                    .map(|r| match r {
                        pac::Route::Direct => None,
                        pac::Route::Proxy(p) => Some(p),
                    })
            });
            match first {
                Some(Some(p)) => ProxyGiven::Argument(p),
                Some(None) => ProxyGiven::Direct,
                None => plain(system(url)),
            }
        }
        Proxy::Manual {
            url: address,
            login,
            http,
            https,
        } => {
            let https_page = url.is_none_or(|u| u.scheme() == "https");
            if !(if https_page { *https } else { *http }) {
                return ProxyGiven::Direct;
            }
            match login {
                None => ProxyGiven::Argument(address.clone()),
                Some((user, pass)) => {
                    let Ok(mut u) = url::Url::parse(address) else {
                        return ProxyGiven::Nothing;
                    };
                    let _ = u.set_username(user);
                    let _ = u.set_password(Some(pass));
                    ProxyGiven::Environment(u.to_string())
                }
            }
        }
    }
}

/// The variables programs read a proxy from.
const PROXY_VARS: [&str; 6] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
];

/// Give `helper` the proxy for `url`: returns the arguments to pass (before `--`).
fn through_proxy(cmd: &mut Command, url: Option<&str>) -> Vec<String> {
    let page = url.and_then(|u| url::Url::parse(u).ok());
    let given = match PROXY.read().unwrap().as_ref() {
        Some(proxy) => proxy_given(proxy, page.as_ref()),
        None => ProxyGiven::Nothing,
    };
    match given {
        ProxyGiven::Nothing => Vec::new(),
        // (An empty one is "none" to the helpers; `*` keeps Python from the system's, also in
        // what they start.)
        ProxyGiven::Direct => {
            for var in PROXY_VARS {
                cmd.env_remove(var);
            }
            cmd.env("NO_PROXY", "*").env("no_proxy", "*");
            vec!["--proxy".into(), String::new()]
        }
        ProxyGiven::Argument(p) => vec!["--proxy".into(), p],
        ProxyGiven::Environment(p) => {
            for var in PROXY_VARS {
                cmd.env(var, &p);
            }
            cmd.env_remove("NO_PROXY").env_remove("no_proxy");
            Vec::new()
        }
    }
}

/// The helpers' relay, started on first use.
fn relay() -> Result<Arc<crate::relay::Relay>, ProcError> {
    let mut slot = RELAY.lock().unwrap();
    if let Some(r) = slot.as_ref() {
        return Ok(r.clone());
    }
    let relay = crate::relay::Relay::start(Arc::new(|| (route(), dns())))
        .map(Arc::new)
        .map_err(|e| ProcError::Start("the network adapter's relay".into(), e))?;
    *slot = Some(relay.clone());
    Ok(relay)
}

/// Which helper [`through_adapter`] sets up.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Helper {
    YtDlp,
    GalleryDl,
}

/// Where yt-dlp takes what ffmpeg is told before each address it reads (`--downloader-args`).
pub(crate) const FFMPEG_INPUT: &str = "ffmpeg_i:";

/// `route` ([`through_adapter`]) for a run with the arguments `ours`. yt-dlp keeps one list for
/// each place of ffmpeg's arguments, the last it is given: what `ours` says there goes into the
/// route's, which would take its place. The route's come last: nothing undoes them.
pub(super) fn beside(route: Vec<String>, ours: &[String]) -> Vec<String> {
    let told = ours
        .windows(2)
        .filter(|w| w[0] == "--downloader-args")
        .filter_map(|w| w[1].strip_prefix(FFMPEG_INPUT))
        .next_back();
    let Some(told) = told else { return route };
    route
        .into_iter()
        .map(|a| match a.strip_prefix(FFMPEG_INPUT) {
            Some(own) => format!("{FFMPEG_INPUT}{told} {own}"),
            None => a,
        })
        .collect()
}

/// A helper and the chosen adapter (#35): nothing to do when there's none; refused while it is
/// down; else every connection the helper and what it starts make goes through the relay
/// (`crate::relay`), which holds them to the adapter. The arguments returned go before `--`.
///
/// - yt-dlp: `--proxy` for its own requests (and the external downloaders it passes it to), and
///   `--geo-verification-proxy`. The ffmpeg it starts gets the proxy from it (`http_proxy`), and
///   may only open what goes through it: HTTP(S) and the layers under them, local files, `data:`
///   and `crypto:` (`-protocol_whitelist`). RTMP and FTP formats go to that ffmpeg, which refuses
///   them, instead of rtmpdump or yt-dlp's own FTP, which would ignore the proxy; RTSP and MMS
///   formats (mpv or mplayer, in older yt-dlp) stop the download (`--break-match-filters`; `?`
///   lets an entry not yet chosen pass, a playlist's).
/// - gallery-dl: `--proxy`.
/// - Both, and anything they start: `HTTP_PROXY`, `HTTPS_PROXY` and `ALL_PROXY` (curl, aria2c,
///   gallery-dl's Python), with `NO_PROXY` taken away so no host is let around it.
pub(super) fn through_adapter(
    cmd: &mut Command,
    helper: Helper,
    url: Option<&str>,
) -> Result<Vec<String>, ProcError> {
    match route() {
        // No adapter: Options -> Proxy / Socks (#363).
        mdm_engine::Route::Any => Ok(through_proxy(cmd, url)),
        mdm_engine::Route::Down { label } => Err(mdm_engine::NetError::Down { label }.into()),
        mdm_engine::Route::Bound(_) => {
            let url = relay()?.url();
            for var in PROXY_VARS {
                cmd.env(var, &url);
            }
            cmd.env_remove("NO_PROXY").env_remove("no_proxy");
            Ok(match helper {
                Helper::YtDlp => vec![
                    "--proxy".into(),
                    url.clone(),
                    "--geo-verification-proxy".into(),
                    url,
                    // yt-dlp's keys are http, ftp, m3u8, dash and rtmp only: anything else
                    // ("rtsp:ffmpeg") would make ffmpeg the downloader for everything.
                    "--downloader".into(),
                    "rtmp:ffmpeg".into(),
                    "--downloader".into(),
                    "ftp:ffmpeg".into(),
                    "--downloader-args".into(),
                    format!("{FFMPEG_INPUT}-protocol_whitelist {FFMPEG_PROTOCOLS}"),
                    "--break-match-filters".into(),
                    "protocol!*=?rtsp & protocol!*=?mms".into(),
                ],
                Helper::GalleryDl => vec!["--proxy".into(), url],
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a recording tells ffmpeg and what keeps it on the chosen adapter are one argument: given
    /// twice, yt-dlp would drop the first.
    #[test]
    fn a_recordings_options_go_with_the_adapters() {
        let args = |s: &str| s.split('|').map(String::from).collect::<Vec<_>>();
        let route =
            args("--proxy|http://127.0.0.1:1|--downloader-args|ffmpeg_i:-protocol_whitelist http");
        assert_eq!(beside(route.clone(), &args("-f|b")), route);
        let ours = args(
            "--downloader-args|ffmpeg:-loglevel error|--downloader-args|ffmpeg_i:-rw_timeout 1",
        );
        assert_eq!(
            beside(route, &ours),
            args(
                "--proxy|http://127.0.0.1:1|--downloader-args|ffmpeg_i:-rw_timeout 1 -protocol_whitelist http"
            )
        );
        assert!(beside(Vec::new(), &ours).is_empty());
    }
}
