//! The frame of a window the person can resize (the main window, a dialog): the system's own
//! sizing frame, with its title bar or ours.

use super::*;

/// Our window titled `title` given its title bar drawn by us (`drawn`), or the system's back, its
/// client kept as large as it was: that is the size a window is made with and the one it is left
/// at. Without the system's title bar the client is that much higher, and the main window with
/// such a theme was higher at every start. Returns the window when done.
pub fn kept_frame(title: &str, drawn: bool) -> Option<isize> {
    let room = find_own_window(title).and_then(client_size);
    let hwnd = drawn_frame(title, drawn)?;
    if let Some(room) = room {
        keep_client(hwnd as HWND, room);
    }
    Some(hwnd)
}

/// Our window titled `title` framed as one that can be resized: the system's sizing frame stays,
/// with the title bar drawn by us when `drawn` (a style theme's). `owned`: the main window owns
/// it ([`dialog_owned_by_main`]), as the fixed dialogs ([`dialog_frame`]). Returns the window
/// once applied (call again each frame until it is).
pub fn sized_frame(title: &str, drawn: bool, owned: bool) -> Option<isize> {
    let hwnd = kept_frame(title, drawn)?;
    if owned {
        own_by_main(hwnd as HWND);
    }
    Some(hwnd)
}

/// Dialog `hwnd`, opened from the main window ([`dialog_owned_by_main`]), made that window's own,
/// as IDM's are: kept above it, with no taskbar button, and as it closes Windows gives the keyboard
/// back to the main window, not to whichever window is next.
pub(super) fn own_by_main(hwnd: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWLP_HWNDPARENT, WS_EX_APPWINDOW};
    let Some(main) = find_own_window(crate::MAIN_TITLE) else {
        return;
    };
    // SAFETY: our own windows, on their thread; the owner is the main window, which lives as long
    // as DDM does.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, main as isize);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
    }
}

/// The client size of our window; none while it is minimized.
fn client_size(hwnd: HWND) -> Option<(i32, i32)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic};
    // SAFETY: plain queries about our own window, into a local.
    unsafe {
        let mut rc: RECT = zeroed();
        (IsIconic(hwnd) == 0 && GetClientRect(hwnd, &mut rc) != 0).then_some((rc.right, rc.bottom))
    }
}

/// Our window given back the client size `room` it had before its frame changed ([`kept_frame`]),
/// or the one it was left with ([`open_at`]).
pub(super) fn keep_client(hwnd: HWND, room: (i32, i32)) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed};
    let Some(now) = client_size(hwnd) else { return };
    let (dx, dy) = (room.0 - now.0, room.1 - now.1);
    // SAFETY: our own window, on its thread; only its size is changed.
    unsafe {
        let mut rc: RECT = zeroed();
        if (dx, dy) == (0, 0) || IsZoomed(hwnd) != 0 || GetWindowRect(hwnd, &mut rc) == 0 {
            return;
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            rc.right - rc.left + dx,
            rc.bottom - rc.top + dy,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, RegisterClassW, WNDCLASSW,
        WS_OVERLAPPEDWINDOW,
    };

    /// A real (hidden, off-screen) window, opened three times at the size it was left at with a
    /// title bar of ours: as large each time, and as large with the system's title bar back.
    #[test]
    fn a_window_with_a_drawn_title_bar_opens_as_large_as_it_was_left() {
        let class: Vec<u16> = "ddm-kept-frame-test\0".encode_utf16().collect();
        let title = format!("ddm kept frame test {}", std::process::id());
        let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a class registered with the system's own procedure, and hidden windows of it on
        // this thread, each destroyed below; the strings are NUL-terminated.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let mut left_at = (900, 460);
            for _ in 0..3 {
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    wide.as_ptr(),
                    WS_OVERLAPPEDWINDOW,
                    -20000,
                    -20000,
                    600,
                    400,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                // Made as the window library makes it: its client as large as it was left.
                keep_client(hwnd, left_at);
                assert_eq!(client_size(hwnd), Some(left_at));
                let high = |h| {
                    let mut rc: RECT = zeroed();
                    GetWindowRect(h, &mut rc);
                    rc.bottom - rc.top
                };
                let with_the_system_s = high(hwnd);
                assert_eq!(kept_frame(&title, true), Some(hwnd as isize));
                left_at = client_size(hwnd).expect("a client");
                assert_eq!(left_at, (900, 460));
                assert!(high(hwnd) < with_the_system_s);
                // Another theme: the system's title bar back.
                assert_eq!(kept_frame(&title, false), Some(hwnd as isize));
                assert_eq!(client_size(hwnd), Some((900, 460)));
                assert_eq!(high(hwnd), with_the_system_s);
                DestroyWindow(hwnd);
            }
        }
    }
}
