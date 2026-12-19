//! The pointer on the rows, as in Windows: a click picks (Ctrl and Shift as in Explorer), a
//! double-click opens, a right-click opens the context menu (Shift+F10 and the Menu key too,
//! under the focused row), a box dragged from blank space selects the rows it touches, and a row
//! dragged takes the selected ones along (app/row_drag.rs).

use super::*;

/// How far the pointer goes before a press on a row is a drag (a hand that shakes still clicks).
const DRAG_START: f32 = 6.0;

/// The keys held as the mouse button was pressed or let go in this frame (`events`), else those
/// held `now`: on a busy computer a quick Ctrl+click's Ctrl is up again by the end of the frame.
fn click_keys(events: &[egui::Event], now: egui::Modifiers) -> egui::Modifiers {
    let mut clicks = events.iter().filter_map(|e| match e {
        egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            modifiers,
            ..
        } => Some(*modifiers),
        _ => None,
    });
    clicks.next().unwrap_or(now)
}

impl Body {
    /// The row at English point `pos` (none on blank space: below the rows, right of the
    /// columns).
    fn row_at(&self, frame: &Frame, pos: Pos2) -> Option<usize> {
        if !self.rect.contains(pos) || pos.x > self.last_right {
            return None;
        }
        let idx = ((pos.y - self.top + self.shown_scroll) / frame.row_h).floor() as usize;
        (idx < frame.n).then_some(idx)
    }

    /// Clicks, double-clicks and right-clicks on the rows; `menu_key`: Shift+F10 or the Menu key
    /// was pressed (the focused row's menu).
    pub(super) fn clicks(
        &self,
        ui: &Ui,
        frame: &Frame,
        selected: &[bool],
        focus: Option<usize>,
        menu_key: bool,
        out: &mut ListResponse,
    ) {
        let Body {
            rect: body,
            top: body_top,
            shown_scroll,
            ..
        } = *self;
        let Frame { cl, row_h, .. } = *frame;
        let resp = &self.resp;
        let row_at = |pos: Pos2| self.row_at(frame, pos);
        let mods = ui.input(|i| click_keys(&i.events, i.modifiers));
        if let Some(on_screen) = resp.interact_pointer_pos()
            && let pos = english(on_screen)
            && body.contains(pos)
        {
            if resp.clicked() {
                // Windows: Ctrl+click puts a row in or out, Shift+click selects from the anchor,
                // Ctrl+Shift+click adds that range; a click on blank space clears (not with Ctrl).
                out.pick = match (row_at(pos), mods.command, mods.shift) {
                    (Some(i), false, false) => Some(Pick::Only(i)),
                    (Some(i), true, false) => Some(Pick::Toggle(i)),
                    (Some(to), ctrl, true) => Some(Pick::Range { to, add: ctrl }),
                    (None, false, _) => Some(Pick::Clear),
                    (None, true, _) => None,
                };
            }
            if resp.double_clicked() {
                out.double_clicked = row_at(pos);
            }
            if resp.secondary_clicked() {
                // A right-click inside the selection keeps it (the menu acts on all of it); outside,
                // the row alone is selected; on blank space the selection is cleared. The menu opens
                // at the pointer (IDM opens the blank-space one at the list's centre; user decision).
                let row = row_at(pos);
                out.pick = Some(match row {
                    Some(i) if selected.get(i).copied().unwrap_or(false) => Pick::Focus(i),
                    Some(i) => Pick::Only(i),
                    None => Pick::Clear,
                });
                out.context = Some((row, on_screen));
            }
        }
        // Shift+F10 / the Menu key: the focused row's menu, under it.
        if menu_key {
            let at = focus.map_or(body.left_top() + egui::vec2(20.0, 4.0), |f| {
                pos2(
                    cl + 20.0,
                    (body_top + (f as f32 + 1.0) * row_h - shown_scroll)
                        .clamp(body.top(), body.bottom()),
                )
            });
            // `at` is English; the menu opens at its screen point.
            out.context = Some((focus, pos2(winui::mx(at.x), at.y)));
        }
    }

    /// A row dragged: the selected rows go with it; one that isn't selected is picked first (Ctrl
    /// adds it), as a Win32 list view picks at the press.
    pub(super) fn drag(
        &self,
        ui: &Ui,
        st: &mut ListState,
        frame: &Frame,
        selected: &[bool],
        out: &mut ListResponse,
    ) {
        if self.resp.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin()).map(english)
            && let Some(row) = self.row_at(frame, origin)
        {
            st.row_press = Some(origin);
            if !selected.get(row).copied().unwrap_or(false) {
                let mods = ui.input(|i| click_keys(&i.events, i.modifiers));
                out.pick = Some(if mods.command {
                    Pick::Toggle(row)
                } else {
                    Pick::Only(row)
                });
            }
        }
        let Some(origin) = st.row_press else { return };
        if !ui.input(|i| i.pointer.primary_down()) {
            st.row_press = None;
        } else if frame
            .pointer
            .is_some_and(|at| at.distance(origin) >= DRAG_START)
        {
            st.row_press = None;
            out.drag_rows = true;
        }
    }

    /// A selection box, dragged from blank space (below the rows or right of the columns), as in
    /// Explorer: the rows it touches are selected, Ctrl adds them; dragging past the top or bottom
    /// scrolls.
    pub(super) fn marquee(
        &self,
        ui: &Ui,
        st: &mut ListState,
        frame: &Frame,
        out: &mut ListResponse,
    ) {
        let Body {
            rect: body,
            top: body_top,
            shown_scroll,
            max_scroll,
            last_right,
            ..
        } = *self;
        let Frame {
            cl,
            row_h,
            n,
            pointer,
            ..
        } = *frame;
        let resp = &self.resp;
        let row_at = |pos: Pos2| self.row_at(frame, pos);
        let mods = ui.input(|i| i.modifiers);
        if resp.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin()).map(english)
            && body.contains(origin)
            && row_at(origin).is_none()
        {
            st.marquee = Some((
                pos2(origin.x + st.hscroll, origin.y - body_top + shown_scroll),
                mods.command,
            ));
        }
        if let Some((start, add)) = st.marquee {
            if let Some(pp) = pointer {
                let dt = ui.input(|i| i.stable_dt).min(0.1);
                let step = 30.0 * row_h * dt;
                if pp.y < body.top() {
                    st.scroll = (st.scroll - step).max(0.0);
                    ui.ctx().request_repaint();
                } else if pp.y > body.bottom() {
                    st.scroll = (st.scroll + step).min(max_scroll);
                    ui.ctx().request_repaint();
                }
                let now = pos2(pp.x + st.hscroll, pp.y - body_top + st.scroll);
                let (y0, y1) = (start.y.min(now.y), start.y.max(now.y));
                let (x0, x1) = (start.x.min(now.x), start.x.max(now.x));
                let touches_columns = x0 <= last_right + st.hscroll && x1 >= cl + st.hscroll;
                let picked: Vec<usize> = if touches_columns {
                    let first = (y0.max(0.0) / row_h).floor() as usize;
                    let last = (y1.max(0.0) / row_h).floor() as usize;
                    (first..=last.min(n.saturating_sub(1)))
                        .filter(|i| *i < n)
                        .collect()
                } else {
                    Vec::new()
                };
                out.pick = Some(Pick::Rows { rows: picked, add });
                let screen = Rect::from_min_max(
                    pos2(x0 - st.hscroll, y0 + body_top - st.scroll),
                    pos2(x1 - st.hscroll, y1 + body_top - st.scroll),
                );
                // The rows' painter: the list's, clipped to the rows' area.
                let bp = &self.painter;
                let screen = winui::rect(screen);
                bp.rect_filled(screen, 0.0, crate::theme::colors().marquee);
                bp.rect_stroke(
                    screen,
                    0.0,
                    egui::Stroke::new(1.0, crate::theme::colors().marquee_border),
                    egui::StrokeKind::Inside,
                );
            }
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                st.marquee = None;
                out.pick = Some(Pick::BoxDone);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_ctrl_click_is_one_though_ctrl_is_up_again() {
        let button = |pressed, modifiers| egui::Event::PointerButton {
            pos: Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        let (ctrl, none) = (egui::Modifiers::COMMAND, egui::Modifiers::NONE);
        let events = [button(true, ctrl), button(false, none)];
        assert_eq!(click_keys(&events, none), ctrl);
        assert_eq!(click_keys(&events[1..], ctrl), none);
        assert_eq!(click_keys(&[], ctrl), ctrl);
    }
}
