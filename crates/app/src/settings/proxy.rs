//! Options → Proxy / Socks for the engine and for torrents, and the proxy a browser used for a
//! download (#42).

use super::*;

impl Settings {
    /// The SOCKS5 proxy torrents may use: Proxy / Socks' manual one when its address is a
    /// `socks5://` (or `socks5h://`) one, with its login; librqbit takes no other kind.
    pub fn socks5_proxy(&self) -> Option<String> {
        let host = self.proxy_host.trim();
        let (scheme, rest) = host.split_once("://")?;
        if self.proxy_mode != 3
            || !matches!(scheme.to_ascii_lowercase().as_str(), "socks5" | "socks5h")
        {
            return None;
        }
        let mut url = url::Url::parse(&format!("{}://{rest}", scheme.to_ascii_lowercase())).ok()?;
        if let Ok(port) = self.proxy_port.trim().parse::<u16>() {
            let _ = url.set_port(Some(port));
        }
        if !self.proxy_user.is_empty() {
            let _ = url.set_username(&self.proxy_user);
            let _ = url.set_password(Some(&self.proxy_pass));
        }
        Some(url.as_str().trim_end_matches('/').to_owned())
    }

    /// Whether downloads may go through the system's proxy: chosen, or until a script or a manual
    /// proxy's address is there.
    pub fn uses_system_proxy(&self) -> bool {
        match self.proxy_mode {
            1 | 2 => true,
            3 => self.proxy_host.trim().is_empty(),
            _ => false,
        }
    }

    /// Options → Proxy / Socks for the engine. An automatic configuration script (PAC) is run
    /// once it has been fetched (pacfetch.rs); until then, the system's settings.
    pub fn proxy(&self) -> mdm_engine::Proxy {
        use mdm_engine::Proxy;
        match self.proxy_mode {
            1 => crate::pacfetch::system(),
            2 => crate::pacfetch::script(&self.proxy_script)
                .map_or_else(crate::pacfetch::system, |script| Proxy::Pac { script }),
            3 if !self.proxy_host.trim().is_empty() => {
                let host = self.proxy_host.trim();
                let url = if host.contains("://") {
                    host.to_owned()
                } else {
                    format!("http://{host}")
                };
                let url = match self.proxy_port.trim() {
                    "" => url,
                    port => format!("{url}:{port}"),
                };
                Proxy::Manual {
                    url,
                    login: (!self.proxy_user.is_empty())
                        .then(|| (self.proxy_user.clone(), self.proxy_pass.clone())),
                    http: self.proxy_http,
                    https: self.proxy_https,
                }
            }
            // A manual proxy without its address: the system's, as until a script has come.
            3 => crate::pacfetch::system(),
            // "No proxy": straight to the server, whatever the system's settings say.
            _ => Proxy::None,
        }
    }

    /// The proxy for a download that came with `context` (#42): the browser's own, when it used
    /// one for it (a VPN or proxy extension, or its settings) and "Use proxy/socks from a
    /// browser's request" is on; else [`Self::proxy`]. A proxy the extension logs in to is
    /// refused (`browser_proxy_refused`), never replaced by a direct connection.
    pub fn proxy_for(&self, context: &mdm_ipc::Command) -> mdm_engine::Proxy {
        use mdm_engine::Proxy;
        if self.proxy_from_browser {
            if let Some(url) = &context.proxy {
                return Proxy::Manual {
                    url: url.clone(),
                    login: None,
                    http: true,
                    https: true,
                };
            }
            if let Some(script) = &context.proxy_pac {
                return Proxy::Pac {
                    script: std::sync::Arc::from(script.as_str()),
                };
            }
        }
        self.proxy()
    }

    /// Why a download from the browser can't start (#42): its proxy asks for a login that the
    /// VPN or proxy extension gives, which DDM can't have. Going around it would show the
    /// user's own address, so the download stops and says so.
    pub fn browser_proxy_refused(&self, context: &mdm_ipc::Command) -> Option<String> {
        (self.proxy_from_browser && context.proxy_login).then(|| {
            // i18n: an error: the browser's VPN or proxy extension logs in to its proxy itself, and DDM can't; Options → Proxy / Socks → Network adapter is where an adapter can be chosen
            crate::i18n::t(
                "the browser's proxy (a VPN or proxy extension) asks for a login only that extension has: use the VPN's own app, or choose its network adapter in Options → Proxy / Socks",
            )
            .to_owned()
        })
    }
}
