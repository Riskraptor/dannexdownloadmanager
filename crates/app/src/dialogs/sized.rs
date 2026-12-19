//! The dialogs whose size the person chooses (Link grabber, the Scheduler, Downloads complete...):
//! a window like the others (`framed_window`) with the system's own sizing frame, that opens at
//! the size and place it was left at ([`places`]).

use super::*;

/// A window of the person's size, `size` at first and never under `min`; `body` gets the client's
/// origin and the size to lay out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sized_window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    size: [f32; 2],
    min: [f32; 2],
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2, egui::Vec2) -> Outcome<T>,
) -> Outcome<T> {
    framed_window(
        ctx,
        id,
        title,
        size,
        true,
        bg,
        Kind::Plain,
        Fit::Sized(min),
        body,
    )
}

/// [`window`] of the person's width, `size` at first and at least: for one with long names or
/// addresses to read. Its height stays its layout's.
pub(crate) fn wide_window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    size: [f32; 2],
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2, egui::Vec2) -> Outcome<T>,
) -> Outcome<T> {
    framed_window(ctx, id, title, size, true, bg, Kind::Plain, Fit::Wide, body)
}

/// [`sized_window`] for news that comes by itself: shown above the other programs' windows once,
/// without taking the keyboard, then a window like any other (`notice`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sized_notice<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    size: [f32; 2],
    min: [f32; 2],
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2, egui::Vec2) -> Outcome<T>,
) -> Outcome<T> {
    framed_window(
        ctx,
        id,
        title,
        size,
        true,
        bg,
        Kind::Notice { on_top: false },
        Fit::Sized(min),
        body,
    )
}

/// The name window `id` is remembered by in [`places`]: one of the person's size by its own,
/// Download File Info's and Download complete's by their kind's; the others stay centred over the
/// main window, as IDM's.
pub(super) fn kept_name(id: &str, sized: bool) -> Option<&str> {
    if file_info_slot(id).is_some() {
        Some("file-info")
    } else if sized {
        Some(id)
    } else if id
        .strip_prefix("complete-")
        .is_some_and(|n| n.parse::<u64>().is_ok())
    {
        Some("complete")
    } else {
        None
    }
}

/// The client size a window kept as `name` opens at: the one it was left at, else `size`, never under `min`.
/// Decided as it opens and kept until it closes ([`forget`]): the window follows the pointer,
/// not this.
pub(super) fn opening_size(
    ctx: &egui::Context,
    key: egui::Id,
    name: &str,
    size: [f32; 2],
    min: [f32; 2],
) -> [f32; 2] {
    let kept = key.with("sized-open");
    if let Some(s) = ctx.data(|d| d.get_temp::<[f32; 2]>(kept)) {
        return s;
    }
    // Pictures and checks always see the window's own size.
    let left = places::left(name).filter(|_| !crate::offscreen());
    let s = size_left(left, size, min);
    ctx.data_mut(|d| d.insert_temp(kept, s));
    s
}

fn size_left(left: Option<places::Place>, size: [f32; 2], min: [f32; 2]) -> [f32; 2] {
    let [w, h] = match left {
        Some([_, _, w, h]) if w > 0 && h > 0 => [w as f32, h as f32],
        _ => size,
    };
    [w.max(min[0]), h.max(min[1])]
}

/// The window `key` is new when it opens next.
pub(super) fn forget(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<[f32; 2]>(key.with("sized-open"));
        d.remove::<Seen>(key.with("place-seen"));
    });
}

/// Where a window was first seen, to know when the person moves it.
#[derive(Clone, Copy)]
struct Seen {
    since: f64,
    at: Option<places::Place>,
}

/// How long a window settles before its place counts as where the person has it: its frame is
/// applied and the window manager may move it in its first moments.
const SETTLES: f64 = 0.8;

/// Called in the window's own pass: once the person moves it (or gives it another size, `size`,
/// for one that has the choice), its place is kept as kind `name`'s.
pub fn keep(ctx: &egui::Context, key: egui::Id, name: &str, size: Option<egui::Vec2>) {
    // A test copy's windows are far off the screen; MDM_ZOOM's are drawn for a picture.
    if crate::offscreen() || crate::scale::test_zoom().is_some() {
        return;
    }
    let (time, outer, stands) = ctx.input(|i| {
        let v = i.viewport();
        (
            i.time,
            v.outer_rect,
            v.minimized != Some(true) && v.maximized != Some(true) && v.fullscreen != Some(true),
        )
    });
    // Wayland doesn't say where a window is: its size is kept all the same.
    let outer = outer.map_or(Pos2::ZERO, |r| r.min);
    if !stands {
        return;
    }
    let per_point = places::per_point(ctx, ctx.viewport_id());
    let now = places::place_of(outer, size.unwrap_or_default(), per_point);
    let kept = key.with("place-seen");
    let mut seen = ctx.data(|d| d.get_temp::<Seen>(kept)).unwrap_or(Seen {
        since: time,
        at: None,
    });
    if time - seen.since >= SETTLES {
        if seen.at.is_some_and(|at| at != now) {
            places::leave(name, now);
        }
        seen.at = Some(now);
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLES));
    }
    ctx.data_mut(|d| d.insert_temp(kept, seen));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_at_the_size_it_was_left_at() {
        let (size, min) = ([960.0, 604.0], [720.0, 420.0]);
        assert_eq!(size_left(None, size, min), size);
        assert_eq!(
            size_left(Some([5, 5, 1200, 800]), size, min),
            [1200.0, 800.0]
        );
        // One kept by a version whose smallest was smaller, and one without a size.
        assert_eq!(size_left(Some([5, 5, 300, 800]), size, min), [720.0, 800.0]);
        assert_eq!(size_left(Some([5, 5, 0, 0]), size, min), size);
    }

    #[test]
    fn only_some_fixed_windows_are_remembered() {
        assert_eq!(kept_name("grabber", true), Some("grabber"));
        assert_eq!(kept_name("file-info-2", true), Some("file-info"));
        assert_eq!(kept_name("complete-17", false), Some("complete"));
        assert_eq!(kept_name("complete-many", false), None);
        assert_eq!(kept_name("turn-off", false), None);
    }
}
