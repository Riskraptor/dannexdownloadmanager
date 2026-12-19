//! Several rows of a [`super::row_list_many`] chosen at once, as Explorer's lists have them: a
//! click one, Ctrl+click one more or one fewer, Shift+click all from the last one clicked (Shift
//! with the arrows too), Ctrl+A all; and the rows dragged to another place in the list.

use std::collections::BTreeSet;

/// Which rows are chosen, and where those being dragged would go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picks {
    chosen: BTreeSet<usize>,
    /// Where a Shift+click starts from.
    anchor: Option<usize>,
    pub(super) drag: Drag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Drag {
    #[default]
    None,
    /// The rows chosen go before this one (the rows' number: to the end).
    To(usize),
    /// Escape: nothing moves, until the button is let go.
    GivenUp,
}

impl Picks {
    pub fn has(&self, row: usize) -> bool {
        self.chosen.contains(&row)
    }

    /// The rows chosen, from the top.
    pub fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.chosen.iter().copied()
    }

    /// The caller's rows moved, came or went: these are the chosen ones now.
    pub fn set(&mut self, rows: impl IntoIterator<Item = usize>) {
        self.chosen = rows.into_iter().collect();
        self.anchor = self.anchor.filter(|a| self.chosen.contains(a));
    }

    pub fn all(&mut self, n: usize) {
        self.chosen = (0..n).collect();
    }

    /// Row `i` clicked, or come to with the keys from row `now`, with Ctrl or Shift held.
    pub(super) fn click(&mut self, i: usize, now: Option<usize>, ctrl: bool, shift: bool) {
        if shift {
            let from = self.anchor.or(now).unwrap_or(i);
            if !ctrl {
                self.chosen.clear();
            }
            self.chosen.extend(from.min(i)..=from.max(i));
            self.anchor = Some(from);
            return;
        }
        if !ctrl {
            self.chosen = BTreeSet::from([i]);
        } else if !self.chosen.remove(&i) {
            self.chosen.insert(i);
        }
        self.anchor = Some(i);
    }

    /// Where a drop now would put the rows chosen.
    pub(super) fn drop_at(&self) -> Option<usize> {
        match self.drag {
            Drag::To(gap) => Some(gap),
            Drag::None | Drag::GivenUp => None,
        }
    }
}

/// How far a list scrolls this frame while a row is dragged over its first or last row or past
/// them: `y` the pointer's, `top` and `bottom` the list's, in px.
pub(super) fn pull(y: f32, top: f32, bottom: f32, row_h: f32) -> f32 {
    let past = if y < top + row_h {
        y - (top + row_h)
    } else {
        (y - (bottom - row_h)).max(0.0)
    };
    (past * 0.25).clamp(-row_h * 0.6, row_h * 0.6)
}

/// `rows` with those at `chosen` together before row `gap`, in the order they had.
pub fn moved<T: Copy>(rows: &[T], chosen: &Picks, gap: usize) -> Vec<T> {
    let part = |from: usize, to: usize, taken: bool| {
        (from..to)
            .filter(move |k| chosen.has(*k) == taken)
            .map(|k| rows[k])
    };
    let gap = gap.min(rows.len());
    part(0, gap, false)
        .chain(part(0, rows.len(), true))
        .chain(part(gap, rows.len(), false))
        .collect()
}

/// `rows` with each of those at `chosen` one place up (or down), as far as there is one.
pub fn stepped<T: Copy>(rows: &[T], chosen: &Picks, up: bool) -> Vec<T> {
    let mut out = rows.to_vec();
    let mut at: Vec<bool> = (0..rows.len()).map(|k| chosen.has(k)).collect();
    let pairs: Vec<usize> = if up {
        (1..rows.len()).collect()
    } else {
        (1..rows.len()).rev().collect()
    };
    for k in pairs {
        // The pair's one to move has a place beside it that isn't chosen too.
        let moves = if up {
            at[k] && !at[k - 1]
        } else {
            at[k - 1] && !at[k]
        };
        if moves {
            out.swap(k - 1, k);
            at.swap(k - 1, k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(p: &Picks) -> Vec<usize> {
        p.rows().collect()
    }

    fn picks(rows: &[usize]) -> Picks {
        let mut p = Picks::default();
        p.set(rows.iter().copied());
        p
    }

    /// As Explorer: a click, Ctrl, Shift from the last click, Shift again from the same place,
    /// Ctrl and Shift together.
    #[test]
    fn clicks_choose_as_explorers() {
        let mut p = Picks::default();
        p.click(3, None, false, false);
        assert_eq!(chosen(&p), [3]);
        p.click(6, Some(3), false, true);
        assert_eq!(chosen(&p), [3, 4, 5, 6]);
        p.click(1, Some(6), false, true);
        assert_eq!(chosen(&p), [1, 2, 3], "from the first click still");
        p.click(8, Some(1), true, false);
        assert_eq!(chosen(&p), [1, 2, 3, 8]);
        p.click(2, Some(8), true, false);
        assert_eq!(chosen(&p), [1, 3, 8]);
        p.click(4, Some(2), true, true);
        assert_eq!(chosen(&p), [1, 2, 3, 4, 8]);
        p.click(0, Some(4), false, false);
        assert_eq!(chosen(&p), [0]);
    }

    #[test]
    fn shift_with_nothing_clicked_starts_at_the_row_with_the_keys() {
        let mut p = Picks::default();
        p.click(5, Some(3), false, true);
        assert_eq!(chosen(&p), [3, 4, 5]);
    }

    #[test]
    fn rows_dragged_go_together() {
        let rows = ['a', 'b', 'c', 'd', 'e'];
        let text = |p: &Picks, gap| moved(&rows, p, gap).into_iter().collect::<String>();
        assert_eq!(text(&picks(&[0, 3]), 2), "badce");
        assert_eq!(text(&picks(&[1]), 5), "acdeb");
        assert_eq!(text(&picks(&[4]), 0), "eabcd");
        // Onto themselves: nothing moves.
        assert_eq!(text(&picks(&[1, 2]), 1), "abcde");
        assert_eq!(text(&picks(&[1, 2]), 3), "abcde");
        assert_eq!(text(&picks(&[2]), 99), "abdec");
    }

    #[test]
    fn rows_step_together_and_stop_at_the_ends() {
        let rows = ['a', 'b', 'c', 'd', 'e'];
        let text = |p: &Picks, up| stepped(&rows, p, up).into_iter().collect::<String>();
        assert_eq!(text(&picks(&[2, 3]), true), "acdbe");
        assert_eq!(text(&picks(&[2, 3]), false), "abecd");
        assert_eq!(
            text(&picks(&[0, 2]), true),
            "acbde",
            "the first has no place above"
        );
        assert_eq!(text(&picks(&[3, 4]), false), "abcde");
        assert_eq!(text(&picks(&[]), true), "abcde");
    }

    #[test]
    fn a_row_dragged_to_the_edge_scrolls_the_list() {
        // A list from 100 to 300, rows of 20.
        assert_eq!(pull(200.0, 100.0, 300.0, 20.0), 0.0);
        assert!(pull(110.0, 100.0, 300.0, 20.0) < 0.0);
        assert!(pull(295.0, 100.0, 300.0, 20.0) > 0.0);
        assert_eq!(
            pull(900.0, 100.0, 300.0, 20.0),
            12.0,
            "never too fast to follow"
        );
    }
}
