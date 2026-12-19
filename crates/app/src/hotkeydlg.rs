//! View → DDM tray icon → Key that shows or hides DDM...: a box that takes the keys as they are
//! pressed, asked of the system at once, so that ones another program has are told before OK.

use crate::dialogs::{Outcome, grow_extra, grow_px, window};
use crate::hotkey::{self, Heard, Keys, Listening};
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r};

pub const ID: &str = "show-key";
const W: f32 = 380.0;

/// The window while it is open.
pub struct ShowKey {
    keys: Option<Keys>,
    /// The keys while the system is asked for them.
    trial: Option<Listening>,
    /// What was pressed last can't be taken from every other program.
    refused: bool,
}

/// What the line under the box says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    /// Which keys can be pressed, and whether ones that can't just were.
    Help(bool),
    Asking,
    Free,
    Taken,
    Never,
}

fn said(keys: bool, refused: bool, heard: Option<Heard>) -> Said {
    match heard {
        _ if refused => Said::Help(true),
        // Where no key is heard that is said before one is pressed (`never`).
        Some(Heard::Never) => Said::Never,
        _ if !keys => Said::Help(false),
        Some(Heard::Yes) => Said::Free,
        Some(Heard::Taken) => Said::Taken,
        Some(Heard::Asking) | None => Said::Asking,
    }
}

impl Said {
    /// Whether the keys can be had.
    fn good(self) -> bool {
        matches!(self, Said::Help(_) | Said::Free | Said::Asking)
    }

    fn text(self) -> &'static str {
        match self {
            // i18n: Key that shows or hides DDM: which keys the box takes; Ctrl, Alt, Shift: as the keyboard shows them
            Said::Help(_) => crate::i18n::t(
                "Hold two of Ctrl, Alt and Shift and press a letter or a digit, or hold one of them and press F1 to F24.",
            ),
            Said::Asking => "",
            // i18n: Key that shows or hides DDM: the keys pressed can be had
            Said::Free => crate::i18n::t("No other program uses these keys."),
            Said::Taken => {
                // i18n: Key that shows or hides DDM: the keys pressed can't be had
                crate::i18n::t("Another program uses these keys already: choose others.")
            }
            // i18n: Key that shows or hides DDM, on Linux with Wayland: why it can't be done, and what can be done instead; "dannexdownloadmanager" is the program's name, left as is
            Said::Never => crate::i18n::t(
                "This desktop lets no program hear keys pressed in another one. In its own keyboard settings you can give a key to the command dannexdownloadmanager, which shows DDM.",
            ),
        }
    }
}

impl ShowKey {
    pub fn new(keys: Option<Keys>, ctx: &egui::Context) -> ShowKey {
        ShowKey {
            keys,
            trial: keys.map(|k| Listening::to(k, ctx)),
            refused: false,
        }
    }

    fn set(&mut self, keys: Option<Keys>, ctx: &egui::Context) {
        self.refused = keys.is_some_and(|k| !k.allowed());
        self.keys = keys.filter(|k| k.allowed());
        // The ones before are let go first.
        self.trial = None;
        self.trial = self.keys.map(|k| Listening::to(k, ctx));
    }

    /// `Done` with the keys on OK (none: off).
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<Keys>> {
        let extra = grow_extra(ctx, ID);
        window(
            ctx,
            ID,
            // i18n: window title (View → DDM tray icon): the keys that show or hide DDM's window while any other program is in use
            "Key that shows or hides DDM",
            [W, 158.0 + extra],
            false,
            LIGHT_BG(),
            |ui, o| self.draw(ui, o, extra),
        )
    }

    fn draw(&mut self, ui: &mut egui::Ui, o: egui::Pos2, extra: f32) -> Outcome<Option<Keys>> {
        let p = ui.painter().clone();
        // i18n: Key that shows or hides DDM: over the box that takes the keys pressed
        let intro = crate::i18n::t(
            "Press the keys that show or hide Dannex Download Manager while you use any program:",
        );
        let right = o.x + W - 14.0;
        let ink = LIGHT_TEXT();
        let above = winui::paragraph(&p, o.x + 14.0, o.y + 22.0, intro, ink, right, 14.0);
        let top = 22.0 + 14.0 * above as f32;
        // i18n: button: no key (the shortcut is off)
        let none = crate::i18n::mark("None");
        let none_w = winui::button_width(&p, none, 73.0);
        let box_w = W - 28.0 - none_w - 8.0;
        self.keys_box(ui, &p, o, (top, box_w));
        let at = r(o, W - 14.0 - none_w, top + 1.0, none_w, 21.0);
        if winui::button_light(ui, at, none, ButtonKind::Normal, false).clicked() {
            self.set(None, ui.ctx());
        }
        let heard = self.trial.as_ref().map(Listening::heard);
        let said = said(self.keys.is_some(), self.refused, heard);
        let ink = match said {
            Said::Taken | Said::Help(true) => winui::ERROR(),
            Said::Free => winui::SUCCESS(),
            _ => winui::MUTED(),
        };
        let line = top + 23.0 + 18.0;
        let under = winui::paragraph(&p, o.x + 14.0, o.y + line, said.text(), ink, right, 14.0);
        if !said.text().is_empty() {
            let at = r(o, 14.0, line - 12.0, W - 28.0, 14.0 * under as f32);
            winui::readable(ui, at, "show-key-said", said.text());
        }
        grow_px(ui.ctx(), ID, (above + under) as f32 * 14.0 - 56.0);
        let good = said.good();
        let kind = if good {
            ButtonKind::Default
        } else {
            ButtonKind::Disabled
        };
        let buttons = winui::buttons_light_right(
            ui,
            o,
            W - 14.0,
            158.0 + extra - 34.0,
            &[("OK", kind), ("Cancel", ButtonKind::Normal)],
        );
        if buttons[1].clicked() || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if good && (buttons[0].clicked() || winui::enter_pressed(ui)) {
            Outcome::Done(self.keys)
        } else {
            Outcome::Open
        }
    }

    /// The box, `(y, w)` its top and width: what is pressed while it has the focus is what it
    /// holds.
    fn keys_box(&mut self, ui: &egui::Ui, p: &egui::Painter, o: egui::Pos2, (y, w): (f32, f32)) {
        let rc = r(o, 14.0, y, w, 23.0);
        let id = ui.scope_id().with("show-key-box");
        let resp = ui.interact(rc, id, egui::Sense::click());
        if resp.clicked() || ui.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        winui::keep_keys(ui, &resp, true, true, false);
        winui::edit_frame(p, rc, true);
        winui::edit_focus_line(ui, &resp, rc);
        let mut begun = None;
        if resp.has_focus() {
            let none = egui::Modifiers::NONE;
            let (pressed, cleared, held) = ui.input(|i| {
                let gone = [egui::Key::Backspace, egui::Key::Delete];
                let cleared = gone.iter().any(|k| i.key_pressed(*k)) && i.modifiers == none;
                (Keys::pressed(&i.events), cleared, i.modifiers)
            });
            if let Some(keys) = pressed {
                self.set(Some(keys), ui.ctx());
            } else if cleared {
                self.set(None, ui.ctx());
            }
            begun = hotkey::begun(held);
        }
        let shown = match (self.keys, begun) {
            (Some(keys), _) => crate::i18n::ltr(&keys.told()),
            (None, Some(begun)) => crate::i18n::ltr(&begun),
            (None, None) => crate::i18n::t("None").to_owned(),
        };
        let name = crate::i18n::t("Key that shows or hides DDM");
        winui::expose(
            &resp,
            egui::Role::Button,
            &format!("{name}: {shown}"),
            true,
            None,
        );
        let ink = if self.keys.is_some() {
            winui::TEXT()
        } else {
            winui::MUTED()
        };
        winui::text(p, o.x + 22.0, o.y + y + 15.0, &shown, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OK is there for no keys and for ones the system gave, or hasn't answered for yet; never for
    /// ones another program has.
    #[test]
    fn it_says_whether_the_keys_can_be_had() {
        assert_eq!(said(false, false, None), Said::Help(false));
        assert_eq!(said(false, true, None), Said::Help(true));
        assert_eq!(said(true, false, Some(Heard::Yes)), Said::Free);
        assert_eq!(said(true, false, Some(Heard::Asking)), Said::Asking);
        assert_eq!(said(true, false, Some(Heard::Taken)), Said::Taken);
        assert_eq!(said(true, false, Some(Heard::Never)), Said::Never);
        assert!(!Said::Taken.good() && !Said::Never.good());
        assert!(Said::Free.good() && Said::Help(false).good());
    }
}
