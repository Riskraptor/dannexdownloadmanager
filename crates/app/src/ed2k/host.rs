//! The app's eD2k client (`Host`): made when the first eD2k download starts, following the
//! settings, stopped a minute after the last download; and the server lists (`server.met`)
//! fetched for Options → eD2k.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The biggest `server.met` fetched (real ones are a few KB).
const SERVER_MET_MAX: u64 = 4 << 20;

/// How long the client stays once no eD2k download runs (servers don't like clients that log in
/// again and again).
const IDLE: Duration = Duration::from_secs(60);

/// What came of a server list fetched beside the window (`fetch_server_met`).
pub enum Fetched {
    /// Its servers ("host:port"), and the list's address.
    Servers(Vec<String>, String),
    /// It couldn't be fetched or read: the address, and why.
    Failed(String, String),
}

/// Fetch the server list (`server.met`) at `address` with DDM's own downloader (its proxy, DNS
/// and network adapter), and read its servers.
pub async fn fetch_server_met(address: String) -> Fetched {
    let url = match url::Url::parse(address.trim()) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => u,
        // i18n: an error: the server list's address (Options → eD2k, or an eD2k server list link) isn't a web address
        _ => return Fetched::Failed(address, crate::i18n::t("not a web address").into()),
    };
    let remote = crate::torrents::Remote {
        url,
        parts: crate::app::RequestParts {
            headers: Default::default(),
            opts: crate::settings::own_net(),
        },
    };
    match crate::torrents::fetch_small(remote, SERVER_MET_MAX).await {
        Ok(Some(bytes)) => match mdm_ed2k::parse_server_met(&bytes) {
            Ok(list) if !list.is_empty() => {
                Fetched::Servers(list.iter().map(|s| s.addr.to_string()).collect(), address)
            }
            // i18n: an error: the server list (server.met) fetched has no server in it, or isn't one
            _ => Fetched::Failed(address, crate::i18n::t("it holds no server").into()),
        },
        // i18n: an error: the server list (server.met) is far bigger than one can be
        Ok(None) => Fetched::Failed(address, crate::i18n::t("it is too big").into()),
        Err(e) => Fetched::Failed(address, e),
    }
}

/// The app's eD2k client, made when the first eD2k download starts, and the server lists being
/// fetched for it.
#[derive(Clone, Default)]
pub struct Host {
    client: Arc<Mutex<Option<mdm_ed2k::Client>>>,
    fetched: Arc<Mutex<Vec<Fetched>>>,
    idle_since: Arc<Mutex<Option<Instant>>>,
}

impl Host {
    /// The client, made now with `cfg` when there is none, or when the one running goes through
    /// another network adapter than `cfg`'s (that one ends).
    pub fn client(&self, rt: &tokio::runtime::Handle, cfg: mdm_ed2k::Config) -> mdm_ed2k::Client {
        let mut c = self.client.lock().unwrap();
        if let Some(old) = c.take_if(|c| c.route() != cfg.route) {
            tracing::info!("ed2k: the network adapter changed, client made again");
            old.shutdown();
        }
        c.get_or_insert_with(|| {
            tracing::info!(
                "ed2k: client made: {} server(s), port {}, incoming {}, upload {} B/s",
                cfg.servers.len(),
                cfg.port,
                cfg.listen,
                cfg.upload_limit
            );
            mdm_ed2k::Client::new(cfg, rt.clone())
        })
        .clone()
    }

    /// The client, when one was made.
    pub fn running(&self) -> Option<mdm_ed2k::Client> {
        self.client.lock().unwrap().clone()
    }

    /// The servers and the upload limit of `s`, for the client running (the port and incoming
    /// connections are taken by the next one; another network adapter ends it at once).
    pub fn apply(&self, s: &crate::settings::Settings) {
        if let Some(c) = self.running() {
            c.set_servers(s.ed2k_server_list());
            c.set_upload_limit(s.ed2k_upload_limit());
        }
    }

    /// Every 2 s: a minute after the last eD2k download stopped (`busy` false), the client goes
    /// (it logs out and stops listening); the next download makes one with the settings of then.
    pub fn stop_if_idle(&self, busy: bool) {
        let mut since = self.idle_since.lock().unwrap();
        if busy || self.client.lock().unwrap().is_none() {
            *since = None;
            return;
        }
        if since.get_or_insert_with(Instant::now).elapsed() < IDLE {
            return;
        }
        *since = None;
        if let Some(c) = self.client.lock().unwrap().take() {
            tracing::info!("ed2k: no download ran for a minute, client stopped");
            c.shutdown();
        }
    }

    /// DDM ends, or its connections go another way: the client's all close, and every eD2k
    /// download stops where it is (its state saved).
    pub fn shutdown(&self) {
        if let Some(c) = self.client.lock().unwrap().take() {
            c.shutdown();
        }
    }

    /// Fetch the server list at `address` beside the window; its servers come in
    /// [`Host::take_fetched`].
    pub fn fetch_servers(&self, rt: &tokio::runtime::Handle, address: String) {
        let out = self.fetched.clone();
        rt.spawn(async move {
            let got = fetch_server_met(address).await;
            out.lock().unwrap().push(got);
        });
    }

    /// The server lists fetched since the last look.
    pub fn take_fetched(&self) -> Vec<Fetched> {
        std::mem::take(&mut *self.fetched.lock().unwrap())
    }
}
