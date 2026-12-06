//! A video shared from a phone (or a server's command line) with no title of its own: the phone's
//! app shared the address alone (Facebook's share sheet does), so it is added at once under the
//! address's id, and its real title is looked up beside it (`mdm_tools::post::look_title`: the
//! video's words, never an id); the download takes that name once it is known, renamed when it
//! completes (`Item::rename_on_complete`), at once when it already has.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError};

use super::*;

/// A title being looked up for the video downloads of `page` named `stem` for now.
pub(super) struct TitleWait {
    page: String,
    stem: String,
    answer: Receiver<Option<String>>,
}

impl App {
    /// Look the title of the video at `page` up beside the window; its downloads named `stem`
    /// (the address's id, for now) take it once known (`poll_video_titles`).
    pub(super) fn look_video_title(&mut self, page: &url::Url, stem: String) {
        let (tx, answer) = std::sync::mpsc::channel();
        let (url, wake) = (page.to_string(), self.ui_ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("ddm-video-title".into())
            .spawn(move || {
                let exe = mdm_tools::tools_dir()
                    .as_deref()
                    .and_then(mdm_tools::installed)
                    .map(|i| i.exe);
                let title = exe.and_then(|exe| {
                    mdm_tools::post::look_title(
                        &exe,
                        &url,
                        &Default::default(),
                        &AtomicBool::new(false),
                    )
                });
                // Not translated: a log line.
                tracing::info!("video {url}: its title looked up: {title:?}");
                let _ = tx.send(title);
                wake.request_repaint();
            });
        if let Err(e) = spawned {
            tracing::warn!("video: no thread to look its title up: {e}");
            return;
        }
        self.title_waits.push(TitleWait {
            page: page.to_string(),
            stem,
            answer,
        });
    }

    /// The titles looked up (`look_video_title`): each download of that video still named for
    /// now takes it.
    pub(super) fn poll_video_titles(&mut self) {
        if self.title_waits.is_empty() {
            return;
        }
        for w in std::mem::take(&mut self.title_waits) {
            match w.answer.try_recv() {
                Err(TryRecvError::Empty) => self.title_waits.push(w),
                Err(TryRecvError::Disconnected) | Ok(None) => {}
                Ok(Some(title)) => self.video_titled(&w, &title),
            }
        }
    }

    /// The downloads of `w.page` still named `w.stem` (with a number a taken name added) named
    /// `title`: renamed at once when complete, else when they complete.
    fn video_titled(&mut self, w: &TitleWait, title: &str) {
        let stem = mdm_engine::naming::sanitize(title);
        let ids: Vec<(u64, bool)> = self
            .items
            .iter()
            .filter(|i| i.url.as_str() == w.page && i.video.is_some())
            .filter(|i| {
                i.dest
                    .file_stem()
                    .map(|s| s.to_string_lossy())
                    .is_some_and(|s| s.starts_with(&w.stem))
            })
            .map(|i| (i.id, i.status == Status::Complete))
            .collect();
        for (id, complete) in ids {
            if complete {
                self.start_deferred_rename(id, stem.clone());
            } else if let Some(item) = self.item(id) {
                item.rename_on_complete = Some(stem.clone());
                self.dirty = true;
            }
        }
    }
}
