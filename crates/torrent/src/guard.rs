//! What the HTTP clients asking for torrents keep to (the session's, and DDM's own, `http`): DDM's
//! TLS setup (`mdm_engine::tls`), and the rule of `trackers` for every address they connect to,
//! not only the one a torrent names. A tracker's redirect is followed only to a tracker DDM may
//! contact; a name is looked up and only its addresses on the internet are used; and no request
//! says where it came from (`Referer`). A proxy's own name (Torrent settings', or the system's) is looked up as it is.
//!
//! UPnP has a client of its own ([`configure_upnp`]): the router is on the local network.
//! librqbit asks only the device that answered its search, at that device's own address (never
//! a name); that client looks up no name, goes through no proxy and follows a redirect only on
//! the router itself.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use crate::trackers;

/// The most redirects one request follows (reqwest's own default is 10; trackers seldom have one).
const MAX_REDIRECTS: usize = 5;

/// What the session's HTTP client keeps to.
#[derive(Clone)]
pub(crate) struct Guard {
    /// Through Torrent settings' proxy (`trackers::allowed`).
    proxied: bool,
    /// Options' "No proxy/socks" without Torrent settings' proxy: around the system's
    /// and the environment's proxy too.
    direct: bool,
    /// The proxies' names (lowercase), whose addresses may be anywhere: a proxy on this computer
    /// or the local network is the person's choice.
    proxies: Vec<String>,
    /// Which resolved addresses may be used: `trackers::public`. Tests pass another one, with
    /// their trackers on loopback.
    judge: fn(IpAddr) -> bool,
    /// Sends a client through the system's proxy: `mdm_engine::net::through_system_proxy`. Tests
    /// keep the one they gave the client.
    system: fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder,
    /// Tests: names answered from here instead of the system's DNS.
    names: Option<Arc<HashMap<String, Vec<IpAddr>>>>,
}

impl Guard {
    /// For a session with `proxy` (Torrent settings', `socks5://…`), and the system's proxies
    /// for HTTP and HTTPS as reqwest finds them unless `direct` (Options' "No proxy/socks",
    /// #2730) and there is no `proxy`.
    pub(crate) fn new(proxy: Option<&str>, direct: bool) -> Guard {
        let direct = direct && proxy.is_none();
        let mut proxies: Vec<String> = Vec::new();
        let probes = ["http://tracker.invalid/", "https://tracker.invalid/"];
        let system = probes
            .iter()
            .filter(|_| !direct)
            .filter_map(|p| url::Url::parse(p).ok())
            .filter_map(|u| mdm_engine::net::system_proxy(&u));
        for p in proxy.map(str::to_owned).into_iter().chain(system) {
            if let Some(host) = url::Url::parse(&p)
                .ok()
                .as_ref()
                .and_then(url::Url::host_str)
            {
                let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
                if !proxies.contains(&host) {
                    proxies.push(host);
                }
            }
        }
        Guard {
            proxied: proxy.is_some(),
            direct,
            proxies,
            judge: trackers::public,
            system: mdm_engine::net::through_system_proxy,
            names: None,
        }
    }

    /// `builder` as the session's clients are built: DDM's TLS, no `Referer`, redirects and
    /// names checked, and no proxy when `direct`.
    pub(crate) fn configure(&self, builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        let proxied = self.proxied;
        let builder = if self.direct {
            builder.no_proxy()
        } else if self.proxied {
            builder
        } else {
            (self.system)(builder)
        };
        mdm_engine::tls::configure(builder)
            .referer(false)
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() > MAX_REDIRECTS {
                    return attempt.error("too many redirects");
                }
                let first = attempt.previous().first();
                if first.is_some_and(|first| may_follow(first, attempt.url(), proxied)) {
                    attempt.follow()
                } else {
                    let to = attempt.url().to_string();
                    attempt.error(format!(
                        "a redirect to {to}, which DDM doesn't contact for torrents, wasn't followed"
                    ))
                }
            }))
            .dns_resolver(Arc::new(self.clone()))
    }
}

/// `builder` as UPnP's client is built (the router's description and its port mappings): DDM's
/// TLS, no `Referer`, no proxy (the router is on the local network), no name looked up (a
/// router's address is never one) and a redirect followed only on the router itself.
pub(crate) fn configure_upnp(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    mdm_engine::tls::configure(builder)
        .referer(false)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > MAX_REDIRECTS {
                return attempt.error("too many redirects");
            }
            let first = attempt.previous().first();
            if first.is_some_and(|first| same_place(first, attempt.url())) {
                attempt.follow()
            } else {
                let to = attempt.url().to_string();
                attempt.error(format!(
                    "a redirect off the router, to {to}, wasn't followed"
                ))
            }
        }))
        .dns_resolver(Arc::new(NoNames))
}

/// Whether `next` is on the same host and port as `first`, over HTTP(S).
fn same_place(first: &url::Url, next: &url::Url) -> bool {
    matches!(next.scheme(), "http" | "https")
        && next.host() == first.host()
        && next.port_or_known_default() == first.port_or_known_default()
}

/// A resolver that looks up nothing: UPnP's router is reached at its address.
struct NoNames;

impl Resolve for NoNames {
    fn resolve(&self, name: Name) -> Resolving {
        let name = name.as_str().to_owned();
        Box::pin(async move {
            Err::<Addrs, Box<dyn std::error::Error + Send + Sync>>(
                format!("{name} is a name; the router is asked at its address only").into(),
            )
        })
    }
}

/// Whether a request that began at `first` may follow a redirect to `next`: to a tracker DDM may
/// contact (`trackers::allowed`), as a torrent naming it would be. A request DDM began at an
/// address it would refuse a torrent (UPnP's, to the router) stays on that one.
fn may_follow(first: &url::Url, next: &url::Url, proxied: bool) -> bool {
    if trackers::allowed(first.as_str(), proxied) {
        return trackers::allowed(next.as_str(), proxied);
    }
    same_place(first, next)
}

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().trim_matches(['[', ']']).to_ascii_lowercase();
        let any = self.proxies.contains(&host);
        let (judge, names) = (self.judge, self.names.clone());
        Box::pin(async move {
            // An address written as one (reqwest asks here for those too, through a SOCKS proxy
            // that leaves the looking up to this computer).
            let found: Vec<SocketAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
                vec![SocketAddr::new(ip, 0)]
            } else if let Some(names) = names {
                let ips = names.get(&host).ok_or("no such name")?;
                ips.iter().map(|ip| SocketAddr::new(*ip, 0)).collect()
            } else {
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect()
            };
            let kept: Vec<SocketAddr> =
                found.into_iter().filter(|a| any || judge(a.ip())).collect();
            if kept.is_empty() {
                return Err(format!(
                    "{host} leads only to this computer or the local network, which DDM doesn't \
                     contact for torrents"
                )
                .into());
            }
            Ok::<Addrs, Box<dyn std::error::Error + Send + Sync>>(Box::new(kept.into_iter()))
        })
    }
}

#[cfg(test)]
mod tests;
