//! The proxy auto-config script of Options → Proxy / Socks ("Use automatic configuration
//! script"): fetched from its address (http, https, file or a path) when the settings are
//! loaded or changed, and kept for the engine to run (mdm_engine::pac). Until it has arrived,
//! or when it can't be had, downloads use the system's proxy settings. One that couldn't be had
//! (DDM started with the computer before the network was up) is asked for again every
//! [`RETRY`], and one that arrived is read again every [`REFRESH`], as browsers do ([`tick`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static SCRIPTS: Mutex<Option<HashMap<String, Arc<str>>>> = Mutex::new(None);
/// When each address was last asked for (its fetch started).
static ASKED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
/// The addresses whose last ask failed: said once in the log, not at every ask.
static FAILING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A script that couldn't be had is asked for again after this long.
pub const RETRY: Duration = Duration::from_secs(30);
/// A script that arrived is read again after this long (the network's may change).
pub const REFRESH: Duration = Duration::from_secs(60 * 60);

/// The script fetched from `address`, if it has arrived.
pub fn script(address: &str) -> Option<Arc<str>> {
    SCRIPTS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(address.trim()).cloned())
}

/// Is the script to be asked for (again) now? Never asked: yes; else after [`RETRY`] while it
/// hasn't arrived, after [`REFRESH`] once it has.
pub fn due(have: bool, asked: Option<Instant>, now: Instant) -> bool {
    asked.is_none_or(|at| now.saturating_duration_since(at) >= if have { REFRESH } else { RETRY })
}

/// Each frame while Options → Proxy / Socks uses a configuration script: [`refresh`] when it is
/// [`due`] (cheap otherwise).
pub fn tick(address: &str, rt: &tokio::runtime::Handle) {
    let key = address.trim();
    if key.is_empty() {
        return;
    }
    let asked = ASKED
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|m| m.get(key).copied());
    if due(script(key).is_some(), asked, Instant::now()) {
        refresh(key, rt);
    }
}

/// Fetch the script at `address` (again), in the background.
pub fn refresh(address: &str, rt: &tokio::runtime::Handle) {
    let address = address.trim().to_owned();
    if address.is_empty() {
        return;
    }
    asked_now(&address);
    rt.spawn(ask(address));
}

/// Fetch the script at `address` now and wait for it (`dannexdownloadmanager-cli`'s one
/// download starts at once, `crate::cliside`): [`script`] has it after, unless it couldn't be
/// had (then the system's settings, as in the app until it comes).
pub async fn fetch_now(address: &str) {
    let address = address.trim().to_owned();
    if !address.is_empty() {
        asked_now(&address);
        ask(address).await;
    }
}

/// `address` was asked for now (before its fetch starts: the next [`tick`] waits for it).
fn asked_now(address: &str) {
    ASKED
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(address.to_owned(), Instant::now());
}

/// Ask for the script at `address` and keep it when it comes; a failure is said once in the
/// log.
async fn ask(address: String) {
    match fetch(&address).await {
        Ok(text) => {
            FAILING.lock().unwrap().retain(|a| *a != address);
            SCRIPTS
                .lock()
                .unwrap()
                .get_or_insert_with(HashMap::new)
                .insert(address, Arc::from(text.as_str()));
        }
        Err(_) => {
            let kept = script(&address).is_some();
            let mut failing = FAILING.lock().unwrap();
            if !failing.contains(&address) {
                failing.push(address);
                // Not its address nor the error's text (an address can carry a token).
                if kept {
                    tracing::warn!(
                        "the proxy configuration script couldn't be read again; the one \
                         fetched before is kept"
                    );
                } else {
                    tracing::warn!(
                        "the proxy configuration script couldn't be fetched; asked again \
                         every {} s until it comes",
                        RETRY.as_secs()
                    );
                }
            }
        }
    }
}

async fn fetch(address: &str) -> Result<String, String> {
    if let Ok(url) = url::Url::parse(address)
        && matches!(url.scheme(), "http" | "https")
    {
        // Directly: the script says which proxy to use, it isn't fetched through one. Through
        // the chosen network adapter (#35): a script on the local network can't be reached
        // through a VPN's, and the one saved last stays in use.
        let local = mdm_engine::net::is_this_computer(url.host_str().unwrap_or(""));
        let route = crate::settings::own_route();
        mdm_engine::net::check_url(&route, &url).map_err(|e| e.to_string())?;
        // The system's DNS (local network names), only the addresses the adapter reaches.
        let resolver = mdm_engine::dns::client_resolver(&Default::default(), &route);
        let client = mdm_engine::net::bind_client(
            reqwest::Client::builder().no_proxy().dns_resolver(resolver),
            &route,
            local,
        )
        .map_err(|e| e.to_string())?
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
        let r = client.get(url).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        return r.text().await.map_err(|e| e.to_string());
    }
    let path = url::Url::parse(address)
        .ok()
        .filter(|u| u.scheme() == "file")
        .and_then(|u| u.to_file_path().ok())
        .unwrap_or_else(|| std::path::PathBuf::from(address));
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asked for at once; again every RETRY while it hasn't arrived (DDM started before the
    /// network), every REFRESH once it has.
    #[test]
    fn a_script_is_asked_again_until_it_arrives_then_now_and_then() {
        let t = Instant::now();
        assert!(due(false, None, t));
        assert!(!due(false, Some(t), t + RETRY / 2));
        assert!(due(false, Some(t), t + RETRY));
        assert!(!due(true, Some(t), t + RETRY));
        assert!(due(true, Some(t), t + REFRESH));
    }

    /// A script that wasn't there when first asked for (a file not written yet, a server not
    /// reachable yet) arrives at a later tick, without Options being opened again.
    #[test]
    fn a_script_missing_at_first_arrives_later() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("proxy.pac");
        let address = file.display().to_string();
        let arrived = |tries| {
            (0..tries).any(|_| {
                std::thread::sleep(Duration::from_millis(10));
                script(&address).is_some()
            })
        };
        tick(&address, rt.handle());
        assert!(!arrived(20), "not there yet");
        std::fs::write(
            &file,
            "function FindProxyForURL(u, h) { return \"DIRECT\"; }",
        )
        .unwrap();
        tick(&address, rt.handle());
        assert!(script(&address).is_none(), "not asked again before RETRY");
        // RETRY has gone by (the last ask moved back to say so): asked again, and it is there.
        ASKED
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .insert(address.clone(), Instant::now() - RETRY);
        tick(&address, rt.handle());
        assert!(arrived(500), "the script arrived");
    }
}
