//! Whether a download goes over several networks, and which of them its first request takes.

use super::super::*;
use super::net::{not_connected, on_link};
use super::{Nets, net};
use crate::networks::dial::Dialer;
use crate::networks::{Choice, Link};

/// The head start of each network over the next for the first request (as a server's addresses
/// get, RFC 8305).
const STAGGER: Duration = Duration::from_millis(250);

/// The networks `opts` lets a download of `url` use, its first request (`opts.route`) sent over
/// the first that reaches the server; None when it goes one way only, as ever. `kept`: its first
/// answer came already, over the system's own choice (the board's first network).
pub(in crate::download) async fn begin(
    opts: &mut Options,
    url: &Url,
    kept: bool,
    shared: &Arc<Shared>,
    cancel: &CancellationToken,
) -> Result<Option<Arc<Nets>>, Error> {
    let Some(choice) = opts.networks.clone() else {
        return Ok(None);
    };
    if !opts.route.is_any() {
        shared.event("One network: the network adapter chosen in Options, and no other way");
        return Ok(None);
    }
    let ready = choice.ready();
    // A server on this computer is no network's (tests' networks are).
    let here = url.host_str().is_some_and(crate::net::is_this_computer);
    let reach_here = |l: &Arc<Link>| l.binding().is_some_and(|b| b.loopback_too);
    if here && !ready.iter().any(reach_here) {
        return Ok(None);
    }
    let proxy = proxy_of(opts, url);
    if let Some(proxy) = &proxy
        && Url::parse(proxy)
            .ok()
            .and_then(|p| p.host_str().map(crate::net::is_this_computer))
            .unwrap_or(false)
    {
        shared.event("One network: a proxy on this computer decides where the data goes");
        return Ok(None);
    }
    let Some(first) = ready.first() else {
        return Err(match choice.board().links().first() {
            Some(link) => not_connected(link),
            None => Error::Net {
                kind: NetKind::Timeout,
                cause: "no network is connected".to_owned(),
            },
        });
    };
    let main = if kept || proxy.is_some() || ready.len() == 1 {
        first.clone()
    } else {
        let found = first_to_reach(&ready, &choice, opts, url);
        cancellable(cancel, async { Ok(found.await) })
            .await?
            .unwrap_or_else(|| first.clone())
    };
    let binding = main.binding().ok_or_else(|| not_connected(&main))?;
    let patient = opts.connect_timeout;
    *opts = on_link(opts, &main, &binding);
    opts.connect_timeout = patient;
    let names: Vec<String> = ready.iter().map(|l| l.name()).collect();
    shared.event(match names.len() {
        1 => format!("Over {}", names[0]),
        n => format!("Over {n} networks: {}", names.join(", ")),
    });
    Ok(Some(Arc::new(net::Nets::new(choice, main.id().to_owned()))))
}

/// The first of `ready` whose connection to `url`'s server is made, each `STAGGER` after the one
/// before; None when none is.
async fn first_to_reach(
    ready: &[Arc<Link>],
    choice: &Choice,
    opts: &Options,
    url: &Url,
) -> Option<Arc<Link>> {
    let host = url.host_str()?.to_owned();
    let port = match url.scheme() {
        "ftps" => url.port().unwrap_or(990),
        "ftpes" => url.port().unwrap_or(21),
        _ => url.port_or_known_default()?,
    };
    let mut tries = JoinSet::new();
    for (i, link) in ready.iter().enumerate() {
        let binding = link.binding()?;
        let opts = on_link(opts, link, &binding);
        let board = choice.board().clone();
        let dialer = Dialer::new(board, link.clone(), &opts, Default::default(), POOL_IDLE).ok()?;
        let (host, link) = (host.clone(), link.clone());
        tries.spawn(async move {
            tokio::time::sleep(STAGGER * i as u32).await;
            dialer.tcp(&host, port).await.ok().map(|_| link)
        });
    }
    while let Some(tried) = tries.join_next().await {
        if let Ok(Some(link)) = tried {
            return Some(link);
        }
    }
    None
}

/// The proxy a download of `url` goes through under `opts` (as `clients::client_with` decides);
/// None: straight to the server.
pub(in crate::download) fn proxy_of(opts: &Options, url: &Url) -> Option<String> {
    if crate::ftp::is_ftp(url) {
        return None;
    }
    match &opts.proxy {
        Proxy::None => None,
        Proxy::System => crate::net::system_proxy(url),
        Proxy::Manual {
            url: proxy,
            http,
            https,
            ..
        } => {
            let on = match url.scheme() {
                "https" => *https,
                _ => *http,
            };
            on.then(|| proxy.to_string())
        }
        Proxy::Pac { script } => {
            let routes = crate::pac::routes(script, url).ok();
            let first = routes.and_then(|routes| {
                routes.into_iter().find_map(|r| match r {
                    crate::pac::Route::Direct => Some(None),
                    crate::pac::Route::Proxy(p) => reqwest::Proxy::all(&p).ok().map(|_| Some(p)),
                })
            });
            first.unwrap_or_else(|| crate::net::system_proxy(url))
        }
    }
}
