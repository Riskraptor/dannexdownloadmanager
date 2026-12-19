//! The keys that show or hide DDM from any other program (View → DDM tray icon → Key that shows
//! or hides DDM...): which may be taken, how they are saved, told and heard. The system's own
//! part is in `win32/hotkey.rs` and `unix/hotkey.rs`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use egui::Key;

#[cfg(unix)]
use crate::unix::Hotkey as System;
#[cfg(windows)]
use crate::win32::Hotkey as System;

/// Keys held together with one more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// macOS's Command. (Windows keeps its own key for itself.)
    pub cmd: bool,
    pub key: Key,
}

/// The modifier keys' names, as they are saved.
const NAMES: [&str; 4] = ["Ctrl", "Alt", "Shift", "Cmd"];

/// Whether `key` is where it is on every keyboard and can be asked of every system.
fn known(key: Key) -> bool {
    letter(key).is_some()
        || digit(key).is_some()
        || function(key).is_some()
        || matches!(
            key,
            Key::Space
                | Key::Insert
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
        )
}

/// `A` to `Z`, as the capital's ASCII code.
pub fn letter(key: Key) -> Option<u8> {
    one(key).filter(u8::is_ascii_uppercase)
}

/// `0` to `9`, as ASCII.
pub fn digit(key: Key) -> Option<u8> {
    one(key).filter(u8::is_ascii_digit)
}

fn one(key: Key) -> Option<u8> {
    match key.name().as_bytes() {
        [b] => Some(*b),
        _ => None,
    }
}

/// The number of `F1` to `F24`.
pub fn function(key: Key) -> Option<u8> {
    let n = key.name().strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&n).then_some(n)
}

impl Keys {
    fn held(self) -> [bool; 4] {
        [self.ctrl, self.alt, self.shift, self.cmd]
    }

    /// Whether every other program can do without them: two keys held with a letter, or one with a
    /// function key. Ctrl+S taken everywhere would be missed in all of them, and Alt+F4 closes
    /// windows.
    pub fn allowed(self) -> bool {
        let held = self.held().iter().filter(|h| **h).count();
        let more_than_shift = self.ctrl || self.alt || self.cmd;
        let closes = self.alt && self.key == Key::F4;
        known(self.key) && more_than_shift && !closes && (held >= 2 || function(self.key).is_some())
    }

    /// As the settings keep them ("Ctrl+Alt+D"), allowed ones only.
    pub fn parse(saved: &str) -> Option<Keys> {
        let mut held = [false; 4];
        let mut parts = saved.split('+').map(str::trim);
        let key = Key::from_name(parts.next_back()?)?;
        for part in parts {
            held[NAMES.iter().position(|n| *n == part)?] = true;
        }
        let [ctrl, alt, shift, cmd] = held;
        let keys = Keys {
            ctrl,
            alt,
            shift,
            cmd,
            key,
        };
        keys.allowed().then_some(keys)
    }

    pub fn saved(self) -> String {
        self.joined(NAMES)
    }

    /// As a person reads them, in the interface language.
    pub fn told(self) -> String {
        self.joined(shown_names())
    }

    fn joined(self, names: [&str; 4]) -> String {
        let mut all = held_names(self.held(), names);
        all.push(self.key.name());
        all.join("+")
    }

    /// What was pressed in a window that asks for them: a key with the ones held, allowed or not.
    pub fn pressed(events: &[egui::Event]) -> Option<Keys> {
        events.iter().rev().find_map(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } if known(*key) && (m.ctrl || m.alt || m.mac_cmd || function(*key).is_some()) => {
                Some(Keys {
                    ctrl: m.ctrl,
                    alt: m.alt,
                    shift: m.shift,
                    cmd: m.mac_cmd,
                    key: *key,
                })
            }
            _ => None,
        })
    }
}

fn shown_names() -> [&'static str; 4] {
    use crate::i18n::t;
    let mac = cfg!(target_os = "macos");
    [
        t("Ctrl"),
        if mac { "Option" } else { t("Alt") },
        t("Shift"),
        "Cmd",
    ]
}

fn held_names(held: [bool; 4], names: [&str; 4]) -> Vec<&str> {
    let all = held.into_iter().zip(names);
    all.filter_map(|(on, name)| on.then_some(name)).collect()
}

/// The modifier keys down now, as the start of what is being pressed ("Ctrl+Alt+").
pub fn begun(m: egui::Modifiers) -> Option<String> {
    let names = held_names([m.ctrl, m.alt, m.shift, m.mac_cmd], shown_names());
    (!names.is_empty()).then(|| names.join("+") + "+")
}

/// What became of asking the system for the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Asking,
    Yes,
    /// Another program has them.
    Taken,
    /// No program hears keys pressed in another one here (Wayland).
    Never,
}

const ALL: [Heard; 4] = [Heard::Asking, Heard::Yes, Heard::Taken, Heard::Never];

/// Between the system's side, often a thread of its own, and the app.
#[derive(Clone)]
pub struct Line {
    state: Arc<AtomicU8>,
    pressed: Arc<AtomicBool>,
    ctx: egui::Context,
}

impl Line {
    pub fn new(ctx: &egui::Context) -> Line {
        Line {
            state: Arc::new(AtomicU8::new(0)),
            pressed: Arc::default(),
            ctx: ctx.clone(),
        }
    }

    /// The system answered.
    pub fn answer(&self, heard: Heard) {
        let at = ALL.iter().position(|h| *h == heard).unwrap_or(0);
        self.state.store(at as u8, Ordering::SeqCst);
        self.ctx.request_repaint();
    }

    pub fn heard(&self) -> Heard {
        ALL[self.state.load(Ordering::SeqCst) as usize % ALL.len()]
    }

    /// They were pressed, somewhere.
    pub fn press(&self) {
        self.pressed.store(true, Ordering::SeqCst);
        self.ctx.request_repaint();
    }

    /// Pressed since the last time this was asked.
    pub fn pressed(&self) -> bool {
        self.pressed.swap(false, Ordering::SeqCst)
    }
}

/// The keys while DDM listens for them; let go with it.
pub struct Listening {
    pub keys: Keys,
    line: Line,
    _system: Option<System>,
}

impl Listening {
    pub fn to(keys: Keys, ctx: &egui::Context) -> Listening {
        let line = Line::new(ctx);
        // A test copy takes no keys from the computer it runs on.
        let system = if crate::offscreen() {
            line.answer(Heard::Yes);
            None
        } else {
            System::new(keys, line.clone())
        };
        Listening {
            keys,
            line,
            _system: system,
        }
    }

    pub fn heard(&self) -> Heard {
        self.line.heard()
    }

    /// Pressed since the last time this was asked.
    pub fn pressed(&self) -> bool {
        self.line.pressed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the settings keep comes back the same; keys other programs need are never taken, from
    /// a settings file either.
    #[test]
    fn the_keys_are_kept_and_weighed() {
        for saved in [
            "Ctrl+Alt+D",
            "Ctrl+Shift+F9",
            "Alt+F10",
            "Ctrl+Alt+Shift+Space",
            "Shift+Cmd+M",
            "Ctrl+Alt+7",
            "Ctrl+Alt+Up",
        ] {
            let keys = Keys::parse(saved).unwrap_or_else(|| panic!("{saved}"));
            assert_eq!(keys.saved(), saved);
        }
        for no in [
            "",
            "D",
            "F9",
            "Shift+F9",
            "Shift+A",
            "Ctrl+S",
            "Alt+Space",
            "Alt+F4",
            "Ctrl+Alt+F4",
            "Ctrl+Alt+",
            "Ctrl+Alt+Enter",
            "Win+Alt+D",
            "Ctrl+Alt+D+E",
        ] {
            assert_eq!(Keys::parse(no), None, "{no}");
        }
    }

    /// The window that asks hears the key with those held, and passes over typing, Escape and the
    /// modifier keys alone.
    #[test]
    fn a_window_hears_what_is_pressed() {
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let (none, ctrl) = (egui::Modifiers::NONE, egui::Modifiers::CTRL);
        assert_eq!(Keys::pressed(&[key(Key::D, none)]), None);
        assert_eq!(Keys::pressed(&[key(Key::Escape, none)]), None);
        assert_eq!(Keys::pressed(&[key(Key::Enter, ctrl)]), None);
        let one = Keys::pressed(&[key(Key::D, ctrl)]).unwrap();
        assert_eq!(one.saved(), "Ctrl+D");
        assert!(!one.allowed(), "said to be too few, not passed over");
        let two = key(Key::D, ctrl | egui::Modifiers::ALT);
        assert!(Keys::pressed(&[two]).unwrap().allowed());
        assert_eq!(begun(none), None);
        assert_eq!(begun(ctrl | egui::Modifiers::SHIFT).unwrap(), "Ctrl+Shift+");
    }

    #[test]
    fn the_systems_answer_comes_over() {
        let line = Line::new(&egui::Context::default());
        assert_eq!(line.heard(), Heard::Asking);
        for heard in ALL {
            line.clone().answer(heard);
            assert_eq!(line.heard(), heard);
        }
    }
}
