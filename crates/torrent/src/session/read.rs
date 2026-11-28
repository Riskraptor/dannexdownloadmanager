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
        let seen = self.watch.get(hash)?;
        let (files, piece) = files_of(seen.handle.as_ref()?)?;
        Some((files, seen.chosen.clone(), piece))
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
