//! The Help menu's windows and what the first start asks, answered: the language, the
//! browser extension, What's new once after an update, About, the updates (the one that
//! closed DDM to install, and Update now), Keyboard shortcuts, Tell a friend.

use super::*;

impl App {
    pub(super) fn help_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.lang_picker {
            let first = !self.settings.language_asked;
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Done(code) => {
                    // On the first start, keeping the preselected Windows language follows
                    // Windows from then on.
                    let code = code.filter(|c| !(first && *c == crate::i18n::system_code()));
                    self.lang_picker = None;
                    self.run(Cmd::Language(code), None, ctx);
                    crate::theme::interface_fonts(ctx);
                }
                Outcome::Closed => {
                    self.lang_picker = None;
                    crate::theme::interface_fonts(ctx);
                    // Cancelled on the first start: Windows' language, and don't ask again.
                    if first {
                        self.settings.language_asked = true;
                        self.dirty = true;
                    }
                }
            }
        }
        // The video helpers aren't offered: DDM gets them by itself (autohelpers.rs).
        if let Some(q) = &mut self.shown_existing
            && !matches!(q.show(ctx), Outcome::Open)
        {
            self.shown_existing = None;
        }
        // Once the language is settled: the browser extension, once per start until a browser
        // has it (extension.rs).
        if self.lang_picker.is_none() && self.settings.language_asked && !self.extension_weighed {
            self.extension_weighed = true;
            if crate::extension::worth_asking(&self.settings) {
                self.extension = Some(crate::extension::Extension::new());
            }
            crate::extension::look_at_start(ctx, self.settings.extension_browsers.clone());
        }
        // A browser installed since the last start, without the extension: offered once.
        if let Some(look) = crate::extension::looked_at_start() {
            if look.offer && self.extension.is_none() && crate::extension::may_ask(&self.settings) {
                self.extension = Some(crate::extension::Extension::new());
            }
            if look.names != self.settings.extension_browsers {
                self.settings.extension_browsers = look.names;
                self.dirty = true;
            }
        }
        if let Some(d) = &mut self.extension {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Done(()) => {
                    self.extension = None;
                    self.settings.extension_never_ask = true;
                    self.dirty = true;
                }
                Outcome::Closed => self.extension = None,
            }
        }
        // Then, once, what's new in this version (notes.rs): its first start after an update,
        // never a first start; not in off-screen test runs (`/show whats-new` there).
        if self.lang_picker.is_none()
            && self.extension.is_none()
            && self.extension_weighed
            && !self.whats_new_weighed
        {
            self.whats_new_weighed = true;
            if self.settings.notes_seen != crate::help::VERSION {
                let due = crate::notes::whats_new_due(
                    &self.settings.notes_seen,
                    crate::help::VERSION,
                    self.ran_before,
                );
                tracing::info!(
                    "what's new in {}: {} (last seen {:?})",
                    crate::help::VERSION,
                    if due { "due" } else { "not due" },
                    self.settings.notes_seen
                );
                // Every release's notes since the version last seen (releases skipped over too).
                let seen = std::mem::replace(
                    &mut self.settings.notes_seen,
                    crate::help::VERSION.to_owned(),
                );
                self.dirty = true;
                if due && !crate::offscreen() {
                    self.whats_new = crate::notes::WhatsNew::since(&seen);
                }
            }
        }
        if let Some(d) = &mut self.whats_new
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.whats_new = None;
        }
        self.weigh_phone_card();
        if let Some(d) = &mut self.about
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.about = None;
        }
        // Once, at the first frame: how an update that closed the last copy went (update.rs).
        // The downloads it paused continue; one that didn't install says so.
        if let Some(pending) = crate::update::take_pending_once() {
            tracing::info!("update: after the restart ({pending:?})");
            for id in &pending.resume {
                if self.item(*id).is_some_and(|i| i.can_start()) {
                    self.start(*id, false);
                }
            }
            if pending.outcome(&crate::update::running_version())
                == crate::update::AfterRestart::NotUpdated
                && self.updates.is_none()
            {
                self.updates = Some(crate::help::Updates::not_installed(&self.rt, ctx, &pending));
                self.raise_updates = true;
            }
        }
        let mut weekly = self.settings.update_check;
        let mut close_for_update = false;
        if let Some(d) = &mut self.updates {
            // The downloads running now: they pause for an update and continue after it.
            let running: Vec<u64> = self
                .items
                .iter()
                .filter(|i| i.live.is_some())
                .map(|i| i.id)
                .collect();
            match d.show(ctx, &self.rt, &mut weekly, &running) {
                Outcome::Open => {}
                // Update now: the new copy is going in place; DDM saves and closes for it,
                // within a bound whatever holds it.
                Outcome::Done(true) => {
                    self.updates = None;
                    close_for_update = true;
                }
                _ => self.updates = None,
            }
        }
        if close_for_update {
            crate::update::exit_watchdog();
            self.run(Cmd::Exit, None, ctx);
        }
        if weekly != self.settings.update_check {
            self.settings.update_check = weekly;
            self.dirty = true;
        }
        if let Some(d) = &mut self.shortcuts
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.shortcuts = None;
        }
        if let Some(d) = &mut self.tell_friend
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.tell_friend = None;
        }
    }
}
