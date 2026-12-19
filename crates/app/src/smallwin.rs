//! The small window of the running downloads: each one's name, bar, speed and time left, with a
//! button that pauses it, and nothing else of DDM. One window with two lives:
//!
//! - it *stays* (View → Small window): on top of other windows unless its pin is let go, where it
//!   was left at the next start, the main window hidden or not;
//! - it *comes and goes*: over the notification-area icon at a click on it (View → DDM tray icon →
//!   A click shows the running downloads), until the person clicks elsewhere. Its pin makes it
//!   stay.
//!
//! It is as high as what it lists. A download that stops stays in it a little, so that the one that
//! finished can be opened and the one that failed started again; one paused in it stays until it
//! goes on.
//!
//! A borderless window, as the drop target and the menus are (`chrome::popup_viewport`).

use std::time::{Duration, Instant};

use egui::{CursorIcon, Pos2, Rect, Vec2, ViewportCommand, ViewportId, pos2, vec2};

use crate::dialogs::places;
use crate::model::{self, Item};
use crate::winui::{self, r};

mod follow;
mod row;

use self::follow::{Follow, State};
use self::row::Row;

/// Its name among the windows' places (`dialogs::places`).
const PLACE: &str = "small";
/// Its width at first, and how narrow and wide it can be made.
const WIDTH: f32 = 320.0;
const WIDTHS: (f32, f32) = (260.0, 640.0);
/// Its parts' heights: the line with how many run and how fast, a download, a line of text
/// instead of downloads or under them, and the line with what can be done to all.
const HEAD: f32 = 31.0;
const ROW: f32 = 47.0;
const NOTE: f32 = 28.0;
const FOOT: f32 = 30.0;
/// The downloads listed at most: the others are counted.
const MOST: usize = 6;
/// Between it and the screen's edge, or the icon clicked.
const GAP: f32 = 8.0;
/// How often its figures are drawn while something runs.
const BEAT: Duration = Duration::from_millis(500);

/// Its window's title, never drawn: screen readers say it, and Windows finds the window by it.
fn title() -> &'static str {
    crate::i18n::t("Downloads in progress")
}

fn viewport() -> ViewportId {
    ViewportId::from_hash_of("small-window")
}

/// What the window asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Pause(u64),
    Resume(u64),
    /// Its progress window, or the file of one that is complete.
    Open(u64),
    PauseAll,
    ResumeAll,
    /// The main window.
    Main,
    /// It stays from now on (the pin of one that came at a click on the icon).
    Stay,
    /// On top of the other windows, or not (the pin of one that stays).
    OnTop(bool),
    Close,
}

/// The window while it is there.
pub struct Small {
    follow: Follow,
    /// It stays until it is closed; else it goes with the focus.
    stays: bool,
    on_top: bool,
    width: f32,
    /// The icon was clicked here (screen, points).
    click: Option<Pos2>,
    /// Where it is (screen, points), as its window says, and where DDM last put it: given to the
    /// window when that changes only, or dragging it would fight with it.
    at: Option<Pos2>,
    placed: Option<Pos2>,
    /// Its height as last drawn.
    height: f32,
    /// Drawn this often since it shows (0: not yet).
    passes: u8,
    focused: bool,
    /// Its edge is dragged: the width, the window's left and the pointer as that began.
    pulled: Option<(f32, f32, f32)>,
}

impl Small {
    /// One that stays.
    pub fn staying(on_top: bool) -> Small {
        let width = places::left(PLACE)
            .map(|p| p[2] as f32)
            .filter(|w| *w > 0.0)
            .unwrap_or(WIDTH);
        Small {
            follow: Follow::default(),
            stays: true,
            on_top,
            width: width.clamp(WIDTHS.0, WIDTHS.1),
            click: None,
            at: None,
            placed: None,
            height: 0.0,
            passes: 0,
            focused: false,
            pulled: None,
        }
    }

    /// One that goes with the focus, for a click on the icon at `click` (screen, points; none
    /// where the system didn't say).
    pub fn passing(click: Option<Pos2>) -> Small {
        Small {
            stays: false,
            click,
            width: WIDTH,
            ..Small::staying(true)
        }
    }

    pub fn stays(&self) -> bool {
        self.stays
    }

    /// In front of the other windows.
    pub fn raise(&self, ctx: &egui::Context) {
        crate::dialogs::raise(ctx, viewport());
    }

    /// Out of the way for now; shown again, it is where it was.
    pub fn away(&mut self) {
        self.placed = self.at.take().or(self.placed);
        self.passes = 0;
    }

    /// The interface size changed (`ratio`: the old zoom over the new): where it was on the
    /// screen, its place being in points.
    pub fn rescale(&mut self, ratio: f32) {
        if let Some(at) = self.at {
            let at = (at.to_vec2() * ratio).round().to_pos2();
            (self.at, self.placed) = (Some(at), Some(at));
        }
    }

    /// Draw it; `resumable`: something Pause all paused waits to go on. What was asked in it.
    pub fn show(&mut self, ctx: &egui::Context, items: &[Item], resumable: bool) -> Vec<Event> {
        let all = items
            .iter()
            .filter(|i| i.listed())
            .map(|i| (i.id, State::of(i)));
        let shown = self.follow.look(Instant::now(), all);
        let running = shown.iter().filter(|(_, s)| *s == State::Running).count();
        let rows: Vec<Row> = shown
            .iter()
            .take(MOST)
            .filter_map(|(id, s)| items.iter().find(|i| i.id == *id).map(|i| Row::of(i, *s)))
            .collect();
        let more = shown.len() - rows.len();
        let speed: f64 = items.iter().filter(|i| i.listed()).map(Item::rate).sum();

        let size = vec2(self.width, height(rows.len(), more));
        self.put(ctx, size);
        let name = title();
        let level = if self.on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        let mut builder = crate::chrome::popup_viewport(name)
            .with_window_level(level)
            .with_inner_size(size);
        if let Some(at) = self.placed {
            builder = builder.with_position(at);
        }
        let vid = viewport();
        let mut events = Vec::new();
        let mut styled = false;
        ctx.show_viewport_immediate(vid, builder, |ui, _| {
            styled = crate::chrome::style_popup(name, crate::chrome::PopupLook::Floating);
            let o = ui.max_rect().min;
            let _surface = winui::Surface::enter(o.x, o.x + size.x);
            let p = ui.painter().clone();
            p.rect_filled(Rect::from_min_size(o, size), 0.0, winui::BG());
            self.head(ui, &p, o, running, speed, &mut events);
            let mut y = HEAD;
            for row in &rows {
                row.draw(ui, &p, o, y, size.x, &mut events);
                y += ROW;
            }
            let note = if rows.is_empty() {
                // i18n: the small window of the running downloads, while there are none
                Some(crate::i18n::t("No downloads are running").to_owned())
            } else if more > 0 {
                Some(crate::i18n::tn(more as u64, "+{n} more", "+{n} more"))
            } else {
                None
            };
            if let Some(note) = note {
                let right = o.x + size.x - 12.0;
                let line = o.y + y + 18.0;
                winui::fit(
                    ui,
                    &p,
                    o.x + 12.0,
                    line,
                    &note,
                    winui::MUTED(),
                    right,
                    "note",
                );
                y += NOTE;
            }
            foot(ui, &p, o, (y, size.x), running > 0, resumable, &mut events);
            p.rect_stroke(
                Rect::from_min_size(o, size),
                0.0,
                egui::Stroke::new(1.0, winui::FIELD_EDGE()),
                egui::StrokeKind::Inside,
            );
            self.edge(ui, o, size);
            let gone = !self.stays && winui::escape_pressed(ui);
            if gone || crate::dialogs::close_requested(ui) {
                events.push(Event::Close);
            }
            if let Some(now) = ui.ctx().input(|i| i.viewport().outer_rect) {
                self.at = Some(now.min);
            }
        });
        self.shown(ctx, vid, name, styled);
        // Gone with the focus it had. An off-screen test copy's windows never have it.
        if !self.stays && !crate::offscreen() {
            match ctx.input_for(vid, |i| i.viewport().focused) {
                Some(true) => self.focused = true,
                Some(false) if self.focused => events.push(Event::Close),
                _ => {}
            }
        }
        for e in &events {
            match e {
                Event::Pause(id) => self.follow.paused_here(Some(*id)),
                Event::PauseAll => self.follow.paused_here(None),
                Event::Stay => self.stays = true,
                Event::OnTop(on) => self.on_top = *on,
                _ => {}
            }
        }
        if self.stays
            && !crate::offscreen()
            && let Some(at) = self.at
        {
            let per = places::per_point(ctx, vid);
            places::leave(PLACE, places::place_of(at, size, per));
        }
        // Its figures move while something runs (and the list's clock takes the ended ones away).
        if running > 0 {
            ctx.request_repaint_after(BEAT);
        }
        events
    }

    /// Decide where a window of `size` goes: at first by the click, where it was left or in the
    /// screen's corner; then only as its height changes.
    fn put(&mut self, ctx: &egui::Context, size: Vec2) {
        let grew = std::mem::replace(&mut self.height, size.y);
        if let Some(at) = self.at {
            if grew != size.y {
                let area = crate::scale::work_area(ctx, at);
                let next = resized(at, vec2(size.x, grew), size.y, area);
                if next != at {
                    (self.at, self.placed) = (Some(next), Some(next));
                }
            }
            return;
        }
        if self.placed.is_some() {
            return;
        }
        let main = ctx.input_for(ViewportId::ROOT, |i| i.viewport().outer_rect);
        let near = self
            .click
            .or_else(|| main.map(|m| m.center()))
            .unwrap_or_default();
        let area = crate::scale::work_area(ctx, near);
        let left = places::left(PLACE)
            .filter(|_| self.stays)
            .map(|p| places::opens_at(p, places::per_point(ctx, ViewportId::ROOT), 0))
            .filter(|at| places::on_a_screen(ctx, *at));
        self.placed = match (self.click, left) {
            (Some(click), _) => Some(over(click, size, area)),
            (None, Some(left)) => Some(match crate::scale::work_area(ctx, left) {
                Some(area) => crate::scale::keep_inside(left, size, area),
                None => left,
            }),
            (None, None) => area.or(main).map(|a| corner(size, a, winui::rtl())),
        }
        .map(|at| at.round());
    }

    /// After its pass: shown once it looks as it should, on Windows in the screen's own pixels (a
    /// point is not as long on every monitor).
    #[cfg_attr(not(windows), allow(unused_variables))]
    fn shown(&mut self, ctx: &egui::Context, vid: ViewportId, name: &str, styled: bool) {
        #[cfg(windows)]
        if !crate::offscreen() {
            if styled && let Some(at) = self.placed {
                let per = places::per_point(ctx, ViewportId::ROOT);
                let at = [(at.x * per).round() as i32, (at.y * per).round() as i32];
                crate::win32::place_window(name, at);
            }
            // Its size has followed the monitor's scale by now.
            if self.passes == 2 {
                crate::win32::keep_on_monitor(name);
            }
        }
        if styled {
            crate::chrome::show_popup(ctx, vid);
        }
        if self.passes == 0 && !self.stays {
            self.raise(ctx);
        }
        self.passes = self.passes.saturating_add(1);
    }

    /// The line at the top: how many run and how fast, the pin and the ×. The window is moved by
    /// it.
    fn head(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        o: Pos2,
        running: usize,
        speed: f64,
        events: &mut Vec<Event>,
    ) {
        let w = self.width;
        let bar = ui.interact(
            r(o, 0.0, 0.0, w - 60.0, HEAD),
            ui.scope_id().with("small-head"),
            winui::pointer_drag(),
        );
        if bar.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let said = if running == 0 {
            "DDM".to_owned()
        } else {
            crate::i18n::fmt(
                crate::i18n::t("{count}, {speed}"),
                &[
                    (
                        "count",
                        &crate::i18n::tn(running as u64, "{n} downloading", "{n} downloading"),
                    ),
                    ("speed", &model::rate_short(speed)),
                ],
            )
        };
        let bold = winui::tahoma_bold();
        let said = winui::ellipsize(p, &bold, &said, w - 12.0 - 64.0);
        winui::text_font(p, bold, o.x + 12.0, o.y + 20.0, &said, winui::TEXT());
        let (tip, pinned) = if self.stays {
            // i18n: the small window of the running downloads: the tooltip of its pin, in while the window stays over all others
            (crate::i18n::mark("Stay on top"), self.on_top)
        } else {
            // i18n: the small window of the running downloads that a click on the tray icon shows: the tooltip of its pin, which keeps it on the screen
            (crate::i18n::mark("Keep this window"), false)
        };
        let pin = r(o, w - 56.0, 4.0, 24.0, 23.0);
        let pressed = winui::flat_button(ui, pin, "small-pin", tip, Some(pinned));
        winui::pin_glyph(p, pin.center(), winui::TEXT(), pinned);
        if pressed.clicked() {
            events.push(if self.stays {
                Event::OnTop(!self.on_top)
            } else {
                Event::Stay
            });
        }
        let close = r(o, w - 30.0, 4.0, 24.0, 23.0);
        let pressed = winui::flat_button(ui, close, "small-close", "Close", None);
        winui::cross_glyph(p, close.center(), winui::TEXT());
        if pressed.clicked() {
            events.push(Event::Close);
        }
        winui::etched_h(p, o.x + 1.0, o.y + HEAD - 2.0, w - 2.0);
    }

    /// Its edge at the reading side's end, dragged: wider or narrower.
    fn edge(&mut self, ui: &egui::Ui, o: Pos2, size: Vec2) {
        let grip = ui.interact(
            r(o, size.x - 5.0, 0.0, 5.0, size.y),
            ui.scope_id().with("small-edge"),
            egui::Sense::DRAG,
        );
        if grip.hovered() || grip.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        // On the screen: the window moves under the pointer when its left edge is dragged.
        let pointer = ui.ctx().input(|i| {
            let win = i.viewport().inner_rect?;
            Some(win.min.x + i.pointer.interact_pos()?.x - o.x)
        });
        if grip.drag_started() {
            let left = self.at.map_or(0.0, |at| at.x);
            self.pulled = pointer.map(|x| (size.x, left, x));
        }
        if !grip.dragged() {
            self.pulled = None;
            return;
        }
        if let (Some(from), Some(to)) = (self.pulled, pointer) {
            let (width, left) = widened(from, to, winui::rtl());
            self.width = width;
            if let Some(at) = self.at
                && at.x != left
            {
                self.placed = Some(pos2(left, at.y));
            }
        }
    }
}

/// Its height with `rows` downloads listed and `more` counted.
fn height(rows: usize, more: usize) -> f32 {
    let note = if rows == 0 || more > 0 { NOTE } else { 0.0 };
    HEAD + rows as f32 * ROW + note + FOOT
}

/// Where a window of `size` goes for a click on the icon at `click`: over it, or under it where the
/// icons are at the top of the screen, whole inside `area` (the screen without its bars).
fn over(click: Pos2, size: Vec2, area: Option<Rect>) -> Pos2 {
    let above = click.y - GAP - size.y;
    let up = match area {
        Some(a) => click.y > a.center().y,
        None => above >= 0.0,
    };
    let y = if up { above } else { click.y + GAP };
    let at = pos2(click.x - size.x / 2.0, y);
    match area {
        Some(a) => crate::scale::keep_inside(at, size, a.shrink(GAP)),
        None => at,
    }
}

/// The corner of `area` where the notification area is: at the bottom, the reading side's end.
fn corner(size: Vec2, area: Rect, rtl: bool) -> Pos2 {
    let a = area.shrink(GAP * 2.0);
    let x = if rtl { a.left() } else { a.right() - size.x };
    pos2(x.max(a.left()), (a.bottom() - size.y).max(a.top()))
}

/// Where a window of `size` at `at` goes as it becomes `height` high: one in the lower half of the
/// screen grows upwards, its foot where it was.
fn resized(at: Pos2, size: Vec2, height: f32, area: Option<Rect>) -> Pos2 {
    let Some(a) = area else { return at };
    if at.y + size.y / 2.0 <= a.center().y {
        return at;
    }
    let foot = at.y + size.y;
    pos2(at.x, (foot - height).max(a.top()))
}

/// The width and the left of a window whose edge is dragged to `to` (screen x), from how it was
/// (`width`, `left`, the pointer). Right to left, the edge that moves is the left one.
fn widened((width, left, from): (f32, f32, f32), to: f32, rtl: bool) -> (f32, f32) {
    let by = if rtl { from - to } else { to - from };
    let now = (width + by).round().clamp(WIDTHS.0, WIDTHS.1);
    (now, if rtl { left + width - now } else { left })
}

/// The line at the foot, `(y, w)` its top and width: all paused or going on again, and the way to
/// the main window.
fn foot(
    ui: &egui::Ui,
    p: &egui::Painter,
    o: Pos2,
    (y, w): (f32, f32),
    running: bool,
    resumable: bool,
    events: &mut Vec<Event>,
) {
    let line = o.y + y + 19.0;
    if running {
        // i18n: the small window of the running downloads: a link that pauses every download
        if winui::link(ui, p, o.x + 12.0, line, "Pause all", "small-pause-all") {
            events.push(Event::PauseAll);
        }
    } else if resumable {
        // i18n: the small window of the running downloads: a link; the downloads "Pause all" paused go on
        if winui::link(ui, p, o.x + 12.0, line, "Resume all", "small-resume-all") {
            events.push(Event::ResumeAll);
        }
    }
    let open = crate::i18n::mark("Open DDM");
    let x = o.x + w - 12.0 - winui::text_width(p, crate::i18n::t(open));
    if winui::link(ui, p, x, line, open, "small-main") {
        events.push(Event::Main);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over the icon with the taskbar at the bottom, under it with the menu bar at the top, and
    /// always whole on the screen.
    #[test]
    fn it_opens_beside_the_icon() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1032.0));
        let size = vec2(320.0, 200.0);
        let at = over(pos2(1800.0, 1056.0), size, Some(area));
        assert_eq!(at, pos2(1920.0 - 320.0 - GAP, 1032.0 - 200.0 - GAP));
        let mac = Rect::from_min_max(pos2(0.0, 25.0), pos2(1440.0, 900.0));
        assert_eq!(over(pos2(900.0, 12.0), size, Some(mac)), pos2(740.0, 33.0));
        // No screen known: above the click, or under it where there is no room above.
        assert_eq!(over(pos2(900.0, 700.0), size, None), pos2(740.0, 492.0));
        assert_eq!(over(pos2(900.0, 20.0), size, None), pos2(740.0, 28.0));
        assert_eq!(corner(size, area, false), pos2(1584.0, 816.0));
        assert_eq!(corner(size, area, true), pos2(16.0, 816.0));
    }

    /// More downloads make it higher: upwards in the lower half of the screen, where its foot would
    /// go out of sight.
    #[test]
    fn it_grows_away_from_the_screens_foot() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1032.0));
        let size = vec2(320.0, 100.0);
        let low = pos2(1584.0, 916.0);
        assert_eq!(
            resized(low, size, 194.0, Some(area)),
            pos2(1584.0, 916.0 - 94.0)
        );
        assert_eq!(resized(low, size, 53.0, Some(area)), pos2(1584.0, 963.0));
        let high = pos2(100.0, 40.0);
        assert_eq!(resized(high, size, 194.0, Some(area)), high);
        assert_eq!(resized(low, size, 194.0, None), low);
        assert_eq!(height(0, 0), HEAD + NOTE + FOOT);
        assert_eq!(height(MOST, 2), HEAD + MOST as f32 * ROW + NOTE + FOOT);
    }

    /// Its edge is dragged on the reading side's end; the other one stays where it is.
    #[test]
    fn its_edge_makes_it_wider() {
        let from = (320.0, 500.0, 820.0);
        assert_eq!(widened(from, 900.0, false), (400.0, 500.0));
        assert_eq!(widened(from, 100.0, false), (WIDTHS.0, 500.0));
        let from = (320.0, 500.0, 500.0);
        let (w, left) = widened(from, 420.0, true);
        assert_eq!((w, left), (400.0, 420.0));
        assert_eq!(left + w, 820.0, "its right edge stays");
    }
}
