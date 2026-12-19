//! What a download takes from the settings: its connections, proxy, DNS and User-Agent, its
//! login, its speed limit; whether a copied link is offered; how its archive is extracted.

use super::*;

impl Settings {
    /// The engine options a download of `url` takes from the settings, handed over with
    /// `context` (the browser's, or none): Options → Connection (connections, DNS, other
    /// servers), Proxy / Socks (`proxy_for`; a configuration script once fetched), Downloads →
    /// User-Agent, and the dates and FTP's mode. The app's downloads (`App::request_parts`) and
    /// `dannexdownloadmanager-cli`'s (`crate::cliside`) both start from these; each adds its own
    /// (the adapter's route, the limits, a debrid account, the browser's request).
    pub fn download_options(
        &self,
        url: &url::Url,
        context: &mdm_ipc::Command,
    ) -> mdm_engine::Options {
        // The browser's own User-Agent when it handed the download over, else the one set in
        // Options, else the automatic one (the default browser's, #668).
        let own = self.own_user_agent();
        let given = context.user_agent.as_deref().or(own);
        mdm_engine::Options {
            max_connections: self.connections_for(url),
            proxy: self.proxy_for(context),
            dns: self.dns(),
            ignore_mtime: self.ignore_mtime,
            server_time: self.set_creation_date,
            ftp_passive: self.ftp_passive,
            // Other servers with the same file (Options → Connection).
            multi_source: self.multi_source,
            user_agent: given.map_or_else(mdm_engine::agent::automatic, str::to_owned),
            automatic_agent: given.is_none(),
            // The browser's cookies for the sites its link goes through, and Sites Logins by
            // cookies: each request gets those of its address (after the browser's header).
            cookies: self.download_cookies(&context.cookie_jar),
            // A browser's User-Agent (handed over, or the automatic one) may be refused on this
            // connection (#372): the one set in Options, else DDM's former one (Internet
            // Explorer 11's, which such bot checks let through), is tried once then. One the
            // user set is the user's choice: no other.
            agent_fallback: match (context.user_agent.is_some(), own) {
                (true, Some(own)) => Some(own.to_owned()),
                (_, None) => Some(mdm_engine::agent::IE11_USER_AGENT.to_owned()),
                (false, Some(_)) => None,
            },
            ..mdm_engine::Options::default()
        }
    }

    /// The most connections Options → Connection lets a download use: 32, or 128 once more are
    /// allowed.
    pub fn connection_limit(&self) -> u32 {
        if self.many_connections {
            mdm_engine::download::MAX_CONNECTIONS_UNLOCKED
        } else {
            mdm_engine::download::MAX_CONNECTIONS
        }
    }

    /// Connections for a download from `url`: a server exception (Options → Connection), else
    /// the default; never more than `connection_limit` (a hand-edited file can hold anything).
    pub fn connections_for(&self, url: &url::Url) -> u32 {
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        self.conn_exceptions
            .iter()
            .find(|(server, _)| host_matches(&host, server))
            .map_or(self.max_connections, |(_, n)| *n)
            .clamp(1, self.connection_limit())
    }

    /// The Sites Logins entry for `url`: its site/path is a prefix of the address (without the
    /// scheme); `*.` matches subdomains.
    pub fn site_login(&self, url: &url::Url) -> Option<(String, String)> {
        let host = url.host_str()?.to_ascii_lowercase();
        let path = url.path();
        self.site_logins
            .iter()
            .find(|(site, _, _)| {
                let site = site.trim();
                let site = site.split_once("://").map_or(site, |(_, rest)| rest);
                let (site_host, site_path) = site.split_once('/').unwrap_or((site, ""));
                host_matches(&host, site_host)
                    && path
                        .trim_start_matches('/')
                        .starts_with(site_path.trim_start_matches('/'))
            })
            .map(|(_, user, pass)| (user.clone(), pass.clone()))
    }

    /// The per-download limit new downloads start with, bytes/s.
    pub fn speed_limit(&self) -> Option<u64> {
        self.speed_limit_on
            .then_some(self.speed_limit_kb.max(1) * 1024)
    }

    /// The Speed Limiter's limits in bytes a second, while on: of all downloads together, and of
    /// each.
    pub fn limits(&self) -> (Option<u64>, Option<u64>) {
        let all = self
            .global_limit_on
            .then(|| self.global_limit_kb.max(1) * 1024);
        (all, self.speed_limit())
    }

    /// Should a copied link named `name` be offered? Fewer types than a browser hands over
    /// (`mdm_ipc::capture::clipboard_type`).
    pub fn clipboard_type(&self, name: &str) -> bool {
        mdm_ipc::capture::clipboard_type(&self.auto_types, name)
    }

    /// Options → Archives' folder choice, for mdm-extract.
    pub fn extract_into(&self) -> mdm_extract::Subfolder {
        match self.extract_subfolder {
            1 => mdm_extract::Subfolder::Always,
            2 => mdm_extract::Subfolder::Never,
            _ => mdm_extract::Subfolder::Smart,
        }
    }
}
