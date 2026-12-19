//! DDM's windows kept in reach while it runs: a monitor unplugged, a laptop taken out of its
//! dock or a smaller resolution can leave one where no screen is, with nothing to take hold of.

use super::place::kept_in;
use super::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, IsZoomed, KillTimer, SetTimer, WM_DISPLAYCHANGE, WM_SIZE, WM_TIMER,
};

/// Left, top, right and bottom in the screen's pixels.
type Px = [i32; 4];

/// A monitor: all of it, and what the taskbar leaves of it.
#[derive(Clone, Copy)]
struct Screen {
    whole: Px,
    work: Px,
}

/// A window brought into reach: from where, to where.
struct Moved {
    hwnd: isize,
    from: Px,
    to: Px,
}

const SCREENS_SUBCLASS: usize = 0x5c2;
const RESTORED_SUBCLASS: usize = 0x5c3;
const SETTLED_TIMER: usize = 0x5c4;

/// How long after a change of the screens the windows are looked at: Windows tells of a dock's
/// monitors one after the other, and moves windows itself meanwhile.
const SETTLE_MS: u32 = 1000;

thread_local! {
    /// What was moved, to go back when its screen does (a monitor that sleeps goes as well).
    static MOVED: std::cell::RefCell<Vec<Moved>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// From now on a change of the screens brings the windows it leaves out of reach back onto one.
/// Heard by the main window, shown or in the notification area; call it on its thread, once it is
/// known ([`set_main_window`]). A test copy's windows are off the screens, and stay there.
pub fn watch_screens() {
    let main = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    if !main.is_null() && !crate::offscreen() {
        // SAFETY: the main window, made on this thread; the procedure lives as long as the
        // program.
        unsafe { SetWindowSubclass(main, Some(screens_proc), SCREENS_SUBCLASS, 0) };
    }
}

unsafe extern "system" fn screens_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: the main window, on its thread; the subclass's own arguments, passed on.
    unsafe {
        match msg {
            // Asked again within the time, the timer starts again.
            WM_DISPLAYCHANGE => {
                SetTimer(hwnd, SETTLED_TIMER, SETTLE_MS, None);
            }
            WM_TIMER if wparam == SETTLED_TIMER => {
                KillTimer(hwnd, SETTLED_TIMER);
                let screens = screens();
                for window in windows(hwnd) {
                    keep_in_reach(window, hwnd, &screens);
                }
                return 0;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// A window minimized or maximized as the screens changed is looked at when it is neither: until
/// then Windows keeps it on a screen. `main` is the main window, which has the timer.
unsafe extern "system" fn restored_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    main: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::Shell::RemoveWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::SIZE_RESTORED;
    // SAFETY: a window of ours, on its thread; the subclass's own arguments, passed on.
    unsafe {
        let answer = DefSubclassProc(hwnd, msg, wparam, lparam);
        if msg == WM_SIZE && wparam == SIZE_RESTORED as usize {
            RemoveWindowSubclass(hwnd, Some(restored_proc), RESTORED_SUBCLASS);
            SetTimer(main as HWND, SETTLED_TIMER, 1, None);
        }
        answer
    }
}

/// The monitors there are now.
fn screens() -> Vec<Screen> {
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    unsafe extern "system" fn one(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        found: LPARAM,
    ) -> windows_sys::core::BOOL {
        // SAFETY: `found` is the list passed below, alive for the call.
        let found = unsafe { &mut *(found as *mut Vec<Screen>) };
        // SAFETY: a read into a local, whose size it says.
        unsafe {
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                found.push(Screen {
                    whole: px(info.rcMonitor),
                    work: px(info.rcWork),
                });
            }
        }
        1
    }
    let mut found: Vec<Screen> = Vec::new();
    // SAFETY: the callback only fills `found`, which outlives the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(one),
            &raw mut found as LPARAM,
        );
    }
    found
}

fn px(r: RECT) -> Px {
    [r.left, r.top, r.right, r.bottom]
}

/// This thread's windows a person sees or gets back with the main window: the shown ones, the
/// main window in the notification area, and the dialogs hidden with it. Not the event loop's
/// own, which no click reaches.
fn windows(main: HWND) -> Vec<HWND> {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GW_OWNER, GetWindow, IsWindowVisible, WS_EX_TRANSPARENT,
    };
    unsafe extern "system" fn one(hwnd: HWND, found: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `found` is the list passed below, alive for the call.
        let found = unsafe { &mut *(found as *mut Vec<HWND>) };
        found.push(hwnd);
        1
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the callback only fills `found`; plain queries about our own windows.
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), Some(one), &raw mut found as LPARAM);
        found.retain(|&h| {
            let through = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0;
            !through && (h == main || IsWindowVisible(h) != 0 || GetWindow(h, GW_OWNER) == main)
        });
    }
    found
}

/// Window `hwnd` brought onto the nearest of `screens` when its title bar is on none, its size
/// kept unless it can be resized and is larger than that screen; not activated. One in reach
/// stays, but one brought here before goes back where it was once that is in reach again, if it
/// hasn't been moved since.
///
/// # Safety
/// `hwnd` and `main` are windows of this thread.
unsafe fn keep_in_reach(hwnd: HWND, main: HWND, screens: &[Screen]) {
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST;
    // SAFETY: (the caller's) plain queries about a window of ours; the procedure lives as long as
    // the program.
    let (topmost, resizable, scale) = unsafe {
        if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
            let main = main as usize;
            SetWindowSubclass(hwnd, Some(restored_proc), RESTORED_SUBCLASS, main);
            return;
        }
        (
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0,
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME != 0,
            GetDpiForWindow(hwnd).max(96) as f32 / 96.0,
        )
    };
    let Some(now) = outer(hwnd).filter(|_| !screens.is_empty()) else {
        return;
    };
    // A window above the others can be taken hold of over the taskbar too.
    let seen = |at: Px| {
        screens
            .iter()
            .any(|s| in_reach(at, if topmost { s.whole } else { s.work }, scale))
    };
    let before = MOVED.with(|moved| {
        let mut moved = moved.borrow_mut();
        let i = moved.iter().position(|m| m.hwnd == hwnd as isize)?;
        Some(moved.swap_remove(i))
    });
    let from = before.filter(|m| m.to == now).map(|m| m.from);
    if let Some(from) = from.filter(|from| seen(*from)) {
        // SAFETY: (the caller's) a window of this thread.
        unsafe { go(hwnd, |now| sized(from, now, resizable)) };
        return;
    }
    if !seen(now) {
        let Some(area) = nearest(now, screens) else {
            return;
        };
        // SAFETY: (the caller's) a window of this thread.
        unsafe { go(hwnd, |now| inside(now, area, resizable)) };
        tracing::info!("a window left off the screens is brought back: {now:?} to {area:?}");
    } else if from.is_none() {
        return;
    }
    if let Some(to) = outer(hwnd) {
        MOVED.with(|moved| {
            moved.borrow_mut().push(Moved {
                hwnd: hwnd as isize,
                from: from.unwrap_or(now),
                to,
            });
        });
    }
}

fn outer(hwnd: HWND) -> Option<Px> {
    // SAFETY: a plain query about our own window, into a local.
    unsafe {
        let mut r: RECT = zeroed();
        (GetWindowRect(hwnd, &mut r) != 0 && r.right > r.left && r.bottom > r.top).then(|| px(r))
    }
}

/// `hwnd` where `place` puts it, told where it is: its corner first, as a monitor of another scale
/// changes its size (WM_DPICHANGED, winit), then what is left to do.
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn go(hwnd: HWND, place: impl Fn(Px) -> Px) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOOWNERZORDER, SWP_NOSIZE};
    for size in [SWP_NOSIZE, 0] {
        let Some(now) = outer(hwnd) else { return };
        let to = place(now);
        if to != now {
            // SAFETY: (the caller's) our own window; neither activated nor raised.
            unsafe {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    to[0],
                    to[1],
                    to[2] - to[0],
                    to[3] - to[1],
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | size,
                );
            }
        }
    }
}

/// Whether a window at `at` can be taken hold of on `area`: enough of its title bar is there, 32 by
/// 10 points, or half of a window smaller than that.
fn in_reach(at: Px, area: Px, scale: f32) -> bool {
    let points = |p: f32| (p * scale).round() as i32;
    let bar = [at[0], at[1], at[2], at[3].min(at[1] + points(30.0))];
    let there = |lo: usize, hi: usize, need: i32| {
        let need = need.min((bar[hi] - bar[lo]) / 2).max(1);
        bar[hi].min(area[hi]) - bar[lo].max(area[lo]) >= need
    };
    there(0, 2, points(32.0)) && there(1, 3, points(10.0))
}

/// The work area nearest to a window at `at`, measured from its middle.
fn nearest(at: Px, screens: &[Screen]) -> Option<Px> {
    let off = |middle: i32, lo: i32, hi: i32| i64::from((lo - middle).max(middle - hi).max(0));
    let (x, y) = ((at[0] + at[2]) / 2, (at[1] + at[3]) / 2);
    screens
        .iter()
        .map(|s| s.work)
        .min_by_key(|a| off(x, a[0], a[2]).pow(2) + off(y, a[1], a[3]).pow(2))
}

/// A window at `now` whole inside `area`, made smaller for it only when it can be resized.
fn inside(now: Px, area: Px, resizable: bool) -> Px {
    let (mut w, mut h) = (now[2] - now[0], now[3] - now[1]);
    if resizable {
        w = w.min(area[2] - area[0]);
        h = h.min(area[3] - area[1]);
    }
    let at = [now[0], now[1], now[0] + w, now[1] + h];
    let [x, y] = kept_in(at, area).unwrap_or([at[0], at[1]]);
    [x, y, x + w, y + h]
}

/// A window at `now` back at `from`, with the size it had there when it can be resized.
fn sized(from: Px, now: Px, resizable: bool) -> Px {
    if resizable {
        return from;
    }
    let (w, h) = (now[2] - now[0], now[3] - now[1]);
    [from[0], from[1], from[0] + w, from[1] + h]
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SIZE_MAXIMIZED, SIZE_RESTORED, SendMessageW, WS_MAXIMIZE,
        WS_OVERLAPPEDWINDOW,
    };

    /// 1920 by 1080 at (`x`, `y`), a taskbar of 48 at its bottom.
    fn screen(x: i32, y: i32) -> Screen {
        Screen {
            whole: [x, y, x + 1920, y + 1080],
            work: [x, y, x + 1920, y + 1032],
        }
    }

    /// A real window that is never shown, far off every screen.
    fn hidden(at: Px) -> HWND {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let title: Vec<u16> = "ddm screens test\0".encode_utf16().collect();
        // SAFETY: a window of a system class on this thread; NUL-terminated strings.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                at[0],
                at[1],
                at[2] - at[0],
                at[3] - at[1],
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        hwnd
    }

    #[test]
    fn a_window_in_reach_is_told_from_one_that_is_not() {
        let area = screen(0, 0).work;
        assert!(in_reach([100, 100, 900, 700], area, 1.0));
        // Pushed mostly off an edge, its title bar still there to pull it back by.
        assert!(in_reach([1880, 100, 2680, 700], area, 1.0));
        assert!(in_reach([-760, 100, 40, 700], area, 1.0));
        assert!(in_reach([100, -15, 900, 585], area, 1.0));
        // Its title bar above the screen, under the taskbar or beside it, whatever else shows.
        assert!(!in_reach([100, -40, 900, 560], area, 1.0));
        assert!(!in_reach([100, 1040, 900, 1640], area, 1.0));
        assert!(!in_reach([1915, 100, 2715, 700], area, 1.0));
        assert!(!in_reach([2500, 200, 3300, 800], area, 1.0));
        // At 200 % it takes twice the pixels.
        assert!(in_reach([1880, 100, 2680, 700], area, 1.0));
        assert!(!in_reach([1880, 100, 2680, 700], area, 2.0));
        // The drop target, half of it there.
        assert!(in_reach([1898, 100, 1938, 140], area, 1.0));
        assert!(!in_reach([1905, 100, 1945, 140], area, 1.0));
    }

    #[test]
    fn a_window_comes_to_the_nearest_screen_whole() {
        let two = [screen(0, 0), screen(0, 2000)];
        assert_eq!(nearest([2500, 100, 3300, 700], &two), Some(two[0].work));
        assert_eq!(nearest([2500, 1900, 3300, 2500], &two), Some(two[1].work));
        assert_eq!(nearest([0, 0, 800, 600], &[]), None);
        let area = two[0].work;
        assert_eq!(
            inside([2500, 900, 3300, 1500], area, false),
            [1120, 432, 1920, 1032]
        );
        // Larger than the screen: made as large as it, or its title bar first.
        assert_eq!(inside([2500, 0, 5000, 1400], area, true), area);
        assert_eq!(
            inside([2500, 0, 5000, 1400], area, false),
            [0, 0, 2500, 1400]
        );
    }

    #[test]
    fn a_window_left_off_the_screens_comes_back_and_returns_with_its_own() {
        let (docked, other) = ([screen(-21000, -21000)], [screen(-18000, -21000)]);
        let at = [-20000, -20800, -19200, -20200];
        let hwnd = hidden(at);
        // SAFETY: a window of this thread, hidden, destroyed here.
        unsafe {
            // In reach: not touched.
            keep_in_reach(hwnd, hwnd, &docked);
            assert_eq!(outer(hwnd), Some(at));
            // Its monitor gone: whole on the one left. Asked again, it stays there.
            let there = Some([-18000, -20800, -17200, -20200]);
            keep_in_reach(hwnd, hwnd, &other);
            assert_eq!(outer(hwnd), there);
            keep_in_reach(hwnd, hwnd, &other);
            assert_eq!(outer(hwnd), there);
            // No monitor at all for a moment: nothing to do.
            keep_in_reach(hwnd, hwnd, &[]);
            assert_eq!(outer(hwnd), there);
            // Its monitor is back, and so is it.
            keep_in_reach(hwnd, hwnd, &[docked[0], other[0]]);
            assert_eq!(outer(hwnd), Some(at));
            // Moved by the person after it was brought back, it stays where they put it.
            keep_in_reach(hwnd, hwnd, &other);
            let theirs = [-17500, -20700, -16700, -20100];
            go(hwnd, |_| theirs);
            keep_in_reach(hwnd, hwnd, &[docked[0], other[0]]);
            assert_eq!(outer(hwnd), Some(theirs));
            DestroyWindow(hwnd);
        }
    }

    /// The change of the screens, as Windows sends it, starts the timer; a window maximized then
    /// is looked at once it isn't any more.
    #[test]
    fn the_screens_changing_is_heard() {
        let main = hidden([-20000, -20000, -19400, -19600]);
        let full = hidden([-20000, -20000, -19400, -19600]);
        // SAFETY: windows of this thread, hidden, destroyed here; messages sent to them.
        unsafe {
            SetWindowSubclass(main, Some(screens_proc), SCREENS_SUBCLASS, 0);
            assert_eq!(KillTimer(main, SETTLED_TIMER), 0);
            SendMessageW(main, WM_DISPLAYCHANGE, 32, 0);
            assert_ne!(KillTimer(main, SETTLED_TIMER), 0);

            // Maximized by its style alone: it keeps its place, far off the screens.
            SetWindowLongPtrW(
                full,
                GWL_STYLE,
                (WS_OVERLAPPEDWINDOW | WS_MAXIMIZE) as isize,
            );
            assert_ne!(IsZoomed(full), 0);
            let was = outer(full);
            keep_in_reach(full, main, &[screen(0, 0)]);
            assert_eq!(outer(full), was);
            SendMessageW(full, WM_SIZE, SIZE_MAXIMIZED as usize, 0);
            assert_eq!(KillTimer(main, SETTLED_TIMER), 0);
            SendMessageW(full, WM_SIZE, SIZE_RESTORED as usize, 0);
            assert_ne!(KillTimer(main, SETTLED_TIMER), 0);
            // Once: it is looked at then, not at every size it is given.
            SendMessageW(full, WM_SIZE, SIZE_RESTORED as usize, 0);
            assert_eq!(KillTimer(main, SETTLED_TIMER), 0);
            DestroyWindow(full);
            DestroyWindow(main);
        }
    }
}
