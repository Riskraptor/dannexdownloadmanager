//! What a download takes from the settings: its connections, its login, its speed limit;
//! whether a copied link is offered; how its archive is extracted.

use super::*;

impl Settings {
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
