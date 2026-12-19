//! What a torrent downloads and where: added with its chosen files, the choice changed while it
//! runs, added again (Recheck, Add trackers), moved, removed; a file played while unticked.

use super::*;

impl Torrents {
    /// Start (or keep) a torrent: `files` are indexes into `Meta::files` (None: all), each saved
    /// at `folder` + its path (see `Meta::folder_in`).
    pub async fn add(
        &self,
        torrent: &[u8],
        folder: &Path,
        files: Option<Vec<usize>>,
        peers: Vec<SocketAddr>,
        paused: bool,
    ) -> Result<String, TorrentError> {
        // Checked here too, whatever the caller (the app, the command line, a saved torrent).
        check_bytes(torrent)?;
        let wanted = librqbit::torrent_from_bytes(torrent)
            .map_err(|_| TorrentError::NotATorrent)?
            .info_hash
            .as_string();
        // An Internet Archive item gets the Archive's web seed and trackers (a magnet's added
        // before DDM knew them, `archive`).
        let known = archive::with_known(torrent, &self.archive);
        let torrent = known.as_deref().unwrap_or(torrent);
        let torrent =
            trackers::filter_torrent(torrent, self.proxied).unwrap_or_else(|| torrent.to_vec());
        // One that finished and left the session comes back with the pieces it had (`kept`).
        let map = self.session_dir.join(format!("{wanted}.bitv"));
        let (dir, bytes, at) = (
            self.parking.dir(&wanted),
            torrent.clone(),
            folder.to_owned(),
        );
        let _ = tokio::task::spawn_blocking(move || {
            if map.exists() {
                kept::forget(&dir);
            } else if let Some(bits) = kept::take(&dir, &bytes, &at) {
                let _ = std::fs::write(&map, bits);
            }
        })
        .await;
        // Its storage opens only these files (`parking`).
        self.parking.want(&wanted, files.clone(), folder.to_owned());
        let opts = AddTorrentOptions {
            paused,
            only_files: files,
            output_folder: Some(folder.to_string_lossy().into_owned()),
            // Resuming after a restart finds our own partial files there.
            overwrite: true,
            initial_peers: (!peers.is_empty()).then_some(peers),
            ..Default::default()
        };
        let res = {
            let _one = self.adding.lock().await;
            self.session
                .add_torrent(AddTorrent::from_bytes(torrent), Some(opts))
                .await
                .map_err(engine)?
        };
        let handle = res
            .into_handle()
            .ok_or_else(|| engine("the torrent was listed instead of started"))?;
        let got = handle.info_hash().as_string();
        if got != wanted {
            return Err(engine(format!(
                "the session answered with another torrent ({got}) for {wanted}"
            )));
        }
        self.refresh(&got);
        Ok(got)
    }

    /// Read a torrent file as soon as its pieces arrive. Seeking lets media players request
    /// metadata and jump around; librqbit waits for missing pieces as they are read.
    pub async fn stream(
        &self,
        hash: &str,
        file_index: usize,
    ) -> Result<
        impl tokio::io::AsyncRead + tokio::io::AsyncSeek + Send + Unpin + 'static,
        TorrentError,
    > {
        // Played while unticked: it gets its own file first (`parking`), its pieces then go there.
        if let Some(h) = self.session.get(id(hash)?) {
            let unparked = h
                .with_metadata(|m| {
                    self.parking
                        .unpark(hash, &[file_index], h.shared(), m)
                        .map_err(engine)
                })
                .map_err(engine)?;
            unparked?;
        }
        self.api
            .api_stream(id(hash)?, file_index)
            .await
            .map_err(engine)
    }

    /// Change which files are downloaded, running, paused or checking. A file ticked now gets
    /// its own file with what its neighbours' pieces brought of it; one unticked now leaves the
    /// folder when DDM made it and none of its own pieces is there (one with no piece of its own:
    /// unless it is whole) (`parking`).
    pub async fn choose(&self, hash: &str, files: &HashSet<usize>) -> Result<(), TorrentError> {
        let res = self.choose_now(hash, files).await;
        self.refresh(hash);
        res
    }

    pub(crate) async fn choose_now(
        &self,
        hash: &str,
        files: &HashSet<usize>,
    ) -> Result<(), TorrentError> {
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        let mut list: Vec<usize> = files.iter().copied().collect();
        list.sort_unstable();
        self.parking
            .want(hash, Some(list.clone()), h.output_folder().to_owned());
        // librqbit refuses to change a torrent checking its files: once it is checked. A check
        // paused (and so stopped) never ends: it is added again with these files, still paused.
        let st = h.stats();
        if let TorrentStatsState::Initializing { paused } = st.state {
            if paused && check_halted(&self.checks, hash, st.progress_bytes) {
                let torrent = h
                    .with_metadata(|m| m.torrent_bytes.to_vec())
                    .map_err(engine)?;
                drop(h);
                return self
                    .readd_now(hash, &torrent, false, Some(Some(list)))
                    .await;
            }
            h.wait_until_initialized().await.map_err(engine)?;
        }
        // A set: asked of every file (tens of thousands in some torrents).
        let before: Option<HashSet<usize>> = h.only_files().map(|b| b.into_iter().collect());
        let was = |i: usize| before.as_ref().is_none_or(|b| b.contains(&i));
        let ticked: Vec<usize> = list.iter().copied().filter(|i| !was(*i)).collect();
        if !ticked.is_empty() {
            let unparked = h
                .with_metadata(|m| {
                    self.parking
                        .unpark(hash, &ticked, h.shared(), m)
                        .map_err(engine)
                })
                .map_err(engine)?;
            unparked?;
        }
        self.session
            .update_only_files(&h, files)
            .await
            .map_err(engine)?;
        let count = h.with_metadata(|m| m.file_infos.len()).unwrap_or(0);
        let unticked: Vec<usize> = (0..count)
            .filter(|i| was(*i) && !files.contains(i))
            .collect();
        if !unticked.is_empty() {
            let have = pieces_of(&self.api, id(hash)?);
            let gone = self.parking.park(hash, &unticked, &have);
            if !gone.is_empty() {
                tracing::info!(
                    "torrents: {} unticked files taken out of the torrent's folder (nothing of \
                     theirs downloaded)",
                    gone.len()
                );
            }
        }
        Ok(())
    }

    /// Take it out of the session and add it again from `torrent` (its .torrent, perhaps with
    /// trackers added): the same folder, chosen files, paused or not, own limits and piece
    /// order. With `recheck`, every piece is read and checked again (Recheck); without, the
    /// pieces it had are kept (the session's piece map, which librqbit checks on a sample) and
    /// only the .torrent changes (Add trackers).
    pub async fn readd(
        &self,
        hash: &str,
        torrent: &[u8],
        recheck: bool,
    ) -> Result<(), TorrentError> {
        let res = self.readd_now(hash, torrent, recheck, None).await;
        self.refresh(hash);
        res
    }

    /// [`Self::readd`] with these files chosen (indexes into `Meta::files`; None: all): the
    /// ones the app keeps for it, whatever the session had.
    pub async fn readd_with(
        &self,
        hash: &str,
        torrent: &[u8],
        recheck: bool,
        files: Option<Vec<usize>>,
    ) -> Result<(), TorrentError> {
        let res = self.readd_now(hash, torrent, recheck, Some(files)).await;
        self.refresh(hash);
        res
    }

    /// `files`: the files to choose (None: the ones it has).
    pub(crate) async fn readd_now(
        &self,
        hash: &str,
        torrent: &[u8],
        recheck: bool,
        files: Option<Option<Vec<usize>>>,
    ) -> Result<(), TorrentError> {
        check_bytes(torrent)?;
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        let folder = PathBuf::from(
            self.api
                .api_torrent_details(id(hash)?)
                .map_err(engine)?
                .output_folder,
        );
        let (files, paused) = (files.unwrap_or_else(|| h.only_files()), h.is_paused());
        let limits = self.torrent_limits(hash);
        let order = h.piece_order();
        let first = self.first(hash).unwrap_or_default();
        drop(h);
        let map = self
            .session_dir
            .join(format!("{}.bitv", hash.to_ascii_lowercase()));
        let kept = if recheck {
            None
        } else {
            self.piece_map_now(hash)
        };
        self.session
            .delete(id(hash)?, false)
            .await
            .map_err(engine)?;
        // librqbit removes the piece map with the torrent; on Windows a file still mapped is
        // removed only once unmapped, so it is waited for: a recheck that found it would check
        // only a sample.
        if recheck {
            for _ in 0..50 {
                if std::fs::remove_file(&map).is_ok() || !map.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        } else if let Some(bits) = kept {
            let _ = std::fs::write(&map, bits);
        }
        self.add(torrent, &folder, files, Vec::new(), paused)
            .await?;
        if let Some((down, up)) = limits {
            let _ = self.set_torrent_limits(hash, down, up);
        }
        let _ = self.set_order(hash, order);
        let _ = self.set_first(hash, &first);
        Ok(())
    }

    /// The pieces kept of a torrent that isn't in the session are not to be believed (Recheck):
    /// added again, all of it is read and checked.
    pub fn forget_pieces(&self, hash: &str) {
        kept::forget(&self.parking.dir(hash));
    }

    /// The pieces of a finished torrent kept as it leaves the session (`kept`).
    async fn keep_pieces(&self, hash: &str) {
        let Some(h) = id(hash).ok().and_then(|i| self.session.get(i)) else {
            return;
        };
        let st = h.stats();
        if matches!(st.state, TorrentStatsState::Initializing { .. }) || !st.finished {
            return;
        }
        let Ok(torrent) = h.with_metadata(|m| m.torrent_bytes.to_vec()) else {
            return;
        };
        let folder = h.output_folder().to_owned();
        let (map, dir) = (self.piece_map_now(hash), self.parking.dir(hash));
        let Some(map) = map else {
            return;
        };
        let kept =
            tokio::task::spawn_blocking(move || kept::keep(&dir, &torrent, &folder, &map)).await;
        if let Ok(Err(e)) = kept {
            tracing::warn!("torrents: a finished torrent's pieces couldn't be kept: {e}");
        }
    }

    /// Take it out of the session; its files stay ([`crate::delete_files`] deletes them). A
    /// finished one's pieces are kept for when it is added again (`kept`).
    pub async fn remove(&self, hash: &str) -> Result<(), TorrentError> {
        self.keep_pieces(hash).await;
        let res = self.session.delete(id(hash)?, false).await.map_err(engine);
        self.refresh(hash);
        res
    }

    /// Detach a torrent from the session before renaming its folder on disk, preserving its
    /// saved piece bitmap, chosen files, pause state, rate limits and piece order so [`Self::attach`]
    /// can restore sharing at the new folder (or back at the old folder if the rename fails).
    pub async fn detach(&self, hash: &str) -> Result<Option<DetachedTorrent>, TorrentError> {
        let tid = id(hash)?;
        let Some(h) = self.session.get(tid) else {
            return Ok(None);
        };
        let (files, paused) = (h.only_files(), h.is_paused());
        let limits = self.torrent_limits(hash);
        let order = h.piece_order();
        let first = self.first(hash).unwrap_or_default();
        drop(h);
        let piece_map = self.piece_map_now(hash);
        self.session.delete(tid, false).await.map_err(engine)?;
        Ok(Some(DetachedTorrent {
            files,
            paused,
            limits,
            order,
            first,
            piece_map,
        }))
    }

    /// Re-attach a torrent detached by [`Self::detach`] at `folder`, restoring its saved piece
    /// bitmap, chosen files, pause state, rate limits and piece order.
    pub async fn attach(
        &self,
        hash: &str,
        torrent: &[u8],
        folder: &Path,
        fallback_files: Option<Vec<usize>>,
        detached: Option<DetachedTorrent>,
    ) -> Result<(), TorrentError> {
        let (files, paused, limits, order, piece_map) = match detached {
            Some(d) => (
                d.files,
                d.paused,
                d.limits,
                Some((d.order, d.first)),
                d.piece_map,
            ),
            None => (fallback_files, false, None, None, None),
        };
        if let Some(bits) = piece_map {
            let map = self
                .session_dir
                .join(format!("{}.bitv", hash.to_ascii_lowercase()));
            let _ = std::fs::write(map, bits);
        }
        self.add(torrent, folder, files, Vec::new(), paused).await?;
        if let Some((down, up)) = limits {
            let _ = self.set_torrent_limits(hash, down, up);
        }
        if let Some((order, first)) = order {
            let _ = self.set_order(hash, order);
            let _ = self.set_first(hash, &first);
        }
        Ok(())
    }
}
