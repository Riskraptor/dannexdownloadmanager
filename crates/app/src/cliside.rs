//! What `dannexdownloadmanager-cli`'s downloads take from the app (`mdm_cli::FromApp`), read
//! from the same settings file when a download asks: the debrid accounts of Options → Accounts
//! (#44, `debrid::cli_unlocker`), and the way the app's own downloads go, built by the same code
//! as theirs (`Settings::download_options`): Options → Proxy / Socks (a configuration script
//! fetched first), Connection → DNS and Internet connections, the network adapter and Downloads →
//! User-Agent.

use crate::settings::Settings;

/// The app's side of the command line (main.rs hands it to `mdm_cli::main_with`).
pub struct CliSide;

impl mdm_cli::FromApp for CliSide {
    fn unlocker<'a>(
        &'a self,
        url: &'a url::Url,
        net: &'a mdm_engine::Options,
    ) -> mdm_cli::Unlocking<'a> {
        Box::pin(crate::debrid::cli_unlocker(url, net))
    }

    fn options<'a>(
        &'a self,
        url: &'a url::Url,
    ) -> mdm_cli::Pending<'a, Option<mdm_engine::Options>> {
        Box::pin(async move {
            let settings = crate::store::settings_only()?;
            let mut opts = options_for(&settings, url).await;
            opts.networks = crate::networks::choice_alone(&settings, None).unwrap_or(None);
            Some(opts)
        })
    }

    fn way(&self) -> mdm_cli::Pending<'_, mdm_cli::Way> {
        Box::pin(async { way_of(&crate::store::settings_only().unwrap_or_default()).await })
    }

    fn torrents(&self, state: std::path::PathBuf) -> Option<Result<mdm_torrent::Config, String>> {
        crate::store::settings_only().map(|s| torrents_for(&s, state))
    }

    fn networks(&self, names: &[String]) -> Result<Option<mdm_engine::networks::Choice>, String> {
        let settings = crate::store::settings_only().unwrap_or_default();
        crate::networks::choice_alone(&settings, Some(names))
    }
}

/// Torrent settings for a session of the command line's, its data in `state`. The blocklist is
/// the app's, which fetches and keeps it.
fn torrents_for(
    settings: &Settings,
    state: std::path::PathBuf,
) -> Result<mdm_torrent::Config, String> {
    let cfg = settings
        .torrent_config(state)
        .ok_or("Torrent settings say to use the proxy, but Proxy / Socks has no SOCKS5 proxy")?;
    let file = crate::torrents::BLOCKLIST_FILE;
    let kept = crate::torrents::state_dir().map(|d| d.join(file));
    Ok(mdm_torrent::Config {
        blocklist: cfg.blocklist.and(kept),
        ..cfg
    })
}

/// How `settings` send what isn't one address's download: through the network adapter they
/// choose, as it is now (`Route::Any` when they choose none), their proxy and their DNS.
async fn way_of(settings: &Settings) -> mdm_cli::Way {
    let route = if settings.net_adapter.trim().is_empty() {
        mdm_engine::Route::Any
    } else {
        crate::netwatch::route_now(&settings.net_adapter)
    };
    crate::settings::share_route(route.clone());
    // While the adapter isn't there nothing is sent, not for the script either.
    if !matches!(route, mdm_engine::Route::Down { .. }) {
        if settings.proxy_mode == 2 {
            crate::pacfetch::fetch_now(&settings.proxy_script).await;
        }
        if settings.uses_system_proxy() {
            crate::pacfetch::fetch_system_now().await;
        }
    }
    mdm_cli::Way {
        route,
        proxy: settings.proxy(),
        dns: settings.dns(),
    }
}

/// The options the app's own download of `url` starts with under `settings` (none handed over
/// by a browser), for a run without the app's window: the network adapter's route as it is now,
/// and a configuration script fetched before (the app fetches it as the settings load).
pub async fn options_for(settings: &Settings, url: &url::Url) -> mdm_engine::Options {
    let route = crate::netwatch::route_now(&settings.net_adapter);
    // DDM's own fetches (the script's) go through the chosen adapter too, as in the app.
    crate::settings::share_route(route.clone());
    if settings.proxy_mode == 2 {
        crate::pacfetch::fetch_now(&settings.proxy_script).await;
    }
    if settings.uses_system_proxy() {
        crate::pacfetch::fetch_system_now().await;
    }
    mdm_engine::Options {
        route,
        ..settings.download_options(url, &mdm_ipc::Command::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A torrent of the command line's keeps to Torrent settings: the DHT and the local network
    /// stay off, encryption as chosen, and none starts around a proxy that isn't there.
    #[test]
    fn the_command_lines_torrents_keep_to_torrent_settings() {
        let state = std::path::PathBuf::from("state");
        let settings = Settings {
            torrent_dht: false,
            torrent_lsd: false,
            lan_boost: false,
            torrent_utp: false,
            torrent_encryption: mdm_torrent::Encryption::Require,
            ..Settings::default()
        };
        let cfg = torrents_for(&settings, state.clone()).unwrap();
        assert!(!cfg.dht && !cfg.lsd && !cfg.utp);
        assert_eq!(cfg.encryption, mdm_torrent::Encryption::Require);
        assert_eq!(cfg.state_dir, state);
        let no_proxy = Settings {
            torrent_proxy: true,
            ..settings
        };
        assert!(torrents_for(&no_proxy, state).is_err());
    }

    /// The command line's download takes Options' proxy (a configuration script run for its
    /// address), DNS and User-Agent from the settings, as the app's own downloads do.
    #[test]
    fn the_command_line_downloads_as_options_say() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let pac = dir.path().join("proxy.pac");
        std::fs::write(
            &pac,
            r#"function FindProxyForURL(url, host) {
                return host == "files.test" ? "PROXY 127.0.0.1:3128" : "DIRECT";
            }"#,
        )
        .unwrap();
        let url: url::Url = "http://files.test/a.zip".parse().unwrap();
        let settings = Settings {
            proxy_mode: 2,
            proxy_script: pac.display().to_string(),
            dns_mode: 3,
            dns_provider: "quad9".into(),
            user_agent: "MyAgent/1.0".into(),
            ..Settings::default()
        };
        let o = rt.block_on(options_for(&settings, &url));
        // The script was fetched before: the proxy is the script's, not the system's.
        assert!(
            matches!(&o.proxy, mdm_engine::Proxy::Pac { script } if script.contains("3128")),
            "{:?}",
            o.proxy
        );
        assert_eq!(o.dns, settings.dns());
        assert_ne!(o.dns, mdm_engine::DnsChoice::default());
        assert_eq!(o.user_agent, "MyAgent/1.0");
        assert!(!o.automatic_agent);
        // The same as the app's own (its request_parts start from it).
        let app = settings.download_options(&url, &Default::default());
        assert_eq!(
            (&app.user_agent, &app.dns, app.max_connections),
            (&o.user_agent, &o.dns, o.max_connections)
        );
    }
}
