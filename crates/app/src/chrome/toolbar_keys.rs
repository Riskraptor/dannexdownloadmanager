//! The toolbar from the keyboard: Tab brings the keys to it, the arrows go along it, Enter and
//! Space press the button they are on, Down opens the menu of a split one.

use egui::{EventFilter, Id, Key, Modifiers};

/// A part of the toolbar that can be pressed: button `button`, or (`arrow`) the arrow beside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub button: usize,
    pub arrow: bool,
}

impl Part {
    /// Its widget's.
    pub(super) fn id(self) -> Id {
        Id::unique((if self.arrow { "tb-drop" } else { "tb" }, self.button))
    }
}

/// The parts the keys go to, in order, of `buttons` (whether each is enabled, whether it has an
/// arrow): a greyed button is passed over, its arrow isn't (its menu lists every queue).
fn parts(buttons: &[(bool, bool)]) -> Vec<Part> {
    let mut parts = Vec::new();
    for (button, (enabled, arrow)) in buttons.iter().enumerate() {
        if *enabled {
            parts.push(Part {
                button,
                arrow: false,
            });
        }
        if *arrow {
            parts.push(Part {
                button,
                arrow: true,
            });
        }
    }
    parts
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Go {
    Stay,
    Back,
    On,
    First,
    Last,
}

/// Where the keys are after `go` from `at`; a part that can't be pressed any more gives them to
/// the next one that can. None: there is none.
fn step(parts: &[Part], at: Part, go: Go) -> Option<Part> {
    let order = |p: &Part| (p.button, p.arrow);
    let here = parts
        .iter()
        .position(|p| order(p) >= order(&at))
        .unwrap_or(parts.len().saturating_sub(1));
    let to = match go {
        Go::Stay => here,
        Go::Back => here.saturating_sub(1),
        Go::On => (here + 1).min(parts.len().saturating_sub(1)),
        Go::First => 0,
        Go::Last => parts.len().saturating_sub(1),
    };
    parts.get(to).copied()
}

/// What the toolbar is to show and do for the keys.
#[derive(Clone, Copy, Default)]
pub struct Keyed {
    /// The part they are on.
    pub part: Option<Part>,
    /// Down: the menu of the button they are on opens.
    pub(super) open: bool,
}

/// Where in the toolbar the keys are, while they are in it.
#[derive(Default)]
pub struct ToolbarKeys {
    at: Option<Part>,
    /// The part had the focus at the last frame: gone since, it went elsewhere (a click).
    given: bool,
}

impl ToolbarKeys {
    /// Whether the toolbar has the keys.
    pub fn has(&self) -> bool {
        self.at.is_some()
    }

    /// The toolbar gets the keys: where they were last, else on its first button.
    pub fn take(&mut self) {
        self.at.get_or_insert(Part {
            button: 0,
            arrow: false,
        });
        self.given = false;
    }

    /// The toolbar gives the keys back.
    pub fn leave(&mut self, ctx: &egui::Context) {
        if let Some(at) = self.at.take() {
            ctx.memory_mut(|m| m.surrender_focus(at.id()));
        }
        self.given = false;
    }

    /// Looked at before the toolbar is drawn: the keys pressed, taken from everything else.
    /// `buttons` as [`parts`] takes them; `menu`: one is open and has the keys meanwhile.
    pub fn look(&mut self, ctx: &egui::Context, buttons: &[(bool, bool)], menu: bool) -> Keyed {
        let Some(at) = self.at else {
            return Keyed::default();
        };
        if menu {
            // Enter in the menu pressed the button under it too.
            ctx.memory_mut(|m| m.surrender_focus(at.id()));
            self.given = false;
            return Keyed::default();
        }
        if self.given && ctx.memory(|m| m.focused()) != Some(at.id()) {
            self.at = None;
            return Keyed::default();
        }
        let (back, on) = if crate::winui::rtl() {
            (Key::ArrowRight, Key::ArrowLeft)
        } else {
            (Key::ArrowLeft, Key::ArrowRight)
        };
        let (go, open) = ctx.input_mut(|i| {
            let mut key = |k| i.consume_key(Modifiers::NONE, k);
            let go = if key(back) {
                Go::Back
            } else if key(on) {
                Go::On
            } else if key(Key::Home) {
                Go::First
            } else if key(Key::End) {
                Go::Last
            } else {
                Go::Stay
            };
            (go, key(Key::ArrowDown))
        });
        self.at = step(&parts(buttons), at, go);
        let Some(to) = self.at else {
            ctx.memory_mut(|m| m.surrender_focus(at.id()));
            return Keyed::default();
        };
        ctx.memory_mut(|m| {
            m.request_focus(to.id());
            // Its own keys, not egui's way from control to control.
            m.set_focus_lock_filter(
                to.id(),
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
        self.given = true;
        Keyed {
            part: Some(to),
            open,
        }
    }
}

/// What of the main window has the keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    List,
    Tree,
    Toolbar,
}

impl Pane {
    /// Where Tab goes from here (`back`: Shift+Tab); `tree`: the Categories pane shows.
    pub fn next(self, back: bool, tree: bool) -> Pane {
        match (self, back) {
            (Pane::List, false) | (Pane::Toolbar, true) if tree => Pane::Tree,
            (Pane::List, _) | (Pane::Tree, false) => Pane::Toolbar,
            (Pane::Tree, true) | (Pane::Toolbar, _) => Pane::List,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(button: usize, arrow: bool) -> Part {
        Part { button, arrow }
    }

    /// Add URL, Resume (greyed), Start queue (greyed, with its arrow), Options.
    fn bar() -> Vec<Part> {
        parts(&[(true, false), (false, false), (false, true), (true, false)])
    }

    #[test]
    fn the_arrows_go_along_what_can_be_pressed() {
        let bar = bar();
        assert_eq!(bar, [part(0, false), part(2, true), part(3, false)]);
        let first = part(0, false);
        assert_eq!(step(&bar, first, Go::Stay), Some(first));
        assert_eq!(step(&bar, first, Go::Back), Some(first));
        assert_eq!(step(&bar, first, Go::On), Some(part(2, true)));
        assert_eq!(step(&bar, part(2, true), Go::On), Some(part(3, false)));
        assert_eq!(step(&bar, part(3, false), Go::On), Some(part(3, false)));
        assert_eq!(step(&bar, part(3, false), Go::First), Some(first));
        assert_eq!(step(&bar, first, Go::Last), Some(part(3, false)));
        // Greyed meanwhile (the download it was for ended): the next one has the keys.
        assert_eq!(step(&bar, part(1, false), Go::Stay), Some(part(2, true)));
        assert_eq!(step(&bar, part(9, false), Go::Stay), Some(part(3, false)));
        assert_eq!(step(&[], first, Go::On), None);
    }

    #[test]
    fn tab_goes_round_the_panes_and_back() {
        for tree in [true, false] {
            let round = if tree { 3 } else { 2 };
            for back in [false, true] {
                let mut at = Pane::List;
                let mut seen = Vec::new();
                for _ in 0..round {
                    at = at.next(back, tree);
                    seen.push(at);
                }
                assert_eq!(at, Pane::List, "{seen:?}");
                assert_eq!(seen.contains(&Pane::Tree), tree);
                assert!(seen.contains(&Pane::Toolbar));
            }
        }
        // As before the toolbar was one of them: Tab from the list is the Categories pane.
        assert_eq!(Pane::List.next(false, true), Pane::Tree);
        assert_eq!(Pane::Tree.next(true, true), Pane::List);
    }
}
