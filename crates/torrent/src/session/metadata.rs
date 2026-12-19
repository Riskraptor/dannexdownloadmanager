//! A torrent's file list without downloading it: a .torrent read, a magnet's asked of the swarm
//! in rounds until it comes or the time is up, and of the Internet Archive or torrent cache
//! websites alongside when they may have it.

use super::*;

/// How long a round of a magnet's lookup lasts before it starts again (`Torrents::metadata`):
/// the peers that will answer at all have by then.
pub(crate) const METADATA_ROUND: Duration = Duration::from_secs(25);

/// How long a connection to a peer may take in a lookup's later rounds: the peers that
/// answer at once have been asked, the slow ones (a far or busy network) get longer.
pub(crate) const RETRY_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

impl Torrents {
    /// The file list, without downloading. A magnet asks the swarm, for at most `wait`; how
    /// that goes counts in `lookup`, if given, and DDM's log says how it ended. It ends with the
    /// session: one stopped because the network adapter changed must not go on asking peers
    /// through its old connections (`TorrentError::Stopped`: ask the next session).
    pub async fn metadata(
        &self,
        src: &Source,
        wait: Duration,
        lookup: Option<&Lookup>,
    ) -> Result<Meta, TorrentError> {
        tokio::select! {
            _ = self.session.cancellation_token().cancelled() => Err(TorrentError::Stopped),
            got = self.ask_metadata(src, wait, lookup) => got,
        }
    }

    async fn ask_metadata(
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
        let mut add: Result<String, _> = match src {
            // librqbit fetches v1 torrents only: a v2-only link is refused at once, not after
            // minutes of asking.
            Source::Magnet(m) if crate::magnet::v2_only(m) => return Err(TorrentError::V2Only),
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
        // The peers the link names (`x.pe`, BEP 9): asked first, every round.
        let named = match src {
            Source::Magnet(m) => crate::magnet::peers(m, self.local),
            Source::File(_) => Vec::new(),
        };
        // librqbit asks each peer once per lookup, and the trackers once: a peer busy, still
        // getting the file list itself or not reachable yet was never asked again, nor a seed
        // that came after the first answers, and a lookup with no answer waited the whole
        // `wait` for nothing. A magnet's lookup starts again each round, asking the trackers
        // and every peer anew; after the first, slow peers get longer to connect.
        // Elsewhere, alongside the peers: the first to bring the file list wins, the same
        // torrent only. A link to an Internet Archive item asks the Archive for the item's own
        // torrent (`archive::from_archive`); with Torrent settings' switch on, every link asks
        // the torrent cache websites (`cache::from_caches`), with the trackers DDM may contact.
        let caches = if self.cache_on.load(Ordering::Relaxed) {
            add.as_ref().ok().cloned()
        } else {
            None
        };
        let elsewhere = async {
            let Source::Magnet(m) = src else {
                return None;
            };
            let cache = async {
                let filtered = caches.as_deref()?;
                lookup.set_cache(CacheAsk::Asking);
                let got = crate::cache::from_caches(
                    filtered,
                    self.cache_http.as_ref(),
                    &self.caches,
                    self.local,
                    crate::cache::FETCH_TIMEOUT,
                )
                .await;
                if got.is_none() {
                    lookup.set_cache(CacheAsk::NotThere);
                }
                got
            };
            let archive =
                crate::archive::from_archive(m, self.http.as_ref(), &self.archive, self.local);
            first_of(cache, archive).await
        };
        tokio::pin!(elsewhere);
        let mut elsewhere_pending = magnet;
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
                initial_peers: (!named.is_empty()).then(|| named.clone()),
                metadata_progress: Some(lookup.next_round()),
                peer_opts: (round > 0 && !self.proxied).then(|| PeerConnectionOptions {
                    connect_timeout: Some(RETRY_CONNECT_TIMEOUT),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let ask = tokio::time::timeout(
                this,
                self.session.add_torrent(
                    match &add {
                        Ok(m) => AddTorrent::from_url(m.clone()),
                        Err(b) => AddTorrent::from_bytes(b.clone()),
                    },
                    Some(opts),
                ),
            );
            tokio::pin!(ask);
            let got = loop {
                tokio::select! {
                    res = &mut ask => break Ok(res),
                    own = &mut elsewhere, if elsewhere_pending => {
                        elsewhere_pending = false;
                        if let Some(own) = own {
                            break Err(own);
                        }
                    }
                }
            };
            let own = match got {
                // The peers can't be asked at all (no DHT, no tracker DDM may contact, no peer
                // named: through a proxy, say): the Archive's or a cache's answer decides.
                Ok(Ok(Err(e))) if elsewhere_pending => {
                    elsewhere_pending = false;
                    match tokio::time::timeout(left, &mut elsewhere).await {
                        Ok(Some(own)) => own,
                        _ => break Ok(Err(e)),
                    }
                }
                Ok(res) => {
                    if res.is_ok() || t0.elapsed() + Duration::from_secs(1) >= wait {
                        break res;
                    }
                    round += 1;
                    tracing::info!(
                        "torrents: no file list yet after {:.0} s, asking the peers again \
                         (round {})",
                        t0.elapsed().as_secs_f64(),
                        round + 1
                    );
                    continue;
                }
                Err(own) => own,
            };
            // The Archive's or a cache's torrent first: listed from its bytes at once, this round
            // of the peers' dropped. The peers it had found can't be read from librqbit before
            // it ends; the download asks the trackers and the DHT again at its start, and the
            // link's own peers (`x.pe`) are kept below.
            add = Err(trackers::filter_torrent(&own, self.proxied).unwrap_or(own));
            round += 1;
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
                    match src {
                        Source::File(b) => crate::meta::not_a_torrent(b),
                        Source::Magnet(_) => TorrentError::NotATorrent,
                    }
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
            .collect::<Vec<FileEntry>>();
        let mut torrent = r.torrent_bytes.to_vec();
        let (mut peers, mut selected) = (r.seen_peers, None);
        if let Source::Magnet(m) = src {
            // Its web seeds (`ws=`) go into the .torrent built from its metadata, where
            // `webseed` finds them as it finds a .torrent's own (`url-list`).
            let seeds = crate::magnet::web_seeds(m);
            if !seeds.is_empty()
                && let Some(with) = crate::webseed::with_web_seeds(&torrent, &seeds)
            {
                torrent = with;
            }
            for p in named {
                if !peers.contains(&p) {
                    peers.push(p);
                }
            }
            selected = crate::magnet::selected(m, files.len());
        }
        // An Internet Archive item: the Archive's web seed and trackers, which a magnet's
        // metadata never names (`archive`); no request, so nothing waits for one.
        if let Some(with) = crate::archive::with_known(&torrent, &self.archive) {
            torrent = with;
        }
        Ok(Meta {
            name: r
                .info
                .name()
                .map(|n| n.into_owned())
                .unwrap_or_else(|| r.info_hash.as_string()),
            info_hash: r.info_hash.as_string(),
            private: r.info.info().private,
            files,
            piece_length: r.info.lengths().default_piece_length(),
            torrent,
            peers,
            selected,
        })
    }
}

/// The first of `a` and `b` to give something; None when neither does.
async fn first_of<T>(
    a: impl std::future::Future<Output = Option<T>>,
    b: impl std::future::Future<Output = Option<T>>,
) -> Option<T> {
    tokio::pin!(a, b);
    let (mut a_on, mut b_on) = (true, true);
    while a_on || b_on {
        tokio::select! {
            got = &mut a, if a_on => match got {
                Some(got) => return Some(got),
                None => a_on = false,
            },
            got = &mut b, if b_on => match got {
                Some(got) => return Some(got),
                None => b_on = false,
            },
        }
    }
    None
}
