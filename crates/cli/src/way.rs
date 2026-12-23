//! How a command's connections leave this computer: the network adapter `--adapter` names, else
//! the one chosen in the app's Options (people choose one to keep DDM inside their VPN, so no
//! command goes around it: while it isn't connected, the command stops and says so), and the
//! proxy `--proxy` names, else Options' own, with their DNS.

use std::path::PathBuf;

use mdm_engine::{DnsChoice, Options, Proxy, Route};

use super::{FromApp, Pending, Unlocking, opts};

/// The way for what isn't one address's download: the helpers, what they fetch, getting them.
#[derive(Clone, Debug)]
pub struct Way {
    pub route: Route,
    pub proxy: Proxy,
    pub dns: DnsChoice,
}

impl Default for Way {
    /// Without the app: the system's proxy, as its Options start with.
    fn default() -> Way {
        Way {
            route: Route::Any,
            proxy: Proxy::System,
            dns: DnsChoice::default(),
        }
    }
}

impl Way {
    /// `opts`, going this way.
    pub(super) fn options(&self, opts: Options) -> Options {
        Options {
            route: self.route.clone(),
            proxy: self.proxy.clone(),
            dns: self.dns.clone(),
            ..opts
        }
    }
}

/// How a command's connections go. The helpers it runs are held to the same.
pub(super) async fn hold(app: Option<&dyn FromApp>, adapter: Option<&str>) -> anyhow::Result<Way> {
    let mut way = match app {
        Some(app) => app.way().await,
        None => Way::default(),
    };
    if let Some(adapter) = adapter {
        // Worked out once, as the app does each second (a missing adapter: Down).
        way.route = mdm_engine::net::route_for(adapter, &mdm_engine::net::adapters());
    }
    if let Route::Down { label } = &way.route {
        anyhow::bail!("the network adapter {label} is not connected: nothing was sent");
    }
    mdm_tools::proc::set_route(way.route.clone());
    mdm_tools::proc::set_proxy(way.proxy.clone());
    mdm_tools::proc::set_dns(way.dns.clone());
    Ok(way)
}

/// `--proxy`: "none", "system" or a proxy's address. The password of its login can come from
/// `DDM_PROXY_PASSWORD`: other programs can read a command line.
pub(super) fn parse_proxy(typed: &str) -> Result<Proxy, String> {
    proxy_from(typed, mdm_ipc::env_var("PROXY_PASSWORD"))
}

pub(super) fn proxy_from(typed: &str, password: Option<String>) -> Result<Proxy, String> {
    match typed.trim().to_ascii_lowercase().as_str() {
        "none" => return Ok(Proxy::None),
        "system" => return Ok(Proxy::System),
        // Not a proxy named "": a variable a script meant to fill in.
        "" => return Err("none, system or a proxy's address".into()),
        _ => {}
    }
    let mut proxy = Proxy::read(typed).ok_or(
        "not a proxy's address (http://host:port, https://host:port or socks5://host:port)",
    )?;
    if let (Proxy::Manual { login, .. }, Some(password)) = (&mut proxy, password)
        && let Some((_, given)) = login
        && given.is_empty()
    {
        *given = password;
    }
    Ok(proxy)
}

/// What the commands take from the app, but through `--proxy`'s proxy.
pub(super) struct Through<'a> {
    pub app: Option<&'a dyn FromApp>,
    pub proxy: Proxy,
}

impl FromApp for Through<'_> {
    fn unlocker<'a>(&'a self, url: &'a url::Url, net: &'a Options) -> Unlocking<'a> {
        match self.app {
            Some(app) => app.unlocker(url, net),
            None => Box::pin(async { Ok(None) }),
        }
    }

    fn options<'a>(&'a self, url: &'a url::Url) -> Pending<'a, Option<Options>> {
        Box::pin(async move {
            let own = match self.app {
                Some(app) => app.options(url).await,
                None => None,
            };
            Some(Options {
                proxy: self.proxy.clone(),
                ..own.unwrap_or_else(|| opts(Options::default().max_connections))
            })
        })
    }

    fn way(&self) -> Pending<'_, Way> {
        Box::pin(async {
            let own = match self.app {
                Some(app) => app.way().await,
                None => Way::default(),
            };
            Way {
                proxy: self.proxy.clone(),
                ..own
            }
        })
    }

    fn torrents(&self, state: PathBuf) -> Option<Result<mdm_torrent::Config, String>> {
        self.app?.torrents(state)
    }

    fn networks(&self, names: &[String]) -> Result<Option<mdm_engine::networks::Choice>, String> {
        match self.app {
            Some(app) => app.networks(names),
            None => Err("--networks needs Dannex Download Manager's own program".into()),
        }
    }
}
