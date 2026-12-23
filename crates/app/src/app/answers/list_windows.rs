//! The list's windows, answered: the queue new downloads go in, the categories (added, changed,
//! deleted), the confirmations before a download starts over, a queue is deleted or downloads
//! leave the list, a download's Properties and its expected checksum, Find.

use super::*;

impl App {
    /// Which queue the downloads just added go in (Cancel: none).
    pub(super) fn queue_pick_answer(&mut self, ctx: &egui::Context) {
        if let Some((_, d)) = &mut self.queue_pick {
            match d.show(ctx) {
                Outcome::Open => {}
                // Cancel: the downloads stay in the list as they are, in no queue.
                Outcome::Closed => self.queue_pick = None,
                Outcome::Done((q, start)) => {
                    if let Some((ids, _)) = self.queue_pick.take()
                        && q < self.queues.len()
                    {
                        for &id in &ids {
                            let Some(item) = self.items.iter().find(|i| i.id == id) else {
                                continue;
                            };
                            // Finished while it was asked about: nothing left to wait for.
                            if item.status == Status::Complete {
                                continue;
                            }
                            // One that started behind Download File Info waits for the queue.
                            if item.live.is_some() && !start {
                                self.stop(id);
                            }
                            if !self.queues[q].items.contains(&id) {
                                self.queues[q].items.push(id);
                            }
                        }
                        if start {
                            self.start_queue_for(q, &ids);
                        }
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// A category added or changed, and the confirmation before one is deleted.
    pub(super) fn category_answers(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.category_dlg {
            match d.show(ctx, &crate::categories::names()) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.category_dlg = None;
                    self.category_for_file_info = None;
                }
                Outcome::Done(e) => {
                    self.category_dlg = None;
                    let made = crate::categories::apply(&mut self.settings, e, &self.downloads);
                    // Made with Download File Info's "+": that download goes in it.
                    if let Some(slot) = self.category_for_file_info.take()
                        && let Some(fi) = self.file_infos.iter_mut().find(|f| f.slot == slot)
                    {
                        fi.set_category(made);
                    }
                    self.dirty = true;
                }
            }
        }
        if let Some(d) = &mut self.confirm_category_delete {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_category_delete = None,
                Outcome::Done(remove) => {
                    let cat = d.category;
                    self.confirm_category_delete = None;
                    // Off the list first (not their files); the running ones can't go, so they
                    // move to General with the rest.
                    if remove {
                        let ids: Vec<u64> = self
                            .items
                            .iter()
                            .filter(|i| i.category == cat && i.live.is_none())
                            .map(|i| i.id)
                            .collect();
                        self.remove_downloads(&ids, false);
                    }
                    crate::categories::delete(&mut self.settings, cat, &mut self.items);
                    let gone = Some(cat);
                    if matches!(self.view, View::Cat(c) if Some(c) == gone)
                        || matches!(self.view, View::Unfinished(c) | View::Finished(c) if c == gone)
                    {
                        self.view = View::All;
                    }
                    self.dirty = true;
                }
            }
        }
    }

    /// The confirmations before a download starts over and before a queue is deleted.
    pub(super) fn confirm_answers(&mut self, ctx: &egui::Context) {
        if let Some((id, d)) = &mut self.confirm_redownload {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_redownload = None,
                Outcome::Done(()) => {
                    let id = *id;
                    self.confirm_redownload = None;
                    self.redownload(id);
                }
            }
        }
        if let Some((ids, d)) = &mut self.confirm_missing {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_missing = None,
                Outcome::Done(()) => {
                    let ids = std::mem::take(ids);
                    self.confirm_missing = None;
                    self.remove_missing(ids);
                }
            }
        }
        if let Some((q, d)) = &mut self.confirm_queue_delete {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_queue_delete = None,
                Outcome::Done(()) => {
                    let q = *q;
                    self.confirm_queue_delete = None;
                    self.delete_queue(q);
                }
            }
        }
    }

    /// The confirmation before downloads leave the list (their files too, when asked).
    pub(super) fn confirm_delete_answer(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.confirm_delete {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_delete = None,
                Outcome::Done((files, dont_show)) => {
                    let ids = std::mem::take(&mut d.ids);
                    let fates = d.fates(files);
                    self.confirm_delete = None;
                    self.remove_downloads_as(&ids, fates);
                    if dont_show {
                        self.settings.confirm_delete = false;
                    }
                    self.dirty = true;
                }
            }
        }
    }

    /// The downloads' Properties windows (a torrent's Files asked from one) and their
    /// expected checksums.
    pub(super) fn download_answers(&mut self, ctx: &egui::Context) {
        let mut changes = Vec::new();
        let mut files_requested = Vec::new();
        let items = &self.items;
        let icons = &mut self.icons;
        self.properties.retain_mut(|pr| {
            let Some(item) = items.iter().find(|i| i.id == pr.id) else {
                return false;
            };
            match pr.show(ctx, icons, item) {
                Outcome::Open => {
                    if pr.take_files_requested() {
                        files_requested.push(pr.id);
                    }
                    true
                }
                Outcome::Closed => false,
                Outcome::Done(c) => {
                    changes.push(c);
                    false
                }
            }
        });
        for c in changes {
            self.apply_properties(c);
        }
        for id in files_requested {
            self.open_torrent_files(id);
        }
        let mut hashes = Vec::new();
        self.checksums.retain_mut(|c| match c.show(ctx) {
            Outcome::Open => true,
            Outcome::Closed => false,
            Outcome::Done(h) => {
                hashes.push((c.id, h));
                false
            }
        });
        for (id, h) in hashes {
            if let Some(item) = self.item(id) {
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: the user gave the checksum the file must have
                    crate::i18n::t("Expected checksum set ({algorithm})"),
                    &[("algorithm", h.algo.name())],
                ));
                item.checksum = Some(h);
                self.dirty = true;
            }
        }
    }

    /// Find: the next download that matches.
    pub(super) fn find_answer(&mut self, ctx: &egui::Context) {
        if let Some(f) = &mut self.find {
            match f.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.find = None,
                Outcome::Done(()) => {
                    let q = f.query.clone();
                    self.find = None;
                    self.find_next(&q);
                    self.last_find = Some(q);
                }
            }
        }
    }
}
