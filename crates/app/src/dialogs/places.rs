//! Where windows were left: one the person moved or resized opens there again, another of its
//! kind a little down and right of it, so several never cover each other. The ones that stay
//! centred over the main window (IDM's small questions) keep nothing.
//!
//! Dialogs are drawn far from the settings: they read and leave their places here, and the app
//! saves them as they change (`App::keep_places`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use egui::{Pos2, Vec2, pos2, vec2};

use super::main_rect;

/// A window's place: its outer left and top in the screen's pixels on Windows (monitors of
/// different scales share those alone), in the system's logical ones elsewhere; its client's width
/// and height in points (0: a window of a fixed size).
pub type Place = [i32; 4];

/// No more windows than these are remembered (a settings file may hold anything).
const KEPT: usize = 40;

#[derive(Default)]
struct Store {
    places: BTreeMap<String, Place>,
    changed: bool,
}

static STORE: Mutex<Store> = Mutex::new(Store {
    places: BTreeMap::new(),
    changed: false,
});

fn store() -> std::sync::MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The places as saved, at start.
pub fn load(saved: &BTreeMap<String, Place>) {
    let mut s = store();
    s.places = saved
        .iter()
        .filter(|(_, p)| sane(**p))
        .take(KEPT)
        .map(|(k, p)| (k.clone(), *p))
        .collect();
    s.changed = false;
}

/// The places, once after a window was moved or resized: to save.
pub fn changed() -> Option<BTreeMap<String, Place>> {
    let mut s = store();
    std::mem::take(&mut s.changed).then(|| s.places.clone())
}

/// Where window `name` was left.
pub fn left(name: &str) -> Option<Place> {
    store().places.get(name).copied()
}

/// Window `name` is at `place` now.
pub fn leave(name: &str, place: Place) {
    if !sane(place) {
        return;
    }
    let mut s = store();
    if s.places.get(name) != Some(&place) && (s.places.len() < KEPT || s.places.contains_key(name))
    {
        s.places.insert(name.to_owned(), place);
        s.changed = true;
    }
}

/// A place a window can have: a minimized one's (-32000) and a damaged file's numbers are none.
fn sane([x, y, w, h]: Place) -> bool {
    (-20_000..=60_000).contains(&x)
        && (-20_000..=60_000).contains(&y)
        && (0..=20_000).contains(&w)
        && (0..=20_000).contains(&h)
}

/// How many of a [`Place`]'s units one point of window `vid` is.
pub fn per_point(ctx: &egui::Context, vid: egui::ViewportId) -> f32 {
    if cfg!(windows) {
        ctx.input_for(vid, |i| i.pixels_per_point)
    } else {
        ctx.zoom_factor()
    }
}

/// The place of a window at `outer` with a client of `size` points, a point of it `per_point`.
pub fn place_of(outer: Pos2, size: Vec2, per_point: f32) -> Place {
    [
        (outer.x * per_point).round() as i32,
        (outer.y * per_point).round() as i32,
        size.x.round() as i32,
        size.y.round() as i32,
    ]
}

/// Where a window left at `place` opens, in points `per_point` each, the `step`th of its kind open
/// at once: each a title bar down and right of the one before (a few steps, then from the first's
/// again).
pub fn opens_at(place: Place, per_point: f32, step: usize) -> Pos2 {
    pos2(place[0] as f32, place[1] as f32) / per_point + stacked(step)
}

/// How far the `step`th window of a kind opens from the first.
pub fn stacked(step: usize) -> Vec2 {
    let step = if step == 0 { 0 } else { (step - 1) % 6 + 1 };
    vec2(26.0, 26.0) * step as f32
}

/// Where a dialog opens: centred over the main window (as IDM's are), inside the screen's work
/// area (its title bar first, for one larger than the screen), decided once when the dialog
/// first shows and kept until `forget_place` — so the user can still move it. Placed again when
/// the interface size changes (#262): the place is in points, which that changes. With `left`
/// (its kind's name in this module, and how far this one stacks from the first), it opens where
/// one of its kind was left, centred like the others until one was moved.
pub fn place_as(
    ctx: &egui::Context,
    key: egui::Id,
    client: [f32; 2],
    left: Option<(&str, usize)>,
) -> Option<Pos2> {
    let zoom = ctx.zoom_factor();
    if let Some((p, z)) = ctx.data(|d| d.get_temp::<(Pos2, f32)>(key))
        && z == zoom
    {
        return Some(p);
    }
    let main = main_rect(ctx)?;
    // A fixed-frame dialog's outer size is client + (6, 29) (spec "Conventions").
    let outer = vec2(client[0] + 6.0, client[1] + 29.0);
    let mut p = (main.center() - outer / 2.0).round();
    let mut around = main.center();
    let step = left.map_or(0, |(_, step)| step);
    if let Some(at) = left
        .and_then(|(name, _)| self::left(name))
        .map(|at| opens_at(at, per_point(ctx, egui::ViewportId::ROOT), 0))
        .filter(|at| on_a_screen(ctx, *at))
    {
        p = at.round();
        around = at;
    }
    p += stacked(step);
    if let Some(area) = crate::scale::work_area(ctx, around) {
        let whole = vec2(client[0], client[1]) + crate::scale::frame(ctx);
        p = crate::scale::keep_inside(p, whole, area).round();
    }
    ctx.data_mut(|d| d.insert_temp(key, (p, zoom)));
    Some(p)
}

/// Whether the spot `p` a window was left at is still on a screen (a monitor may be gone since).
/// Where DDM can't ask for every monitor (Linux, macOS), only a spot on the main window's counts:
/// a window opened out of sight is worse than one opened in the middle.
pub(crate) fn on_a_screen(ctx: &egui::Context, p: Pos2) -> bool {
    if crate::offscreen() {
        return false;
    }
    #[cfg(windows)]
    {
        let ppp = per_point(ctx, egui::ViewportId::ROOT);
        // A little inside its title bar, where it can be taken hold of.
        crate::win32::on_a_screen(
            ((p.x + 40.0) * ppp).round() as i32,
            ((p.y + 12.0) * ppp).round() as i32,
        )
    }
    #[cfg(not(windows))]
    {
        ctx.input_for(egui::ViewportId::ROOT, |i| i.viewport().monitor_size)
            .is_some_and(|m| {
                egui::Rect::from_min_size(Pos2::ZERO, m - vec2(80.0, 40.0)).contains(p)
            })
    }
}

pub fn forget_place(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<(Pos2, f32)>(key);
        d.remove::<bool>(key.with("settled"));
    });
}

/// Window `title` (`key`), made in this pass or the last and not shown yet, put at `at` (a point of
/// the main window's, [`place_as`]) in the screen's own pixels. Windows makes a window on its first
/// monitor and winit turns the place into pixels with that monitor's scale: with the main window on
/// a second one of another scale, a dialog opened elsewhere, or out of sight. Its size follows its
/// new monitor's scale in the next pass; then it is kept whole on it.
#[cfg(windows)]
pub fn settle(ctx: &egui::Context, key: egui::Id, title: &str, at: Option<Pos2>) {
    // A test copy's windows stay off the screens.
    if crate::offscreen() || super::window_shown(ctx, key) {
        return;
    }
    let settled = key.with("settled");
    if ctx.data(|d| d.get_temp::<bool>(settled)).is_some() {
        crate::win32::keep_on_monitor(title);
    } else if let Some(at) = at
        && crate::win32::place_window(title, pixels(ctx, egui::ViewportId::ROOT, at))
    {
        ctx.data_mut(|d| d.insert_temp(settled, true));
    }
}

/// Point `p` of window `vid` as the screen's pixel.
#[cfg(windows)]
pub fn pixels(ctx: &egui::Context, vid: egui::ViewportId, p: Pos2) -> [i32; 2] {
    let k = per_point(ctx, vid);
    [(p.x * k).round() as i32, (p.y * k).round() as i32]
}

/// How many windows of kind `name` are open before this one, `key`: how far it stacks from the
/// first ([`place_as`]). Call it at every pass that draws the window.
pub fn step(ctx: &egui::Context, name: &str, key: egui::Id) -> usize {
    let pass = ctx.cumulative_pass_nr();
    let kept = egui::Id::unique(("window-stack", name));
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Stack>(kept).step(key, pass))
}

/// The windows of one kind open now, each with its step: the lowest none of the others has.
#[derive(Clone, Debug, Default)]
pub struct Stack(Vec<(egui::Id, usize, u64)>);

impl Stack {
    /// Window `key`'s step, drawn in pass `pass` (one not drawn for two passes is gone).
    pub fn step(&mut self, key: egui::Id, pass: u64) -> usize {
        self.0
            .retain(|(k, _, seen)| *k == key || pass.saturating_sub(*seen) <= 2);
        if let Some(w) = self.0.iter_mut().find(|(k, ..)| *k == key) {
            w.2 = pass;
            return w.1;
        }
        let step = (0..)
            .find(|n| self.0.iter().all(|(_, s, _)| s != n))
            .unwrap_or_default();
        self.0.push((key, step, pass));
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_the_same_spot_at_any_scale() {
        let place = place_of(pos2(100.0, 50.0), vec2(960.0, 600.0), 1.5);
        assert_eq!(place, [150, 75, 960, 600]);
        assert_eq!(opens_at(place, 1.5, 0), pos2(100.0, 50.0));
        assert_eq!(opens_at(place, 1.0, 1), pos2(176.0, 101.0));
        // Left on a monitor at 150 %, reopened from a main window on one at 100 %: the same pixel
        // of the screen, not the same number of points.
        let there = place_of(pos2(2000.0, 100.0), Vec2::ZERO, 1.5);
        assert_eq!(opens_at(there, 1.0, 0) * 1.0, pos2(3000.0, 150.0));
    }

    #[test]
    fn windows_of_a_kind_stack_and_give_their_step_back() {
        let key = |n: u32| egui::Id::unique(("stack-test", n));
        let mut s = Stack::default();
        assert_eq!(s.step(key(1), 1), 0);
        assert_eq!(s.step(key(2), 1), 1);
        assert_eq!(s.step(key(1), 2), 0);
        assert_eq!(s.step(key(2), 2), 1);
        // The first closes: the next one opened takes its place, the second keeps its own.
        assert_eq!(s.step(key(2), 5), 1);
        assert_eq!(s.step(key(3), 5), 0);
        assert_eq!(stacked(0), Vec2::ZERO);
        assert_eq!(stacked(7), stacked(1));
    }

    #[test]
    fn a_minimized_or_damaged_place_is_none() {
        assert!(!sane([-32000, -32000, 100, 100]));
        assert!(!sane([0, 0, -5, 100]));
        assert!(sane([-1900, 20, 0, 0]));
    }
}
