//! Play while downloading for a torrent through a debrid service (#44): its files served to the
//! Dannex Player by DDM's loopback server, each read from the service's own link with ranges (the
//! player seeks anywhere at once), or from the disk as DDM downloads it when the link can't seek
//! (`mdm_debrid::torrents::RemoteTorrent::open`).

use super::*;

/// A torrent through the service, as DDM's server reads its files.
struct RemoteFiles(mdm_debrid::torrents::RemoteTorrent);

impl player::server::Files for RemoteFiles {
    fn open(
        &self,
        index: usize,
    ) -> player::server::futures_like::BoxFuture<std::io::Result<Box<dyn player::server::Stream>>>
    {
        let job = self.0.clone();
        Box::pin(async move {
            let reader = job.open(index).await?;
            Ok(Box::new(reader) as Box<dyn player::server::Stream>)
        })
    }
}

impl App {
    /// Stream torrent `id`, through its debrid account, into the player: every playable file in
    /// its order, starting where it was left (or at its first episode, its main file). False while
    /// the service doesn't have its files yet (it is waited for, `player_tick`).
    pub(super) fn play_remote(&mut self, id: u64, picked: Option<usize>) -> bool {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return true;
        };
        let (label, url, status) = (item.file_name.clone(), item.url.clone(), item.status);
        let one_file = mdm_torrent::media::playable(&item.dest);
        let folder = item.remote.as_ref().map(|r| r.folder.clone());
        let Some(model::Job::Remote(job)) = item.live.as_ref().map(|l| &l.dl) else {
            // Done while it was waited for: a single file plays from the disk.
            if status == Status::Complete {
                if one_file {
                    self.play_picked(id, picked, false);
                }
                return true;
            }
            return status == Status::Error;
        };
        let job = job.clone();
        let Some(listed) = job.play_files() else {
            return false;
        };
        let files: Vec<mdm_torrent::FileEntry> = listed
            .iter()
            .map(|f| mdm_torrent::FileEntry {
                path: PathBuf::from(&f.path),
                size: f.size,
                // Not named yet (the service names it once unlocked): never played.
                padding: f.path.is_empty(),
            })
            .collect();
        // Its place is remembered by its info hash, as the same torrent's from peers is.
        let hash = mdm_debrid::cache::info_hash(&url).unwrap_or_else(|| url.to_string());
        let mut entries = player::torrent_entries(&hash, &files, &player::From::Remote);
        // Subtitles Find subtitles saved beside its videos.
        if let Some(folder) = folder {
            crate::subfind::add_saved(&mut entries, &folder, &files);
        }
        if entries.is_empty() {
            self.notice = Some((
                crate::i18n::mark("Dannex Player"),
                crate::i18n::t("Nothing to play in it.").to_owned(),
            ));
            return true;
        }
        let memory = player::memory::folder()
            .map(|d| player::memory::Memory::load(&d))
            .unwrap_or_default();
        let start = player::pick_start(&entries, &files, None, picked, &memory);
        // Its link asked now (the player's first read finds it), and the log says how it plays.
        if let player::From::Remote(index) = entries[start].from {
            let (job, label) = (job.clone(), label.clone());
            self.rt.spawn(async move {
                match job.seeks(index).await {
                    Some(true) => tracing::info!(
                        torrent = %label,
                        "player: the service's link takes ranges: played from it, seeking anywhere"
                    ),
                    Some(false) => tracing::info!(
                        torrent = %label,
                        "player: the service's link can't seek: played from the disk as it comes"
                    ),
                    None => tracing::warn!(
                        torrent = %label,
                        "player: the service's link couldn't be had yet"
                    ),
                }
            });
        }
        let names = files
            .iter()
            .map(|f| {
                let name = f.path.file_name().map_or_else(
                    || f.path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                (name, f.padding)
            })
            .collect();
        let plan = player::Plan {
            item: id,
            label,
            start,
            torrent: None,
            entries,
            remote: Some(player::Remote {
                files: std::sync::Arc::new(RemoteFiles(job)),
                names,
            }),
            watch: false,
        };
        player::play(plan, &self.ui_ctx);
        true
    }
}
