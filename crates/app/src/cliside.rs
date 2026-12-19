//! What `dannexdownloadmanager-cli`'s downloads take from the app (`mdm_cli::FromApp`), read
//! from the same settings file when a download asks: the debrid accounts of Options → Accounts
//! (#44, `debrid::cli_unlocker`), and the way the app's own downloads go, built by the same code
//! as theirs (`Settings::download_options`): Options → Proxy / Socks (a configuration script
//! fetched first), Connection → DNS, the network adapter and Downloads → User-Agent.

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
            Some(options_for(&settings, url).await)
        })
    }

    fn route(&self) -> mdm_engine::Route {
        crate::store::settings_only().map_or(mdm_engine::Route::Any, |s| chosen_route(&s))
    }
}

/// The network adapter `settings` choose, as it is now; `Route::Any` when they choose none.
fn chosen_route(settings: &Settings) -> mdm_engine::Route {
    if settings.net_adapter.trim().is_empty() {
        return mdm_engine::Route::Any;
    }
    crate::netwatch::route_now(&settings.net_adapter)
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
    mdm_engine::Options {
        route,
        ..settings.download_options(url, &mdm_ipc::Command::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
