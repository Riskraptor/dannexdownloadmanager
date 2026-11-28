//! The deferred rename's state: Download status' Rename box (drawn in status.rs) set from the
//! download, saved by Confirm, Enter or 3 idle seconds, and reported to the app once.

use super::*;

impl Progress {
    /// Synchronise the Rename box from `item.rename_on_complete` on first display and whenever
    /// `item` changes while idle.
    pub fn sync_rename_from_item(&mut self, item: &Item) {
        let idle = self.rename_edited_at.is_none() && self.pending_rename.is_none();
        if !self.rename_init || (idle && self.rename_saved != item.rename_on_complete) {
            self.rename_init = true;
            self.rename_saved = item.rename_on_complete.clone();
            self.rename_text = item.rename_on_complete.clone().unwrap_or_default();
            self.rename_show_saved = self.rename_saved.is_some();
        }
    }

    pub(super) fn commit_rename(&mut self, norm: Option<String>) {
        self.rename_saved = norm.clone();
        self.rename_edited_at = None;
        self.rename_show_saved = norm.is_some();
        self.pending_rename = Some(norm);
    }

    pub(super) fn on_rename_text_changed(&mut self, now: std::time::Instant) {
        match crate::deferred_rename::validate_name(&self.rename_text) {
            Ok(norm) => {
                if norm == self.rename_saved {
                    self.rename_edited_at = None;
                    self.rename_show_saved = self.rename_saved.is_some();
                } else {
                    self.rename_show_saved = false;
                    self.rename_edited_at = Some(now);
                }
            }
            Err(_) => {
                self.rename_show_saved = false;
                self.rename_edited_at = None;
            }
        }
    }

    /// Check whether the 3-second idle auto-save timer has elapsed; returns the remaining wait if
    /// still counting down so the UI schedules a repaint.
    pub(super) fn poll_rename_autosave(
        &mut self,
        now: std::time::Instant,
    ) -> Option<std::time::Duration> {
        let edited_at = self.rename_edited_at?;
        let Ok(norm) = crate::deferred_rename::validate_name(&self.rename_text) else {
            self.rename_edited_at = None;
            return None;
        };
        if norm == self.rename_saved {
            self.rename_edited_at = None;
            self.rename_show_saved = self.rename_saved.is_some();
            return None;
        }
        let elapsed = now.saturating_duration_since(edited_at);
        if elapsed >= crate::deferred_rename::AUTOSAVE_DELAY {
            self.commit_rename(norm);
            None
        } else {
            Some(crate::deferred_rename::AUTOSAVE_DELAY - elapsed)
        }
    }

    /// Flush any rename that was already confirmed (Confirm, Enter, assistive input, or the
    /// 3-second idle auto-save); half-typed unconfirmed text is never applied.
    pub fn take_confirmed_rename(&mut self) -> Option<Option<String>> {
        self.pending_rename.take()
    }
}
