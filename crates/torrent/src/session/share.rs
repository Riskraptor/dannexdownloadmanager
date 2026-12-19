//! A finished torrent shared again: looked at first, so what is missing of it is never fetched
//! again unseen.

use super::*;

impl Torrents {
    /// Share a finished torrent, in the session already or not (it leaves it when it finishes):
    /// true once it is shared. `files`: the chosen ones (None: all), in `folder`. One with a
    /// file gone or changed isn't started, since it would fetch that again with nobody asking:
    /// it leaves the session, its folder as it was, and this says false.
    pub async fn share(
        &self,
        torrent: &[u8],
        folder: &Path,
        files: Option<Vec<usize>>,
    ) -> Result<bool, TorrentError> {
        let (bytes, at, chosen) = (torrent.to_vec(), folder.to_owned(), files.clone());
        // Looked at before the session has it: adding it creates the files that are missing.
        let there = tokio::task::spawn_blocking(move || all_there(&bytes, &at, chosen.as_deref()))
            .await
            .map_err(engine)??;
        let hash = librqbit::torrent_from_bytes(torrent)
            .map_err(|_| TorrentError::NotATorrent)?
            .info_hash
            .as_string();
        if !there {
            if self.has(&hash) {
                self.remove(&hash, false).await?;
            }
            return Ok(false);
        }
        if !self.has(&hash) {
            self.add(torrent, folder, files, Vec::new(), true).await?;
        }
        if let Some(h) = self.session.get(id(&hash)?) {
            h.wait_until_initialized().await.map_err(engine)?;
        }
        self.refresh(&hash);
        let s = self.stats(&hash)?;
        if s.done < s.total {
            self.remove(&hash, false).await?;
            return Ok(false);
        }
        self.resume(&hash).await?;
        Ok(true)
    }
}

/// Whether every chosen file (None: all) is in `folder`, as long as the torrent says.
pub(crate) fn all_there(
    torrent: &[u8],
    folder: &Path,
    files: Option<&[usize]>,
) -> Result<bool, TorrentError> {
    Ok(files_from_bytes(torrent)?
        .iter()
        .enumerate()
        .filter(|(i, f)| !f.padding && files.is_none_or(|c| c.contains(i)))
        .all(|(_, f)| {
            std::fs::metadata(folder.join(&f.path)).is_ok_and(|m| m.is_file() && m.len() == f.size)
        }))
}

/// Whether a saved torrent was whole (`map`: the pieces it had, one bit each) and its files have
/// gone since: deleted, moved, or on a drive that isn't there now.
pub(crate) fn lost(torrent: &[u8], folder: &Path, files: Option<&[usize]>, map: &[u8]) -> bool {
    let Some(had) = kept::Had::of(torrent, map.to_vec()) else {
        return false;
    };
    let whole = had
        .files
        .iter()
        .zip(had.bytes())
        .enumerate()
        .filter(|(i, (f, _))| !f.padding && files.is_none_or(|c| c.contains(i)))
        .all(|(_, (f, bytes))| bytes == f.size);
    whole && !all_there(torrent, folder, files).unwrap_or(true)
}
