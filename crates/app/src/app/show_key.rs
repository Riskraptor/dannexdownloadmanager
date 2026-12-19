//! The keys that show or hide DDM from any program (`crate::hotkey`): listened for while the
//! settings have some, and chosen in View → DDM tray icon → Key that shows or hides DDM...

use super::*;
use crate::hotkey::{Keys, Listening};
use crate::hotkeydlg::ShowKey;

impl App {
    /// At every tick: heard, let go, or others asked for, as the settings say.
    pub(super) fn show_key_tick(&mut self, ctx: &egui::Context) {
        // While they are chosen, the window asks for the ones pressed in it.
        let wanted = (!self.headless && self.desk.show_key.is_none())
            .then(|| Keys::parse(&self.settings.desk.show_key))
            .flatten();
        let has = self.desk.listening.as_ref().map(|l| l.keys);
        if has != wanted {
            self.desk.listening = None;
            self.desk.listening = wanted.map(|keys| Listening::to(keys, ctx));
        }
        if self.desk.listening.as_ref().is_some_and(Listening::pressed) {
            // The focus is where it was: no click took it.
            self.toggle_window(ctx);
        }
    }

    pub(super) fn choose_show_key(&mut self, ctx: &egui::Context) {
        if self.desk.show_key.is_some() {
            dialogs::raise(ctx, dialogs::dialog_viewport(crate::hotkeydlg::ID));
            return;
        }
        self.desk.listening = None;
        let keys = Keys::parse(&self.settings.desk.show_key);
        self.desk.show_key = Some(ShowKey::new(keys, ctx));
    }

    /// Its window, while it is open.
    pub(super) fn show_key_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.desk.show_key else {
            return;
        };
        match dialog.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => self.desk.show_key = None,
            Outcome::Done(keys) => {
                self.desk.show_key = None;
                self.settings.desk.show_key = keys.map(Keys::saved).unwrap_or_default();
                self.dirty = true;
            }
        }
    }
}
