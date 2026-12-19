//! Options and the windows that set how downloads run and how the list looks, answered: Choose
//! columns, Customize toolbar, Options (and the windows it asks for), the Scheduler, Statistics
//! and the Speed Limiter's settings.

use super::*;

impl App {
    /// View's windows: Choose columns and Customize toolbar.
    pub(super) fn view_answers(&mut self, ctx: &egui::Context) {
        // View → Choose columns: its columns into the list on OK, saved with its layout
        // (the frame sees the layout change, as after a header drag).
        if let Some(d) = &mut self.columns_dlg {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.columns_dlg = None,
                Outcome::Done(cols) => {
                    self.columns_dlg = None;
                    cols.apply(&mut self.list);
                    ctx.request_repaint();
                }
            }
        }
        if let Some(d) = &mut self.toolbar_dlg {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.toolbar_dlg = None,
                Outcome::Done(buttons) => {
                    self.toolbar_dlg = None;
                    self.settings.toolbar_buttons = buttons;
                    self.dirty = true;
                }
            }
        }
    }

    /// Options: its changes applied on OK, undone on Cancel.
    pub(super) fn options_answer(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.options {
            let outcome = d.show(ctx, &self.downloads);
            // General → Test browser integration → Add to your browser...: the extension's
            // window, the one each start offers until its "Don't ask again".
            // Save to → Convert and send... (crate::after).
            if std::mem::take(&mut d.convert_send) && self.after.window.is_none() {
                self.after.window =
                    Some(crate::after::window::RulesWindow::new(&self.settings.after));
            }
            if std::mem::take(&mut d.offer_extension) {
                match &self.extension {
                    Some(_) => dialogs::raise(ctx, dialogs::dialog_viewport("extension")),
                    None => self.extension = Some(crate::extension::Extension::new()),
                }
            }
            match outcome {
                Outcome::Open => {}
                Outcome::Closed => {
                    // Cancel: categories the dialog added, changed or restored are undone, and
                    // the remote control listens as before Pair a device... moved it.
                    self.settings.publish_categories();
                    if let Some(r) = &self.remote {
                        crate::remote::listen(r, crate::remote::config(&self.settings));
                    }
                    self.options = None;
                }
                Outcome::Done(new) => {
                    let new = Settings::merge_changes(&self.settings, &d.from, &new);
                    if let Some(on) = d.player_wanted {
                        player::set_wanted(on);
                    }
                    self.options = None;
                    self.apply_options(new);
                }
            }
        }
    }

    /// The Scheduler's actions, Statistics, and the Speed Limiter's settings.
    pub(super) fn tool_answers(&mut self, ctx: &egui::Context) {
        if let Some(mut s) = self.scheduler.take() {
            let mut actions = Vec::new();
            let open = s.show(
                ctx,
                &mut self.icons,
                &self.items,
                &self.queues,
                self.wake.error.as_deref(),
                &mut actions,
            );
            for a in actions {
                self.scheduler_action(a);
            }
            if open {
                self.scheduler = Some(s);
            }
        }
        let mut on = self.settings.desk.statistics;
        crate::statsdlg::run(ctx, &mut self.statistics, &mut self.stats, &mut on);
        if on != self.settings.desk.statistics {
            self.settings.desk.statistics = on;
            self.dirty = true;
        }
        if let Some(d) = &mut self.speed_settings {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.speed_settings = None,
                Outcome::Done(c) => {
                    self.settings.speed_limit_kb = c.kb;
                    self.settings.limiter_on_startup = c.on_startup;
                    self.settings.global_limit_on = c.global_on;
                    self.settings.global_limit_kb = c.global_kb;
                    self.settings.global_only_active = c.only_active;
                    self.settings.network.leave_room = c.leave_room;
                    self.speed_settings = None;
                    self.apply_speed_limit();
                    self.dirty = true;
                }
            }
        }
    }
}
