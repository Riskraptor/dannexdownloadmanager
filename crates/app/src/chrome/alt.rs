//! Alt alone (pressed and let go, no other key in between) opens the menu bar, as in Windows.

/// The Alt key as it was at the last look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AltKey {
    down: bool,
    /// Nothing else was pressed since it went down.
    alone: bool,
}

/// What a frame's events say of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AltSeen {
    /// It went down: the keyboard is in use (access letters show).
    pub pressed: bool,
    /// It was let go with nothing else pressed.
    pub alone: bool,
}

impl AltKey {
    /// The events of one frame, in their order: a press and its release may come in one, and so
    /// may an Alt+Tab, where the system lets go of Alt for the window as the window loses the
    /// focus and keeps the Tab to itself: that isn't Alt alone. `focused`: whether the window has
    /// the focus at the frame's end.
    pub fn look(&mut self, events: &[egui::Event], focused: bool) -> AltSeen {
        use egui::{Event, Key};
        let mut seen = AltSeen::default();
        for e in events {
            match e {
                Event::ModifiersChanged(m) => {
                    let with_others = m.ctrl || m.shift || m.command || m.mac_cmd;
                    if m.alt {
                        if !self.down {
                            self.down = true;
                            self.alone = true;
                            seen.pressed = true;
                        }
                        self.alone &= !with_others;
                    } else {
                        seen.alone |= self.down && self.alone;
                        *self = AltKey::default();
                    }
                }
                // Its own key is no other key.
                Event::Key {
                    key: Key::AltLeft | Key::AltRight,
                    ..
                } => {}
                Event::Key { pressed: true, .. } | Event::PointerButton { pressed: true, .. } => {
                    self.alone = false;
                }
                // Away, and back with Alt still held from the switch.
                Event::WindowFocused(_) => {
                    *self = AltKey::default();
                    seen.alone = false;
                }
                _ => {}
            }
        }
        seen.alone &= focused;
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    fn alt(down: bool) -> Event {
        Event::ModifiersChanged(if down {
            Modifiers::ALT
        } else {
            Modifiers::NONE
        })
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn opens(frames: &[&[Event]], focused: bool) -> bool {
        let mut at = AltKey::default();
        frames.iter().any(|f| at.look(f, focused).alone)
    }

    /// The system sends Alt as a key too: it counted as another key, and Alt alone never opened
    /// the menu bar.
    #[test]
    fn alt_alone_opens_the_menu_bar() {
        let own = key(Key::AltLeft, Modifiers::ALT);
        assert!(opens(&[&[alt(true), own.clone()], &[alt(false)]], true));
        assert!(opens(
            &[&[own.clone(), alt(true)], &[], &[alt(false)]],
            true
        ));
        // Both in one frame, on a busy computer.
        assert!(opens(&[&[alt(true), own, alt(false)]], true));
    }

    #[test]
    fn alt_with_another_key_is_that_key_s() {
        let d = key(Key::D, Modifiers::ALT);
        assert!(!opens(&[&[alt(true)], &[d], &[alt(false)]], true));
        let ctrl_alt = Modifiers::ALT | Modifiers::CTRL;
        assert!(!opens(
            &[
                &[alt(true)],
                &[Event::ModifiersChanged(ctrl_alt)],
                &[alt(false)]
            ],
            true
        ));
    }

    /// Alt+Tab: the window sees Alt go down, and come up as the focus goes; never the Tab.
    #[test]
    fn switching_windows_is_not_alt_alone() {
        let left = Event::WindowFocused(false);
        let back = Event::WindowFocused(true);
        assert!(!opens(&[&[alt(true)], &[alt(false), left.clone()]], true));
        assert!(!opens(&[&[alt(true), alt(false), left.clone()]], false));
        // The focus already gone as the release is seen.
        assert!(!opens(&[&[alt(true)], &[alt(false)]], false));
        // Back with the switch's Alt still held.
        assert!(!opens(
            &[&[alt(true)], &[left], &[back, alt(false)], &[alt(false)]],
            true
        ));
    }
}
