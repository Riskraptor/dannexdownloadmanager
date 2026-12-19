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
        // The one the person gave its site, else the browser's own User-Agent when it handed the
        // download over, else the one set in Options, else the automatic one (the default
        // browser's, #668).
        let own = self.own_user_agent();
        let sites = self.site_agent(url);
        let given = sites.or(context.user_agent.as_deref()).or(own);
        mdm_engine::Options {
            max_connections: self.connections_for(url),
            proxy: self
                .site_proxy(url)
                .unwrap_or_else(|| self.proxy_for(context)),
            dns: self.dns(),
            allowed: self.allowed_certificates(),
            ignore_mtime: self.ignore_mtime,
            server_time: self.set_creation_date,
            ftp_passive: self.ftp_passive,
            // Other servers with the same file (Options → Connection).
            multi_source: self.multi_source,
            user_agent: given.map_or_else(mdm_engine::agent::automatic, str::to_owned),
            automatic_agent: given.is_none(),
            // The browser's cookies for the sites its link goes through, Sites Logins by cookies and
            // the sites' own headers: each request gets those of its address (after the browser's
            // own header).
            cookies: self.jar_for(url, &context.cookie_jar),
            // A browser's User-Agent (handed over, or the automatic one) may be refused on this
            // connection (#372): the one set in Options, else DDM's former one (Internet
            // Explorer 11's, which such bot checks let through), is tried once then. One the
            // user set is the user's choice: no other.
            agent_fallback: match (context.user_agent.is_some(), own) {
                _ if sites.is_some() => None,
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

    /// Connections for a download from `url`: its site's own (Options → Connection), else the
    /// default; never more than `connection_limit` (a hand-edited file can hold anything).
    pub fn connections_for(&self, url: &url::Url) -> u32 {
        self.site_connections(url)
            .unwrap_or(self.max_connections)
            .clamp(1, self.connection_limit())
    }

    /// The Sites Logins entry for `url`: its site is the address's (`*.` matches subdomains) and
    /// its path, when it has one, is the folder the address is in or above it, by whole names
    /// (`site/private` isn't `site/private-other`). The entry closest to the address wins. One
    /// saved as `https://…` goes over encrypted connections only.
    pub fn site_login(&self, url: &url::Url) -> Option<(String, String)> {
        fn names(path: &str) -> Vec<&str> {
            path.split('/').filter(|n| !n.is_empty()).collect()
        }
        let host = url.host_str()?.to_ascii_lowercase();
        let path = names(url.path());
        // How close an entry's site is to the address: None when it isn't for it.
        let close = |site: &str| {
            let site = site.trim();
            let (scheme, site) = site.split_once("://").unwrap_or(("", site));
            if scheme.eq_ignore_ascii_case("https") && !matches!(url.scheme(), "https" | "ftps") {
                return None;
            }
            let (site_host, folder) = site.split_once('/').unwrap_or((site, ""));
            let folder = names(folder);
            (host_matches(&host, site_host) && path.starts_with(&folder))
                .then(|| (folder.len(), site_host.trim_start_matches("*.").len()))
        };
        let mut best: Option<((usize, usize), &String, &String)> = None;
        for (site, user, pass) in &self.site_logins {
            let Some(close) = close(site) else { continue };
            if best.is_none_or(|(than, ..)| close > than) {
                best = Some((close, user, pass));
            }
        }
        best.map(|(_, user, pass)| (user.clone(), pass.clone()))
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

    /// The passwords kept for locked archives, the last one that opened one first.
    pub fn archive_passwords(&self) -> impl Iterator<Item = &str> {
        self.archive_passwords.lines()
    }

    /// Keep `password`, which opened an archive: tried first from now on, with the last ones.
    pub fn keep_archive_password(&mut self, password: &str) {
        if password.is_empty() || password.contains('\n') {
            return;
        }
        self.archive_passwords = joined_archive_passwords(password, &self.archive_passwords);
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

/// The passwords of two lists (a line each) as one: `first`'s, then those only `then` has, as
/// many as are worth trying on an archive.
pub(crate) fn joined_archive_passwords(first: &str, then: &str) -> String {
    const MOST: usize = 30;
    let mut all: Vec<&str> = first.lines().collect();
    all.extend(then.lines().filter(|p| !first.lines().any(|f| f == *p)));
    all.truncate(MOST);
    all.join("\n")
}
