//! `Layout`: the part of the column state saved with the download list, and layouts saved by
//! older versions read back (the columns added since, the defaults for a list never changed).

use super::*;

/// The part of the column state that is saved with the download list.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub order: Vec<usize>,
    /// Lists (not fixed arrays), so layouts saved before a column was added still load.
    pub widths: Vec<f32>,
    pub visible: Vec<bool>,
    pub sort: Option<(usize, bool)>,
    /// Which columns follow the view ([`ListState::auto`]); empty in a layout saved before.
    #[serde(default)]
    pub auto: Vec<bool>,
}

impl ListState {
    pub fn layout(&self) -> Layout {
        Layout {
            order: self.order.clone(),
            widths: self.widths.to_vec(),
            visible: self.visible.to_vec(),
            sort: self.sort,
            auto: self.auto.to_vec(),
        }
    }

    /// Restore a saved layout. One saved before "Added" existed gets it after Last Try Date,
    /// one saved before "Source" gets it first, one saved before the torrent's columns gets them
    /// after Transfer rate, in this order: Upload speed, Peers, Share ratio, and one saved before
    /// State, Length, Average speed and Saved to gets each where the default order has it. A layout
    /// that doesn't name every column exactly once is ignored.
    pub fn apply(&mut self, mut l: Layout) {
        // Never changed by the person (every column shown, at its first width, in its first
        // order: the defaults of the version that saved it): today's defaults, IDM's calm set.
        let untouched = untouched(&l);
        if !l.order.contains(&SOURCE) {
            l.order.insert(0, SOURCE);
        }
        if !l.order.contains(&ADDED) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 6)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, ADDED);
        }
        if !l.order.contains(&PEERS) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 5)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, PEERS);
        }
        if !l.order.contains(&RATIO) {
            let at = l
                .order
                .iter()
                .position(|c| *c == PEERS)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, RATIO);
        }
        // Last, and so before the two already there: a layout from before #357's second half
        // keeps Transfer rate, then Upload speed, Peers, Share ratio.
        if !l.order.contains(&UPLOAD) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 5)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, UPLOAD);
        }
        for (new, after) in [
            (STATE, SOURCE),
            (LENGTH, 2),
            (AVERAGE, RATIO),
            (SAVED_TO, ADDED),
        ] {
            if !l.order.contains(&new) {
                let at = l.order.iter().position(|c| *c == after);
                l.order.insert(at.map_or(l.order.len(), |p| p + 1), new);
            }
        }
        let mut seen = l.order.clone();
        seen.sort_unstable();
        if seen != (0..COLS).collect::<Vec<_>>() {
            return;
        }
        self.order = l.order;
        for (c, default) in DEFAULT_WIDTHS.iter().enumerate() {
            self.widths[c] = l
                .widths
                .get(c)
                .copied()
                .unwrap_or(*default)
                .max(min_width(c));
            // A column the layout didn't know yet comes as today's default has it.
            self.visible[c] = l.visible.get(c).copied().unwrap_or(DEFAULT_VISIBLE[c]);
            self.auto[c] = l
                .auto
                .get(c)
                .copied()
                .unwrap_or(c >= l.visible.len() && DEFAULT_AUTO[c]);
        }
        self.visible[0] = true;
        if untouched {
            self.visible = DEFAULT_VISIBLE;
            self.auto = DEFAULT_AUTO;
        }
        // Never sorted by a column the person hid (a layout saved before hiding cleared it);
        // Arrange files' own orders have no column to hide.
        self.sort = l.sort.filter(|(c, _)| match *c < COLS {
            true => self.visible[*c] || self.auto[*c],
            false => sort_slot(*c),
        });
    }
}

/// Whether a saved layout is as the version that saved it first had it (the person never
/// changed a column): every column shown, each at its first width (Added's was 125 before it
/// was 145), in the first order. A layout from before the columns followed the view; a later
/// one says so itself ([`Layout::auto`]).
fn untouched(l: &Layout) -> bool {
    let first: Vec<usize> = DEFAULT_ORDER
        .iter()
        .copied()
        .filter(|c| l.order.contains(c))
        .collect();
    l.auto.is_empty()
        && l.order == first
        && l.visible.iter().take(l.order.len()).all(|v| *v)
        && l.order.iter().all(|&c| {
            let w = l.widths.get(c).copied().unwrap_or(DEFAULT_WIDTHS[c]);
            w == DEFAULT_WIDTHS[c] || (c == ADDED && w == 125.0)
        })
}
