//! Windows' own animation as a window whose title bar is ours is minimized, maximized or
//! restored. DWM plays it only for a window with a caption style, which such a window must not
//! keep ([`drawn_style`]): it has one for that moment alone, framed the whole time as without it.

use super::caption::{Drawn, drawn_style, maximized_rect, windows_11};
use super::*;
use windows_sys::Win32::UI::WindowsAndMessaging::WS_CAPTION;

thread_local! {
    /// The windows that have the caption style now, by handle.
    static ANIMATING: std::cell::RefCell<std::collections::HashSet<isize>> = Default::default();
}

/// Whether window `hwnd`, framed by [`caption_less`], has the caption style of its animation.
pub(super) fn animating(hwnd: HWND) -> bool {
    ANIMATING.with(|s| s.try_borrow().is_ok_and(|s| s.contains(&(hwnd as isize))))
}

/// Window `hwnd` listed as having it, or not. False when nothing changed.
pub(super) fn set_animating(hwnd: HWND, on: bool) -> bool {
    ANIMATING.with(|s| {
        s.try_borrow_mut().is_ok_and(|mut s| {
            if on {
                s.insert(hwnd as isize)
            } else {
                s.remove(&(hwnd as isize))
            }
        })
    })
}

/// The caption style on or off window `hwnd`, for a minimize, maximize or restore. A minimized
/// one keeps it, to be animated as it comes back.
///
/// # Safety
/// `hwnd` is a window of this thread framed by [`caption_less`] as `kind`.
pub(super) unsafe fn animate(hwnd: HWND, kind: Drawn, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsZoomed, SWP_NOSIZE};
    // Listed first: the window's procedure takes any other caption style off as it is set.
    if !set_animating(hwnd, on) {
        return;
    }
    // SAFETY: (the caller's) our own window, on its thread.
    unsafe {
        if on {
            system_frame(hwnd, false);
        }
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, kind);
        let style = if on { style | WS_CAPTION } else { style };
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        // Maximized with the caption style, it was put where that one's frame goes: put where its
        // own does.
        let full = (!on && kind == Drawn::Sizable && IsZoomed(hwnd) != 0)
            .then(|| maximized_rect(hwnd))
            .flatten();
        let (at, keep) = match full {
            Some((_, at)) => (at, 0),
            None => (zeroed(), SWP_NOMOVE | SWP_NOSIZE),
        };
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            at.left,
            at.top,
            at.right - at.left,
            at.bottom - at.top,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | keep,
        );
        if !on {
            system_frame(hwnd, true);
        }
    }
}

/// DWM's own frame on or off window `hwnd`: Windows 10 draws the caption style's title bar over
/// ours while it has one. Windows 11 doesn't, and is left alone.
///
/// # Safety
/// `hwnd` is a window of this thread.
pub(super) unsafe fn system_frame(hwnd: HWND, on: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
    };
    if windows_11() {
        return;
    }
    let policy = if on {
        DWMNCRP_USEWINDOWSTYLE
    } else {
        DWMNCRP_DISABLED
    };
    // SAFETY: (the caller's) our own window; the policy is read from a local during the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            &policy as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// What a window posts itself when it was moved or sized with the caption style on, to take it
/// off once that is over: one back from the taskbar by another way than the system's command
/// (winit's, as the tray icon is clicked).
pub(super) fn settled_message() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let name: Vec<u16> = "ddm-caption-settled\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated string read during the call.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

/// Our window `hwnd` minimized by the system's command, as its taskbar button does it: animated,
/// and into the notification area where Minimize goes there ([`main_minimize_to_tray`]). winit
/// minimizes a window at once, without either.
pub fn minimize(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SC_MINIMIZE;
    command(hwnd, SC_MINIMIZE);
}

/// Our window `hwnd` maximized by the system's command, or restored when it is maximized.
pub fn toggle_maximized(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsZoomed, SC_MAXIMIZE, SC_RESTORE};
    // SAFETY: a plain query; any value is accepted as the handle.
    let zoomed = unsafe { IsZoomed(hwnd as HWND) } != 0;
    command(hwnd, if zoomed { SC_RESTORE } else { SC_MAXIMIZE });
}

/// Posted, not sent: it runs after the frame being made.
fn command(hwnd: isize, command: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_SYSCOMMAND};
    // SAFETY: a message without pointers to our own window; one gone meanwhile makes it fail.
    unsafe { PostMessageW(hwnd as HWND, WM_SYSCOMMAND, command as WPARAM, 0) };
}

#[cfg(test)]
mod tests {
    use super::super::caption::caption_less;
    use super::*;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetWindowRect, MINMAXINFO, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SWP_NOSIZE,
        SendMessageW, WM_GETMINMAXINFO, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };

    /// A hidden window, far off every screen, framed as `kind`.
    unsafe fn framed(kind: Drawn) -> HWND {
        let class: Vec<u16> = "ddm-animate-test\0".encode_utf16().collect();
        let title: Vec<u16> = "ddm animate test\0".encode_utf16().collect();
        // SAFETY: a class registered with the system's own procedure (once: again it fails) and a
        // window of it on this thread; NUL-terminated strings.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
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
            caption_less(hwnd, kind);
            hwnd
        }
    }

    /// The window's frame: how far its client is from its left, top, right and bottom.
    fn frame(hwnd: HWND) -> [i32; 4] {
        // SAFETY: plain queries about our own window, into locals.
        unsafe {
            let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
            let mut at = POINT { x: 0, y: 0 };
            GetWindowRect(hwnd, &mut w);
            GetClientRect(hwnd, &mut c);
            ClientToScreen(hwnd, &mut at);
            [
                at.x - w.left,
                at.y - w.top,
                w.right - at.x - c.right,
                w.bottom - at.y - c.bottom,
            ]
        }
    }

    fn style(hwnd: HWND) -> u32 {
        // SAFETY: a plain query about our own window.
        unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
    }

    /// With the caption style of an animation a window's picture stays where it was, winit setting
    /// its styles meanwhile changes nothing, and it maximizes to the same place.
    #[test]
    fn the_caption_style_of_an_animation_moves_nothing() {
        for kind in [Drawn::Fixed, Drawn::Edged, Drawn::Sizable] {
            // SAFETY: a hidden window of this thread, destroyed here, and messages to it.
            unsafe {
                let hwnd = framed(kind);
                let (plain, edges) = (style(hwnd), frame(hwnd));
                assert_ne!(plain & WS_CAPTION, WS_CAPTION);
                let maximized = || {
                    let mut info: MINMAXINFO = zeroed();
                    let at = &mut info as *mut MINMAXINFO as LPARAM;
                    SendMessageW(hwnd, WM_GETMINMAXINFO, 0, at);
                    let (p, s) = (info.ptMaxPosition, info.ptMaxSize);
                    [p.x, p.y, s.x, s.y]
                };
                let largest = maximized();

                animate(hwnd, kind, true);
                assert!(animating(hwnd));
                assert_eq!(style(hwnd), plain | WS_CAPTION, "{kind:?}");
                assert_eq!(frame(hwnd), edges, "{kind:?}");
                SetWindowLongPtrW(hwnd, GWL_STYLE, plain as isize);
                assert_eq!(style(hwnd), plain | WS_CAPTION);
                if kind == Drawn::Sizable {
                    assert_eq!(maximized(), largest);
                }

                // Moved by somebody else, as one restored is: off once that is over.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    -19990,
                    -19990,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                assert!(animating(hwnd));
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert!(!animating(hwnd));
                assert_eq!(style(hwnd), plain);
                assert_eq!(frame(hwnd), edges);

                // Gone with it on, it is forgotten: another window may get its handle.
                animate(hwnd, kind, true);
                DestroyWindow(hwnd);
                assert!(!animating(hwnd));
            }
        }
    }

    /// The title bar's buttons ask for the system's own commands.
    #[test]
    fn the_buttons_post_the_system_s_commands() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SC_MAXIMIZE, SC_MINIMIZE, WM_SYSCOMMAND,
        };
        // SAFETY: a hidden window of this thread, destroyed here; its messages taken, not run.
        unsafe {
            let hwnd = framed(Drawn::Sizable);
            minimize(hwnd as isize);
            toggle_maximized(hwnd as isize);
            let mut asked = Vec::new();
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, hwnd, WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE) != 0 {
                asked.push(msg.wParam as u32);
            }
            DestroyWindow(hwnd);
            assert_eq!(asked, [SC_MINIMIZE, SC_MAXIMIZE]);
        }
    }
}
