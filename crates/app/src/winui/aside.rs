//! What a text box leaves alone: the keys while a menu is open over it, and its selected text
//! under a right click.

use egui::text::CCursorRange;
use egui::text_edit::TextEditState;

use super::*;

fn menu_key(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique(("menu-open", ctx.viewport_id()))
}

/// A menu is open in this window (`chrome::popup` says so at every pass).
pub fn menu_is_open(ctx: &egui::Context) {
    let (key, pass) = (menu_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| d.insert_temp(key, pass));
}

/// The keys pressed and the text typed while a menu is open, taken from the box that still has
/// the focus under it: they choose in the menu (P for Paste was typed as a "p" too). Given back
/// with [`give_back`] once the box is drawn, for the menu to read.
pub(super) fn keys_for_menu(ui: &Ui) -> Vec<egui::Event> {
    let (key, pass) = (menu_key(ui.ctx()), ui.ctx().cumulative_pass_nr());
    let open = ui.data(|d| d.get_temp::<u64>(key));
    if open.is_none_or(|at| at + 1 < pass) {
        return Vec::new();
    }
    ui.input_mut(|i| {
        let (keys, others) = std::mem::take(&mut i.events).into_iter().partition(|e| {
            matches!(
                e,
                egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
            )
        });
        i.events = others;
        keys
    })
}

pub(super) fn give_back(ui: &Ui, keys: Vec<egui::Event>) {
    if !keys.is_empty() {
        ui.input_mut(|i| {
            i.events.splice(0..0, keys);
        });
    }
}

/// Before box `id` is drawn: the text selected in it as the right button goes down.
pub(super) fn note_selection(ui: &Ui, id: egui::Id) {
    if !ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) {
        return;
    }
    let selected = TextEditState::load(ui.ctx(), id)
        .and_then(|s| s.cursor.char_range())
        .filter(|r| !r.is_empty());
    ui.data_mut(|d| match selected {
        Some(r) => {
            d.insert_temp(id.with("selected"), r);
        }
        None => d.remove::<CCursorRange>(id.with("selected")),
    });
}

/// After it: a right click on the selected text leaves it selected, as everywhere in Windows, for
/// the menu's Copy and Cut (egui puts the caret under any button, and Copy had nothing to copy);
/// one beside it moves the caret there.
pub(super) fn keep_selection(ui: &Ui, id: egui::Id) {
    let key = id.with("selected");
    let Some(selected) = ui.data(|d| d.get_temp::<CCursorRange>(key)) else {
        return;
    };
    let (pressed, down) = ui.input(|i| {
        let button = egui::PointerButton::Secondary;
        (
            i.pointer.button_pressed(button),
            i.pointer.button_down(button),
        )
    });
    let Some(mut state) = TextEditState::load(ui.ctx(), id) else {
        return;
    };
    let caret = state.cursor.char_range().map(|r| r.primary.index);
    if pressed && !caret.is_some_and(|c| on(selected, c.0)) {
        ui.data_mut(|d| d.remove::<CCursorRange>(key));
        return;
    }
    state.cursor.set_char_range(Some(selected));
    state.store(ui.ctx(), id);
    if !down {
        ui.data_mut(|d| d.remove::<CCursorRange>(key));
    }
}

/// Whether the place `at` (before that character) is on the `selected` text.
fn on(selected: CCursorRange, at: usize) -> bool {
    let (a, b) = (selected.primary.index.0, selected.secondary.index.0);
    (a.min(b)..=a.max(b)).contains(&at)
}
