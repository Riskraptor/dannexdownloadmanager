//! What the session holds, read now (waiting on librqbit) or as last read (never waiting: the
//! window's thread asks these, #693).

use super::*;

impl Torrents {
    /// Whether the session still has it (resume data from an earlier run).
    pub fn has(&self, hash: &str) -> bool {
        id(hash).is_ok_and(|i| self.session.get(i).is_some())
    }

    /// Its numbers now, from librqbit: this waits while the torrent's state is held (a pause
    /// waits for the writes under way, #693), so never on the window's thread, which takes
    /// [`Self::seen`].
    pub fn stats(&self, hash: &str) -> Result<Stats, TorrentError> {
        let h = self.session.get(id(hash)?).ok_or(TorrentError::Unknown)?;
        Ok(stats_of(&h, hash, &self.checks))
    }

    /// Read it again now, after a change made here: what the window takes ([`Self::seen`])
    /// says so at once, not at the next reading. Waits as [`Self::stats`] does.
    pub(crate) fn refresh(&self, hash: &str) {
        let seen = id(hash)
            .ok()
            .and_then(|i| self.session.get(i))
            .map(|h| read_one(&h, hash, &self.checks));
        self.watch.put(hash, seen);
    }

    /// Its numbers as last read (None: not in the session). They are read every 200 ms on a
    /// thread of their own, and at once after each change made here (#693). Never waits on
    /// librqbit: the window's thread asks this.
    pub fn seen(&self, hash: &str) -> Option<Stats> {
        self.watch.get(hash).map(|s| s.stats.clone())
    }

    /// Its files (as in `Meta::files`), which are chosen (None: all), and the piece size, as
    /// last read. Never waits, as [`Self::seen`].
    pub fn seen_files(&self, hash: &str) -> Option<(Vec<FileEntry>, Option<Vec<usize>>, u32)> {
        let (files, chosen, piece) = self.seen_files_shared(hash)?;
        Some((files.to_vec(), chosen, piece))
    }

    /// [`Self::seen_files`] without copying the list: a torrent's files are read from its
    /// metadata once (they never change), and shared from then on. The progress window asks at
    /// every frame, and a torrent of tens of thousands of files was read again each time.
    pub fn seen_files_shared(&self, hash: &str) -> Option<SeenFiles> {
        let seen = self.watch.get(hash)?;
        let key = hash.to_ascii_lowercase();
        let cached = self.files_cache.lock().unwrap().get(&key).cloned();
        let (files, piece) = match cached {
            Some(c) => c,
            None => {
                let (files, piece) = files_of(seen.handle.as_ref()?)?;
                let made = (Arc::new(files), piece);
                let mut cache = self.files_cache.lock().unwrap();
                // Torrents come and go: a few hundred kept at most.
                if cache.len() > 256 {
                    cache.clear();
                }
                cache.insert(key, made.clone());
                made
            }
        };
        Some((files, seen.chosen.clone(), piece))
    }

    /// Where its file `index` (as in `Meta::files`) is on the disk, whole or not. Never waits, as
    /// [`Self::seen`].
    pub fn seen_path(&self, hash: &str, index: usize) -> Option<std::path::PathBuf> {
        let (files, _, _) = self.seen_files_shared(hash)?;
        let path = &files.get(index)?.path;
        Some(self.handle(hash)?.output_folder().join(path))
    }

    /// Whether it is private (BEP 27: its peers come from its trackers only), from its metadata.
    /// Never waits, as [`Self::seen`].
    pub fn seen_private(&self, hash: &str) -> bool {
        self.handle(hash)
            .and_then(|h| h.with_metadata(|m| m.info.info().private).ok())
            .unwrap_or(false)
    }

    /// Its peers, trackers and pieces as last read; asking keeps them read for 2 s more (the
    /// first time, they come with the next reading: empty until then). Never waits, as
    /// [`Self::seen`].
    pub fn seen_swarm(&self, hash: &str) -> Swarm {
        self.watch.want(hash);
        self.watch
            .get(hash)
            .and_then(|s| s.swarm.clone())
            .unwrap_or_default()
    }

    /// Its librqbit handle as last read: for what doesn't wait on its state (its limits, its
    /// piece order, its metadata). librqbit's own list waits while an add opens the files.
    pub(crate) fn handle(&self, hash: &str) -> Option<Handle> {
        self.watch.get(hash)?.handle.clone()
    }

    /// The peers it is talking to.
    pub fn peers(&self, hash: &str) -> Vec<Peer> {
        match id(hash) {
            Ok(i) => peers_of(&self.api, i),
            Err(_) => Vec::new(),
        }
    }

    /// Its files (as in `Meta::files`), which are chosen (None: all), and the piece size.
    pub fn files(&self, hash: &str) -> Option<(Vec<FileEntry>, Option<Vec<usize>>, u32)> {
        let h = self.session.get(id(hash).ok()?)?;
        let (files, piece) = files_of(&h)?;
        Some((files, chosen_of(&h), piece))
    }

    /// What each of its trackers says of its swarm now (`scrape`: seeds, peers, finished
    /// downloads), asked together, in the order of [`Self::trackers`]. Waits for the slowest, at
    /// most [`scrape::TIMEOUT`]; never on the window's thread.
    pub async fn scrape(&self, hash: &str) -> Vec<(String, Scrape)> {
        let trackers = match id(hash).ok().and_then(|i| self.session.get(i)) {
            Some(h) => trackers_of(&h),
            None => return Vec::new(),
        };
        let Some(client) = self.http.clone() else {
            let why = Scrape::Failed("no HTTP client".into());
            return trackers.into_iter().map(|t| (t, why.clone())).collect();
        };
        let mut asks = tokio::task::JoinSet::new();
        for (k, t) in trackers.iter().enumerate() {
            let (t, hash, client) = (t.clone(), hash.to_owned(), client.clone());
            let (proxied, udp, local) = (self.proxied, self.udp.clone(), self.local);
            asks.spawn(async move {
                (
                    k,
                    scrape::ask(&t, &hash, &client, proxied, &udp, local).await,
                )
            });
        }
        let mut got: Vec<Option<Scrape>> = vec![None; trackers.len()];
        while let Some(Ok((k, s))) = asks.join_next().await {
            got[k] = Some(s);
        }
        trackers
            .into_iter()
            .zip(got)
            .map(|(t, s)| (t, s.unwrap_or(Scrape::Failed("stopped".into()))))
            .collect()
    }

    pub fn trackers(&self, hash: &str) -> Vec<String> {
        match id(hash).ok().and_then(|i| self.session.get(i)) {
            Some(h) => trackers_of(&h),
            None => Vec::new(),
        }
    }

    /// Which pieces are there (empty while it isn't checked yet).
    pub fn pieces(&self, hash: &str) -> Vec<bool> {
        match id(hash) {
            Ok(i) => pieces_of(&self.api, i),
            Err(_) => Vec::new(),
        }
    }

    /// Every torrent the session holds (to forget ones the app no longer lists).
    pub fn hashes(&self) -> Vec<String> {
        self.session
            .with_torrents(|all| all.map(|(_, h)| h.info_hash().as_string()).collect())
    }

    /// Where peers can reach us (None when not listening).
    pub fn listen_addr(&self) -> Option<SocketAddr> {
        self.session.listen_addr()
    }
}
