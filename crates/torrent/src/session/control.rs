//! A torrent paused and started again (a check let finish first), its piece order, its limits
//! and the session's, and the session stopped with every torrent's pieces saved.

use super::*;

impl Torrents {
    pub async fn pause(&self, hash: &str) -> Result<(), TorrentError> {
        let res = self.pause_now(hash).await;
        self.refresh(hash);
        res
    }

    pub(crate) async fn pause_now(&self, hash: &str) -> Result<(), TorrentError> {
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        match h.stats().state {
            TorrentStatsState::Paused => Ok(()),
            // librqbit pausing a check stops it where it is and leaves the torrent Initializing
            // for good (a Recheck stuck at 17 %): the check ends first, then it is paused.
            TorrentStatsState::Initializing { .. } => {
                let session = self.session.clone();
                let (wanted, hash) = (self.pause_after_check.clone(), hash.to_owned());
                wanted.lock().unwrap().insert(hash.clone());
                tokio::spawn(async move {
                    let checked = h.wait_until_initialized().await.is_ok();
                    let still_wanted = wanted.lock().unwrap().remove(&hash);
                    if checked
                        && still_wanted
                        && !matches!(h.stats().state, TorrentStatsState::Paused)
                    {
                        let _ = session.pause(&h).await;
                    }
                });
                Ok(())
            }
            _ => {
                self.session.pause(&h).await.map_err(engine)?;
                self.save_piece_map(hash);
                Ok(())
            }
        }
    }

    /// Write a torrent's piece map (`<hash>.bitv`, librqbit's) as the session has it now.
    /// librqbit writes it only every 16 MiB downloaded, when the torrent finishes, and when the
    /// session itself goes away, which DDM's exit never waited for: the next session found the
    /// pieces since the last write missing (a small torrent paused at 40 % came back at 0 %)
    /// and fetched them again. Written in place, as librqbit's own writer does (it keeps the
    /// file open); only over a map librqbit made (after the torrent's first check).
    pub(crate) fn save_piece_map(&self, hash: &str) {
        use std::io::Write;
        let map = self
            .session_dir
            .join(format!("{}.bitv", hash.to_ascii_lowercase()));
        let Ok(i) = id(hash) else { return };
        let Ok((bits, _)) = self.api.api_dump_haves(i) else {
            return;
        };
        let bytes = bits.as_raw_slice();
        let written = std::fs::OpenOptions::new()
            .write(true)
            .open(&map)
            .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
        if let Err(e) = written
            && map.exists()
        {
            tracing::warn!("torrents: a piece map couldn't be saved: {e}");
        }
    }

    /// A torrent's piece map (`<hash>.bitv`'s bytes) as the session has it now, for a torrent
    /// taken out and added again (Add trackers, a folder moved). The file lags behind (see
    /// [`Self::save_piece_map`]): read just after a recheck, it held what the check hadn't yet
    /// reached, the torrent came back without pieces it had, and a file unticked then was
    /// taken out of the folder as if nothing of it had come. The file only when the session
    /// has no map for it yet (still checking).
    pub(crate) fn piece_map_now(&self, hash: &str) -> Option<Vec<u8>> {
        if let Ok(i) = id(hash)
            && let Ok((bits, _)) = self.api.api_dump_haves(i)
        {
            return Some(bits.as_raw_slice().to_vec());
        }
        std::fs::read(
            self.session_dir
                .join(format!("{}.bitv", hash.to_ascii_lowercase())),
        )
        .ok()
    }

    /// Start it again. One still checking its files (added paused, or restored at start) is
    /// waited for: it is Paused only once checked, and unpausing it before did nothing, so it
    /// stayed paused (seen on Linux, where the check took longer than the call).
    pub async fn resume(&self, hash: &str) -> Result<(), TorrentError> {
        let res = self.resume_now(hash).await;
        self.refresh(hash);
        res
    }

    pub(crate) async fn resume_now(&self, hash: &str) -> Result<(), TorrentError> {
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        // A pause waiting for the check to end is taken back: the last click wins.
        self.pause_after_check.lock().unwrap().remove(hash);
        let st = h.stats();
        // A check librqbit stopped (paused while checking) never ends by itself: starting the
        // torrent starts the check again. One still checking is waited for, as above.
        let halted = matches!(st.state, TorrentStatsState::Initializing { paused: true })
            && check_halted(&self.checks, hash, st.progress_bytes);
        if matches!(st.state, TorrentStatsState::Initializing { .. }) && !halted {
            h.wait_until_initialized().await.map_err(engine)?;
        }
        if !halted && !matches!(h.stats().state, TorrentStatsState::Paused) {
            return Ok(());
        }
        self.session.unpause(&h).await.map_err(engine)
    }

    /// The order its pieces are downloaded in (#39). Never waits, as [`Self::seen`].
    pub fn order(&self, hash: &str) -> Option<PieceOrder> {
        Some(self.handle(hash)?.piece_order())
    }

    /// Change the order its pieces are downloaded in, running or not: the next piece each peer
    /// is asked for follows it (#39). Never waits, as [`Self::seen`].
    pub fn set_order(&self, hash: &str, order: PieceOrder) -> Result<(), TorrentError> {
        let h = self.handle(hash).ok_or(TorrentError::Unknown)?;
        h.set_piece_order(order);
        Ok(())
    }

    /// The files downloaded before the others (indexes into `Meta::files`). Never waits, as
    /// [`Self::seen`].
    pub fn first(&self, hash: &str) -> Option<Vec<usize>> {
        let levels = self.handle(hash)?.file_priorities();
        Some((0..levels.len()).filter(|i| levels[*i] > 0).collect())
    }

    /// Download `files` before the others (none: no file first), running or not: the next piece
    /// each peer is asked for follows it. Which files are downloaded at all is [`Self::choose`]'s.
    /// Never waits, as [`Self::seen`].
    pub fn set_first(&self, hash: &str, files: &[usize]) -> Result<(), TorrentError> {
        let h = self.handle(hash).ok_or(TorrentError::Unknown)?;
        let mut levels = vec![0; files.iter().max().map_or(0, |i| i + 1)];
        for i in files {
            levels[*i] = 1;
        }
        h.set_file_priorities(levels);
        Ok(())
    }

    /// Ask its trackers (and the DHT) for peers again now: a running torrent is paused and
    /// started again, which announces it afresh; a paused one announces when it starts.
    pub async fn reannounce(&self, hash: &str) -> Result<(), TorrentError> {
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        if !matches!(h.stats().state, TorrentStatsState::Live) {
            return Ok(());
        }
        let res = match self.session.pause(&h).await {
            Ok(()) => self.session.unpause(&h).await,
            Err(e) => Err(e),
        };
        self.refresh(hash);
        res.map_err(engine)
    }

    /// The whole session's download limit, bytes/s (None: unlimited): every torrent together.
    /// Setting the same rate again changes nothing (a new limiter would start a new burst), so
    /// it may be called often.
    pub fn set_download_limit(&self, bps: Option<u64>) {
        let want = rate(bps);
        if self.session.ratelimits.get_config().download_bps != want {
            self.session.ratelimits.set_download_bps(want);
        }
    }

    /// The whole session's download limit now, bytes/s (None: unlimited).
    pub fn download_limit(&self) -> Option<u64> {
        let c = self.session.ratelimits.get_config();
        c.download_bps.map(|b| u64::from(b.get()))
    }

    /// The whole session's upload limit, bytes/s (None: unlimited): every torrent together.
    /// The same rate again changes nothing, as for [`Self::set_download_limit`].
    pub fn set_upload_limit(&self, bps: Option<u64>) {
        let want = rate(bps);
        if self.session.ratelimits.get_config().upload_bps != want {
            self.session.ratelimits.set_upload_bps(want);
        }
    }

    /// Protocol encryption for the connections to peers made and accepted from now on; those
    /// already open stay as they are. Cheap: called each frame, as the limits.
    pub fn set_encryption(&self, policy: Encryption) {
        if self.session.encryption() != policy {
            self.session.set_encryption(policy);
        }
    }

    /// The network came back (or another took its place): the peers that went with it are dialled
    /// again at once, the trackers and the DHT asked. librqbit notices by itself; a caller that
    /// knows sooner says so. False: nothing to do yet (it was told a moment ago).
    pub fn network_changed(&self) -> bool {
        self.session.network_changed()
    }

    /// Torrent settings' "Also ask torrent cache websites": a magnet's file list is asked of
    /// them too from the next lookup on (`cache`). Cheap: called each frame, as the limits.
    pub fn set_cache(&self, on: bool) {
        self.cache_on.store(on, Ordering::Relaxed);
    }

    /// The whole session's upload limit now, bytes/s (None: unlimited).
    pub fn upload_limit(&self) -> Option<u64> {
        let c = self.session.ratelimits.get_config();
        c.upload_bps.map(|b| u64::from(b.get()))
    }

    /// One torrent's own limits, bytes/s (None: unlimited), on top of the session's. They apply
    /// at once, running or paused, and last while the session runs (librqbit doesn't save them).
    /// Never waits, as [`Self::seen`].
    pub fn set_torrent_limits(
        &self,
        hash: &str,
        down: Option<u64>,
        up: Option<u64>,
    ) -> Result<(), TorrentError> {
        let h = self.handle(hash).ok_or(TorrentError::Unknown)?;
        let want = librqbit::limits::LimitsConfig {
            download_bps: rate(down),
            upload_bps: rate(up),
        };
        // The same limits again change nothing (a new limiter would start a new burst), so
        // they may be set often.
        if h.ratelimits() != want {
            h.set_ratelimits(want);
        }
        Ok(())
    }

    /// One torrent's own limits (down, up), as `set_torrent_limits` stored them. Never waits.
    pub fn torrent_limits(&self, hash: &str) -> Option<(Option<u64>, Option<u64>)> {
        let h = self.handle(hash)?;
        let c = h.ratelimits();
        let get = |v: Option<NonZeroU32>| v.map(|b| u64::from(b.get()));
        Some((get(c.download_bps), get(c.upload_bps)))
    }

    /// Stop every torrent and the session; each torrent's pieces are saved for the next one
    /// (`save_piece_map`).
    pub async fn stop(&self) {
        self.watch.close();
        self.session.stop().await;
        for hash in self.hashes() {
            self.save_piece_map(&hash);
        }
    }
}
