//! Some of a ZIP's files, ticked in Download File Info's Preview: their download added and
//! started (`zippick` fetches them).

use super::*;
use crate::zippick::{Ask, Run, ZipPick};

/// The folder the files picked out of the archive `archive` go into: of its name, beside where
/// it would have gone.
pub(super) fn folder_for(archive: &std::path::Path) -> PathBuf {
    match archive.file_stem() {
        Some(name) => archive.with_file_name(name),
        None => archive.to_path_buf(),
    }
}

impl App {
    /// Download File Info closed with "Download ticked files": a download of them.
    pub(super) fn add_zip_pick(&mut self, fi: &FileInfo, pick: ZipPick) {
        if let Some((cat, dir)) = fi.remembered() {
            self.settings
                .keep_category_dir(cat, std::path::Path::new(&dir), &self.downloads);
        }
        let id = self.push_item(
            fi.url.clone(),
            folder_for(&fi.dest()),
            fi.category,
            fi.description.clone(),
            Some(pick.packed()),
            fi.login.clone(),
            fi.context.clone(),
            came_by(fi),
        );
        if let Some(item) = self.item(id) {
            item.zip = Some(pick);
            // Read in parts from its own server, as its list was: not through an account.
            item.direct = true;
            item.number_at_start = true;
        }
        self.selection.set(id);
        self.start(id, true);
        self.dirty = true;
    }

    /// Start (or go on with) download `id`, some of a ZIP's files: those not there yet.
    pub(super) fn start_zip(
        &mut self,
        id: u64,
        show: bool,
        url: url::Url,
        headers: HeaderMap,
        opts: Options,
    ) {
        self.clearing.remove(&id);
        let (rt, ctx) = (self.rt.clone(), self.ui_ctx.clone());
        let Some(item) = self.item(id) else { return };
        let Some(pick) = item.zip.clone() else { return };
        item.note(if item.downloaded > 0 {
            // i18n: event log entry, past tense: the download resumed (just now)
            crate::i18n::t("Resumed")
        } else {
            // i18n: event log entry, past tense: the download started (just now)
            crate::i18n::t("Started")
        });
        let run = Run::start(
            rt,
            Ask {
                url,
                headers,
                opts,
                pick,
                folder: item.dest.clone(),
                fresh: item.number_at_start,
                making: Box::new(move |parent| note_made(id, Some(parent))),
            },
            ctx,
        );
        item.live = Some(Live::new(model::Job::Zip(run), item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        self.dirty = true;
        if show {
            self.open_started_progress(id);
        }
    }
}
