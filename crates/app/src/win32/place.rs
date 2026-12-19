//! A window put where it belongs in the screen's own pixels: egui and winit count in points, and
//! a point is not the same length on two monitors with different scales.

use super::*;

/// Our window titled `title` moved to screen pixel `at`, nothing else about it changed. On a
/// monitor of another scale Windows gives it that scale (WM_DPICHANGED), and winit its size
/// there. False until the window exists.
pub fn place_window(title: &str, at: [i32; 2]) -> bool {
    let Some(hwnd) = find_own_window(title) else {
        return false;
    };
    move_to(hwnd, at);
    true
}

/// Our window titled `title`, whose size has just changed with its monitor's scale, brought back
/// whole into that monitor's work area (its title bar first, when it is larger).
pub fn keep_on_monitor(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};
    let Some(hwnd) = find_own_window(title) else {
        return;
    };
    // SAFETY: plain queries about our own window, into a local.
    let rect = unsafe {
        let mut r: RECT = zeroed();
        if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 || GetWindowRect(hwnd, &mut r) == 0 {
            return;
        }
        [r.left, r.top, r.right, r.bottom]
    };
    let middle = [(rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2];
    if let Some(area) = work_area(middle[0], middle[1])
        && let Some(at) = kept_in(rect, area)
    {
        move_to(hwnd, at);
    }
}

fn move_to(hwnd: HWND, [x, y]: [i32; 2]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOOWNERZORDER, SWP_NOSIZE};
    // SAFETY: our own window, on its thread.
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

/// Where a window at `rect` goes to be whole inside `area` (both left, top, right, bottom), its
/// top left corner first; none when it is inside already.
fn kept_in(rect: [i32; 4], area: [i32; 4]) -> Option<[i32; 2]> {
    let fit = |from: i32, to: i32, lo: i32, hi: i32| from.min(hi - (to - from)).max(lo);
    let at = [
        fit(rect[0], rect[2], area[0], area[2]),
        fit(rect[1], rect[3], area[1], area[3]),
    ];
    (at != [rect[0], rect[1]]).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_kept_whole_on_its_monitor() {
        // A second monitor, right of a first 1920 wide.
        let area = [1920, 0, 4480, 1400];
        assert_eq!(kept_in([2000, 100, 2900, 800], area), None);
        // Grown with the monitor's larger scale, past its right and bottom edges.
        assert_eq!(kept_in([4000, 900, 4900, 1600], area), Some([3580, 700]));
        // Larger than the monitor: its title bar is in reach.
        assert_eq!(kept_in([2000, 100, 5000, 1700], area), Some([1920, 0]));
    }
}
