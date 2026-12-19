//! A drop-down's list: a popup whose rows line up with the box it drops from, in the box's font. A
//! menu's check column put its texts 33 px beside the box's own.

use super::*;

/// The box a list drops from and what its rows begin with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::chrome) struct DropList {
    /// The box: in its window's points where it is asked for, on the screen where it is drawn.
    pub on: Rect,
    /// Several of its rows are chosen at once: each has room for a tick before its text.
    pub ticks: bool,
}

/// Where a box's own text starts, in from its leading edge (`winui::combo_light`).
const LEAD: f32 = 5.0;
/// A tick's room before the text.
const TICK: f32 = 16.0;
/// The room after the longest text: a box's chevron has as much.
const TRAIL: f32 = 22.0;

/// The font of the boxes that have one.
pub(super) fn font() -> egui::FontId {
    winui::tahoma()
}

/// How wide a row's text is in it.
pub(super) fn width(p: &egui::Painter, label: &str) -> f32 {
    text_width_font(p, font(), label).ceil()
}

impl DropList {
    /// Where its rows' texts start, in from its leading edge.
    pub(super) fn text(self) -> f32 {
        LEAD + if self.ticks { TICK } else { 0.0 }
    }

    /// How large it is, its longest text `widest` and its rows `rows` high: as wide as its box at
    /// least.
    pub(super) fn size(self, widest: f32, rows: f32) -> egui::Vec2 {
        let width = (self.text() + widest + TRAIL).max(self.on.width());
        vec2(width.ceil(), rows + 6.0)
    }

    /// Where a list of `size` opens inside the work area `area` (none: not known): under its box,
    /// their leading edges in line, and back onto the screen where it is the wider; above the box
    /// when there is no room under it.
    pub(super) fn place(self, size: egui::Vec2, area: Option<Rect>, rtl: bool) -> Pos2 {
        let on = self.on;
        let x = if rtl { on.right() - size.x } else { on.left() };
        let Some(area) = area else {
            return pos2(x, on.bottom());
        };
        let y = if on.bottom() + size.y <= area.bottom() {
            on.bottom()
        } else if on.top() - size.y >= area.top() {
            on.top() - size.y
        } else {
            (area.bottom() - size.y).max(area.top())
        };
        pos2(x.min(area.right() - size.x).max(area.left()), y)
    }
}

/// Show the list of the box `on` (its window's points): [`popup`] for the rest. Call it every frame
/// while it is open. `ticks`: several rows may be chosen, each ticked.
pub fn popup_list<C: Clone>(
    ctx: &egui::Context,
    id: &str,
    on: Rect,
    ticks: bool,
    entries: &[MenuEntry<C>],
) -> PopupResult<C> {
    popup_on(
        ctx,
        MenuKind::List,
        id,
        on.left_bottom(),
        Some(DropList { on, ticks }),
        entries,
        &|_| None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Rect = Rect {
        min: pos2(120.0, 80.0),
        max: pos2(348.0, 101.0),
    };

    #[test]
    fn a_list_is_on_its_box_both_ways() {
        let list = DropList {
            on: BOX,
            ticks: false,
        };
        // Short texts: as wide as the box, and right under it.
        let size = list.size(60.0, 44.0);
        assert_eq!(size, vec2(228.0, 50.0));
        let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1032.0)));
        assert_eq!(list.place(size, screen, false), BOX.left_bottom());
        assert_eq!(list.place(size, screen, true), BOX.left_bottom());
        assert_eq!(list.place(size, None, true), BOX.left_bottom());
        // A longer text widens it past the box's trailing edge: the left one right to left.
        let wide = list.size(300.0, 44.0);
        assert_eq!(wide.x, 327.0);
        assert_eq!(list.place(wide, screen, false).x, BOX.left());
        assert_eq!(list.place(wide, screen, true).x, BOX.right() - 327.0);
        assert_eq!(list.place(wide, None, true).x, BOX.right() - 327.0);
        // Never off the screen for that.
        let narrow = Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 1032.0)));
        assert_eq!(list.place(wide, narrow, false).x, 73.0);
        let from = Some(Rect::from_min_size(pos2(100.0, 0.0), vec2(1820.0, 1032.0)));
        assert_eq!(list.place(wide, from, true).x, 100.0);
    }

    #[test]
    fn a_list_without_room_under_its_box_is_above_it() {
        let list = DropList {
            on: BOX.translate(vec2(0.0, 900.0)),
            ticks: false,
        };
        let screen = Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1032.0)));
        let size = list.size(60.0, 220.0);
        // Its bottom on the box's top: the box shows.
        assert_eq!(list.place(size, screen, false).y + size.y, list.on.top());
        // Room on neither side: whole on the screen.
        let tall = vec2(228.0, 1000.0);
        assert_eq!(list.place(tall, screen, false).y, 32.0);
    }

    /// Drawn: the rows' texts start where the box's does, the tick of a list of several before
    /// them, and the row under the pointer is the one lit.
    #[test]
    fn the_rows_start_where_the_box_s_text_does() {
        let [a, b] = ["a", "b"]; // not texts to translate (tools/i18n/extract.py)
        for (ticks, from) in [(false, 5.0), (true, 21.0)] {
            let entries: Vec<MenuEntry<u8>> = vec![
                MenuEntry::Item(a, 0, true, ticks),
                MenuEntry::Item(b, 1, true, false),
            ];
            let ctx = egui::Context::default();
            let id = "t-drop-list";
            // A window inside the test's is measured in its first pass and drawn from then on.
            let mut shapes = Vec::new();
            for pass in 1..4 {
                let raw = egui::RawInput {
                    time: Some(f64::from(pass)),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(raw, |ui| {
                    popup_list(ui.ctx(), id, BOX, ticks, &entries);
                });
                out.textures_delta.clear();
                shapes = out.shapes;
            }
            let origin = egui::Id::unique(("popup-sub", id)).with(("origin", 0usize));
            let o = ctx
                .data(|d| d.get_temp::<Pos2>(origin))
                .expect("the list is drawn");
            let mut starts = Vec::new();
            for s in &shapes {
                texts(&s.shape, &mut starts);
            }
            let starts: Vec<_> = starts
                .iter()
                .filter(|(t, _)| t == "a" || t == "b")
                .map(|(_, x)| (*x - o.x).round())
                .collect();
            assert_eq!(starts, [from, from], "ticks: {ticks}");
        }
        let entries: Vec<MenuEntry<u8>> = vec![MenuEntry::Item(a, 0, true, false)];
        let at = |x: f32, inset: f32| item_at(&entries, Pos2::ZERO, 228.0, inset, pos2(x, 10.0));
        assert_eq!(at(4.0, LIST_INSET), Some(0));
        assert_eq!(at(4.0, MENU_INSET), None);
    }

    fn texts(shape: &egui::Shape, found: &mut Vec<(String, f32)>) {
        match shape {
            egui::Shape::Text(t) => found.push((t.galley.text().to_owned(), t.pos.x)),
            egui::Shape::Vec(all) => all.iter().for_each(|s| texts(s, found)),
            _ => {}
        }
    }
}
