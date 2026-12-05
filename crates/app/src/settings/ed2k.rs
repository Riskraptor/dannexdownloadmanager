//! Options → eD2k: the eD2k client's configuration, its servers.

use super::*;

impl Settings {
    /// The servers to try, in order (those that read as "host:port").
    pub fn ed2k_server_list(&self) -> Vec<mdm_ed2k::ServerAddr> {
        let mut out: Vec<mdm_ed2k::ServerAddr> = Vec::new();
        for s in &self.ed2k_servers {
            if let Some(a) = mdm_ed2k::ServerAddr::parse(s)
                && !out.contains(&a)
            {
                out.push(a);
            }
        }
        out
    }

    /// Add `servers` ("host:port") after those there, each once; how many were new.
    pub fn add_ed2k_servers(&mut self, servers: &[String]) -> usize {
        let mut known = self.ed2k_server_list();
        let mut added = 0;
        for s in servers {
            if let Some(a) = mdm_ed2k::ServerAddr::parse(s)
                && !known.contains(&a)
            {
                self.ed2k_servers.push(a.to_string());
                known.push(a);
                added += 1;
            }
        }
        added
    }

    /// The limit for every eD2k upload together, bytes/s (0: nothing is shared).
    pub fn ed2k_upload_limit(&self) -> u64 {
        self.ed2k_upload_kb.saturating_mul(1024)
    }

    /// DDM's identity on the eD2k network, made the first time it is needed (and then kept with
    /// the settings): true when it was made now.
    pub fn ensure_ed2k_user_hash(&mut self) -> bool {
        if mdm_ed2k::user_hash_from_hex(&self.ed2k_user_hash).is_some() {
            return false;
        }
        self.ed2k_user_hash = hex::encode_upper(mdm_ed2k::new_user_hash());
        true
    }

    /// The eD2k client as Options → eD2k says, through the network adapter downloads use (#35);
    /// an error when that adapter isn't connected (nothing may then go around it). Off-screen
    /// test copies take no connections (they would ask the firewall).
    pub fn ed2k_config(&self) -> Result<mdm_ed2k::Config, String> {
        let bind = match own_route() {
            mdm_engine::Route::Any => None,
            mdm_engine::Route::Bound(b) => Some(
                b.v4.map(std::net::IpAddr::V4)
                    .or(b.v6.map(std::net::IpAddr::V6))
                    .ok_or_else(|| adapter_down(&b.label))?,
            ),
            mdm_engine::Route::Down { label } => return Err(adapter_down(&label)),
        };
        Ok(mdm_ed2k::Config {
            user_hash: mdm_ed2k::user_hash_from_hex(&self.ed2k_user_hash)
                .unwrap_or_else(mdm_ed2k::new_user_hash),
            port: self.ed2k_port,
            listen: self.ed2k_incoming && !crate::offscreen(),
            bind,
            servers: self.ed2k_server_list(),
            upload_limit: self.ed2k_upload_limit(),
            ..mdm_ed2k::Config::default()
        })
    }
}

fn adapter_down(label: &str) -> String {
    crate::i18n::fmt(
        crate::i18n::t("the network adapter {adapter} is not connected"),
        &[("adapter", label)],
    )
}
