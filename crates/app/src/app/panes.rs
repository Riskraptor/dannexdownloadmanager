//! Which part of the main window has the keys: the list, the Categories pane or the toolbar.

use super::*;
use crate::chrome::{Keyed, Pane};

impl App {
    /// The keys that go from pane to pane (Tab, or F6 as in Explorer; Escape leaves the
    /// toolbar), and the toolbar's own, looked at before it is drawn. `buttons`: whether each is
    /// enabled, whether it has an arrow.
    pub(super) fn pane_keys(&mut self, ctx: &egui::Context, buttons: &[(bool, bool)]) -> Keyed {
        let menu = self.popup.is_some() || self.open_menu.is_some();
        let had = self.desk.toolbar.has();
        let keyed = self.desk.toolbar.look(ctx, buttons, menu);
        if had && !self.desk.toolbar.has() {
            // Clicked elsewhere, or nothing left to press: the list has them, as at first.
            self.list.set_keys(!self.tree_keys);
        }
        let at = if self.desk.toolbar.has() {
            Pane::Toolbar
        } else if self.tree_keys && self.show_categories {
            Pane::Tree
        } else {
            Pane::List
        };
        let free = !menu && (at == Pane::Toolbar || ctx.memory(|m| m.focused().is_none()));
        if !free {
            return keyed;
        }
        let (back, on, out) = ctx.input_mut(|i| {
            let mut key = |m, k| i.consume_key(m, k);
            (
                key(egui::Modifiers::SHIFT, egui::Key::Tab)
                    || key(egui::Modifiers::SHIFT, egui::Key::F6),
                key(egui::Modifiers::NONE, egui::Key::Tab)
                    || key(egui::Modifiers::NONE, egui::Key::F6),
                at == Pane::Toolbar && key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let to = if out {
            Pane::List
        } else if back || on {
            at.next(back, self.show_categories)
        } else {
            return keyed;
        };
        crate::chrome::show_cues(ctx);
        self.tree_keys = to == Pane::Tree;
        self.list.set_keys(to == Pane::List);
        if to == Pane::Toolbar {
            self.desk.toolbar.take();
            return self.desk.toolbar.look(ctx, buttons, false);
        }
        self.desk.toolbar.leave(ctx);
        Keyed::default()
    }
}
