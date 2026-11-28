//! A torrent's file list without downloading it: a .torrent read, a magnet's asked of the swarm
//! in rounds until it comes or the time is up.

use super::*;

/// How long a round of a magnet's lookup lasts before it starts again (`Torrents::metadata`):
/// the peers that will answer at all have by then.
pub(crate) const METADATA_ROUND: Duration = Duration::from_secs(25);

/// How long a connection to a peer may take in a lookup's later rounds: the peers that
/// answer at once have been asked, the slow ones (a far or busy network) get longer.
pub(crate) const RETRY_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

impl Torrents {
    /// The file list, without downloading. A magnet asks the swarm, for at most `wait`; how
    /// that goes counts in `lookup`, if given, and DDM's log says how it ended.
    pub async fn metadata(
        &self,
        src: &Source,
        wait: Duration,
        lookup: Option<&Lookup>,
    ) -> Result<Meta, TorrentError> {
        // Counted whether or not someone watches: DDM's log says how a magnet's lookup went.
        let own = Lookup::default();
        let lookup = lookup.unwrap_or(&own);
        let t0 = std::time::Instant::now();
        let dht = self.session.get_dht();
        lookup.dht_on.store(dht.is_some(), Ordering::Relaxed);
        if let Some(d) = dht {
            let _ = lookup.dht.set(d.clone());
        }
        // A magnet link, or a .torrent's bytes.
        let add: Result<String, _> = match src {
            // Only the trackers DDM may contact (#40, `trackers`).
            Source::Magnet(m) => {
                let m = trackers::filter_magnet(m, self.proxied);
                lookup
                    .trackers
                    .store(trackers::in_magnet(&m).len(), Ordering::Relaxed);
                let s = lookup.status();
                tracing::info!(
                    "torrents: asking peers for a magnet link's file list ({} trackers, DHT {})",
                    s.trackers,
                    if s.dht {
                        format!("{} nodes", s.dht_nodes)
                    } else {
                        "off".to_owned()
                    }
                );
                Ok(m)
            }
            Source::File(b) => {
                Err(trackers::filter_torrent(b, self.proxied).unwrap_or_else(|| b.clone()))
            }
        };
        let magnet = add.is_ok();
        // librqbit asks each peer once per lookup, and the trackers once: a peer busy, still
        // getting the file list itself or not reachable yet was never asked again, nor a seed
        // that came after the first answers, and a lookup with no answer waited the whole
        // `wait` for nothing. A magnet's lookup starts again each round, asking the trackers
        // and every peer anew; after the first, slow peers get longer to connect.
        let mut round = 0u32;
        let res = loop {
            let left = wait.saturating_sub(t0.elapsed());
            let this = if magnet {
                left.min(METADATA_ROUND)
            } else {
                left
            };
            let opts = AddTorrentOptions {
                list_only: true,
                metadata_progress: Some(lookup.next_round()),
                peer_opts: (round > 0 && !self.proxied).then(|| PeerConnectionOptions {
                    connect_timeout: Some(RETRY_CONNECT_TIMEOUT),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let res = tokio::time::timeout(
                this,
                self.session.add_torrent(
                    match &add {
                        Ok(m) => AddTorrent::from_url(m.clone()),
                        Err(b) => AddTorrent::from_bytes(b.clone()),
                    },
                    Some(opts),
                ),
            )
            .await;
            if res.is_ok() || t0.elapsed() + Duration::from_secs(1) >= wait {
                break res;
            }
            round += 1;
            tracing::info!(
                "torrents: no file list yet after {:.0} s, asking the peers again (round {})",
                t0.elapsed().as_secs_f64(),
                round + 1
            );
        };
        if magnet {
            let secs = t0.elapsed().as_secs_f64();
            let summary = lookup_summary(&lookup.status());
            match &res {
                Ok(Ok(_)) => tracing::info!("torrents: file list after {secs:.1} s: {summary}"),
                Ok(Err(e)) => {
                    tracing::warn!("torrents: no file list after {secs:.1} s ({e:#}): {summary}")
                }
                Err(_) => tracing::warn!(
                    "torrents: no file list: no peer sent it in {secs:.0} s: {summary}"
                ),
            }
        }
        let res = res
            .map_err(|_| TorrentError::MetadataTimeout)?
            .map_err(|e| {
                let text = format!("{e:#}");
                if text.contains("decoding torrent") || text.contains("valid magnet") {
                    TorrentError::NotATorrent
                } else {
                    engine(text)
                }
            })?;
        let AddTorrentResponse::ListOnly(r) = res else {
            return Err(engine("the torrent was started instead of listed"));
        };
        // Refused before anyone picks files from it (#40).
        safe_names(r.info.iter_file_details())?;
        let files = r
            .info
            .iter_file_details()
            .map(|f| FileEntry {
                path: f.filename.to_pathbuf(),
                size: f.len,
                padding: f.attrs().padding,
            })
            .collect();
        Ok(Meta {
            name: r
                .info
                .name()
                .map(|n| n.into_owned())
                .unwrap_or_else(|| r.info_hash.as_string()),
            info_hash: r.info_hash.as_string(),
            files,
            piece_length: r.info.lengths().default_piece_length(),
            torrent: r.torrent_bytes.to_vec(),
            peers: r.seen_peers,
        })
    }
}
