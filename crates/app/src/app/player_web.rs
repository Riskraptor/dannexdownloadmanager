//! Play while downloading for an ordinary download: its video or sound file, served to the Dannex
//! Player by DDM's loopback server from its part file as it fills (`player::web`).

use super::*;
use std::sync::Arc;

use player::web::{Now, Served, WebFile};

impl App {
    /// Download `id` in the Dannex Player, from where it was left. False while its server hasn't
    /// answered yet (it is waited for, `player_tick`).
    pub(super) fn play_web(&mut self, id: u64) -> bool {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return true;
        };
        let (label, status) = (item.file_name.clone(), item.status);
        let Some(model::Job::File(dl)) = item.live.as_ref().map(|l| &l.dl) else {
            // Done while it was waited for: from the disk. One that failed says why itself.
            if status == Status::Complete {
                self.play_picked(id, None);
            }
            return matches!(status, Status::Complete | Status::Error);
        };
        let reading = dl.reading();
        let Some(dest) = reading.file() else {
            return false;
        };
        let nothing = if !player::playable(&dest) {
            Some(crate::i18n::t("Nothing to play in it."))
        } else if reading.size().is_none() {
            // i18n: message when Play while downloading can't work: the server doesn't say how big the file is
            Some(crate::i18n::t(
                "The site doesn't say how big this file is. It can be played once it is downloaded.",
            ))
        } else {
            None
        };
        if let Some(why) = nothing {
            self.notice = Some((crate::i18n::mark("Dannex Player"), why.to_owned()));
            return true;
        }
        let size = reading.size().unwrap_or(0);
        let file = WebFile::new(size, web_now(Some(item)));
        self.players.web.push((id, Arc::downgrade(&file)));
        // Its place is remembered by the finished file's, which plays on from there.
        let mut entry = player::file_entry(&dest);
        entry.from = player::From::Remote(0);
        let name = entry.name.clone();
        let mut entries = vec![entry];
        // Subtitles beside it (Find subtitles' too): the player only looks by itself for a
        // file on the disk.
        if let Some(folder) = dest.parent() {
            let files = [mdm_torrent::FileEntry {
                path: PathBuf::from(&name),
                size,
                padding: false,
            }];
            crate::subfind::add_saved(&mut entries, folder, &files);
        }
        let plan = player::Plan {
            item: id,
            label,
            start: 0,
            torrent: None,
            entries,
            remote: Some(player::Remote {
                files: Arc::new(Served(file)),
                names: vec![(name, false)],
            }),
            watch: None,
        };
        player::play(plan, &self.ui_ctx);
        true
    }

    /// The downloads being played, as they go now.
    pub(super) fn web_tick(&mut self) {
        if self.players.web.is_empty() {
            return;
        }
        let playing = std::mem::take(&mut self.players.web);
        self.players.web = playing
            .into_iter()
            .filter(|(id, file)| {
                let Some(file) = file.upgrade() else {
                    return false;
                };
                file.set(web_now(self.items.iter().find(|i| i.id == *id)));
                true
            })
            .collect();
    }
}

/// How the download of `item` goes, for the player of its file.
fn web_now(item: Option<&Item>) -> Now {
    let Some(item) = item else {
        return Now {
            gone: true,
            ..Now::default()
        };
    };
    Now {
        reading: match item.live.as_ref().map(|l| &l.dl) {
            Some(model::Job::File(dl)) => Some(dl.reading()),
            _ => None,
        },
        done: (item.status == Status::Complete).then(|| item.dest.clone()),
        gone: false,
        rate: item.rate(),
        why: (item.live.is_none() && item.status != Status::Complete).then(|| {
            // i18n: in the Dannex Player under the sign of a wait (a video played while it downloads): its download was stopped, so nothing more comes
            crate::i18n::t("The download is stopped").to_owned()
        }),
    }
}
