//! Torrent settings (#39, #40): the torrent engine's configuration, the seeding and upload
//! limits.

use super::*;

impl Settings {
    /// The torrent engine as Torrent settings say (#40), its data in `state_dir`. None when they
    /// say to use the proxy and Proxy / Socks has no SOCKS5 one: torrents then don't start, never
    /// going around the proxy unasked.
    pub fn torrent_config(&self, state_dir: std::path::PathBuf) -> Option<mdm_torrent::Config> {
        let proxy = match (self.torrent_proxy, self.socks5_proxy()) {
            (true, None) => return None,
            (true, proxy) => proxy,
            (false, _) => None,
        };
        let blocklist = (!self.torrent_blocklist.trim().is_empty())
            .then(|| state_dir.join(crate::torrents::BLOCKLIST_FILE));
        Some(mdm_torrent::Config {
            listen: self.torrent_incoming,
            upnp: self.torrent_upnp,
            utp: self.torrent_utp,
            port: (self.torrent_port != 0).then_some(self.torrent_port),
            dht: self.torrent_dht,
            // LAN Boost on: torrents find each other on the home network too (BitTorrent's local
            // service discovery).
            lsd: self.torrent_lsd || self.lan_boost,
            proxy,
            // "No proxy/socks": the HTTP trackers too are asked directly.
            direct: self.proxy() == mdm_engine::Proxy::None,
            encryption: self.torrent_encryption,
            blocklist,
            // The chosen network adapter (#35, #143); the session takes it again when it starts.
            bind: crate::torrents::route_bind(&own_route()).ok().flatten(),
            ..mdm_torrent::Config::new(state_dir)
        })
    }

    /// Torrent settings' seeding limits: the share ratio, the seconds of sharing and the
    /// number of others sharing it at which a finished torrent stops being shared (None: that limit is off).
    pub fn sharing_limits(&self) -> crate::torrents::SharingLimits {
        crate::torrents::SharingLimits {
            ratio: self
                .torrent_stop_ratio_on
                .then(|| f64::from(self.torrent_stop_ratio.max(1)) / 100.0),
            secs: self
                .torrent_stop_minutes_on
                .then(|| u64::from(self.torrent_stop_minutes.max(1)) * 60),
            seeds: self
                .torrent_stop_seeds_on
                .then_some(self.torrent_stop_seeds.max(1)),
        }
    }

    /// Torrent settings' sharing of finished torrents: a torrent follows it unless it has a
    /// choice of its own (`TorrentSpec::sharing`).
    pub fn sharing(&self) -> crate::torrents::Sharing {
        crate::torrents::Sharing {
            keep: self.torrent_keep_sharing,
            limits: self.sharing_limits(),
        }
    }

    /// Torrent settings' upload limit for all torrents together, bytes/s (None: off).
    pub fn torrent_upload_limit(&self) -> Option<u64> {
        self.torrent_upload_on
            .then_some(self.torrent_upload_kb.max(1) * 1024)
    }
}
