//! Find subtitles... from the main window (`crate::subfind`): the list's right-click for a video,
//! and D in the Dannex Player (the player says which of its files plays).

use super::*;

impl App {
    /// Find subtitles... (the list's right-click): for the file a player plays of it (the player
    /// is asked which, as its D key does), else its video.
    pub(super) fn find_subtitles(&mut self, id: u64) {
        if player::find_subs_in(id) {
            return;
        }
        if let Some(ask) = self.subtitles_ask(id, None) {
            crate::subfind::open(ask, &self.rt, &self.ui_ctx, false);
        }
    }

    /// D in the player: subtitles for the file it plays (`from`), shown there once found.
    pub(super) fn find_subtitles_playing(&mut self, id: u64, from: player::From) {
        if let Some(ask) = self.subtitles_ask(id, Some(from)) {
            crate::subfind::open(ask, &self.rt, &self.ui_ctx, true);
        }
    }

    /// What download `id`'s video is: a file, or a torrent's (the session's, when it has it).
    fn subtitles_ask(&self, id: u64, playing: Option<player::From>) -> Option<crate::subfind::Ask> {
        let item = self.items.iter().find(|i| i.id == id)?;
        let video = match &item.torrent {
            Some(spec) => crate::subfind::Video::Torrent {
                hash: spec.hash.clone(),
                folder: spec.folder.clone(),
                chosen: spec.files.clone(),
                index: None,
                session: self
                    .torrent_host
                    .get()
                    .filter(|t| t.seen(&spec.hash).is_some()),
            },
            None => crate::subfind::Video::File(item.dest.clone()),
        };
        Some(crate::subfind::Ask {
            item: id,
            video,
            playing,
        })
    }
}
