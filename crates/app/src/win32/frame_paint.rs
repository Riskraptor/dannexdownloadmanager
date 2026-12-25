//! The system's painting of a window's frame (WM_NCPAINT), kept off a client that has the frame's
//! top for itself.

use super::*;
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgnIndirect, DeleteObject, HRGN, MapWindowPoints, RGN_AND, RGN_DIFF,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, WM_NCPAINT};

/// WM_NCPAINT for a window whose client begins at its very top though its styles give it a sizing
/// frame there (`caption_less`, resizable): the system paints that frame by the styles, a strip
/// some 6 px high, and does it in BeginPaint, after the client is drawn. Where no graphics card
/// draws, both go into one surface, and the strip stayed over the title bar until the window's
/// next change. It paints outside the client only.
///
/// # Safety
/// `hwnd` is a window of this thread, inside its subclass procedure; `wparam` and `lparam` are
/// WM_NCPAINT's.
pub(super) unsafe fn outside_client(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: (the caller's) our own window; plain queries into locals; the regions are ours,
    // deleted here (the system copies the one it is given); wParam above 1 is a region.
    unsafe {
        let (mut window, mut client): (RECT, RECT) = (zeroed(), zeroed());
        if GetWindowRect(hwnd, &mut window) == 0 || GetClientRect(hwnd, &mut client) == 0 {
            return DefSubclassProc(hwnd, WM_NCPAINT, wparam, lparam);
        }
        MapWindowPoints(hwnd, std::ptr::null_mut(), (&raw mut client).cast(), 2);
        let around = CreateRectRgnIndirect(&window);
        let inside = CreateRectRgnIndirect(&client);
        CombineRgn(around, around, inside, RGN_DIFF);
        if wparam > 1 {
            CombineRgn(around, around, wparam as HRGN, RGN_AND);
        }
        let res = DefSubclassProc(hwnd, WM_NCPAINT, around as WPARAM, lparam);
        DeleteObject(inside);
        DeleteObject(around);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::super::caption::{Drawn, caption_less};
    use super::*;
    use std::cell::Cell;
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, PtInRegion};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SendMessageW, WNDCLASSW,
        WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU,
    };

    thread_local! {
        /// Which places the system was given to paint: the top's middle (2 px down), the left
        /// edge's and the bottom edge's.
        static PAINTED: Cell<Option<[bool; 3]>> = const { Cell::new(None) };
    }

    /// In the system's place: notes what WM_NCPAINT would have it paint.
    unsafe extern "system" fn system(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: a message to this test's window; wParam above 1 is a region.
        unsafe {
            if msg != WM_NCPAINT {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            let mut rc: RECT = zeroed();
            GetWindowRect(hwnd, &mut rc);
            let (x, y) = ((rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2);
            let places = [(x, rc.top + 2), (rc.left + 2, y), (x, rc.bottom - 3)];
            PAINTED.set(Some(
                places.map(|(x, y)| w <= 1 || PtInRegion(w as HRGN, x, y) != 0),
            ));
            0
        }
    }

    /// A strip of the system's frame lay over the title bar of the themes with one of their own,
    /// on a computer without a graphics card: the system is given the frame outside the client
    /// to paint, and of that only what it asked for.
    #[test]
    fn the_system_paints_its_frame_outside_the_title_bar() {
        let class: Vec<u16> = "ddm-frame-paint-test\0".encode_utf16().collect();
        // SAFETY: a class of this test's procedure and a hidden window of it on this thread,
        // destroyed below, as is the region.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(system);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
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
            caption_less(hwnd, Drawn::Sizable);
            PAINTED.set(None);
            SendMessageW(hwnd, WM_NCPAINT, 1, 0);
            assert_eq!(PAINTED.take(), Some([false, true, true]), "all of it");
            // Its left half alone asked for: nothing of the bottom's middle.
            let left = CreateRectRgn(-20000, -20000, -19800, -19600);
            SendMessageW(hwnd, WM_NCPAINT, left as WPARAM, 0);
            assert_eq!(PAINTED.take(), Some([false, true, false]), "a part of it");
            DeleteObject(left);
            DestroyWindow(hwnd);
        }
    }
}
