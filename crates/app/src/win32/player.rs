//! The Dannex Player's window (another program, mpv): its pipe for DDM's messages, and DDM's own
//! icon on its title bar and taskbar button.

use super::*;

/// The player's JSON IPC pipe (`--input-ipc-server=\\.\pipe\…`), opened as a client. Fails while
/// the player hasn't made it yet (the caller tries again). Inside the runtime.
pub fn player_pipe(
    path: &str,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(path)
}

struct Visible {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn visible_cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow, IsWindowVisible};
    // SAFETY: lparam is the &mut Visible passed to EnumWindows below, alive for the call.
    let v = unsafe { &mut *(lparam as *mut Visible) };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // Its own top-level window: visible, owned by nobody (not a tooltip or a menu).
    if pid == v.pid
        && unsafe { IsWindowVisible(hwnd) } != 0
        && unsafe { GetWindow(hwnd, GW_OWNER) }.is_null()
    {
        v.found = hwnd;
        return 0;
    }
    1
}

/// Give the player's window (process `pid`) DDM's icon, drawn for its title bar and taskbar button
/// at its display's scale: it is "Dannex Player", not another program. False while it has no
/// window yet (the caller tries again).
pub fn brand_player_window(pid: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETICON,
    };
    let mut v = Visible {
        pid,
        found: std::ptr::null_mut(),
    };
    // SAFETY: the callback reads `v` only during the call.
    unsafe { EnumWindows(Some(visible_cb), &mut v as *mut Visible as LPARAM) };
    if v.found.is_null() {
        return false;
    }
    let (small, big) = window_icons(v.found);
    // SAFETY: icons DDM keeps for its life (`window_icon`), sent to a window that may belong to a
    // busy process: never waited on for long.
    unsafe {
        let mut out = 0usize;
        if big != 0 {
            SendMessageTimeoutW(
                v.found,
                WM_SETICON,
                ICON_BIG as usize,
                big,
                SMTO_ABORTIFHUNG,
                500,
                &mut out,
            );
        }
        if small != 0 {
            SendMessageTimeoutW(
                v.found,
                WM_SETICON,
                ICON_SMALL as usize,
                small,
                SMTO_ABORTIFHUNG,
                500,
                &mut out,
            );
        }
    }
    true
}

/// Hide folder `path` in Explorer (Watch now's temporary folder, `.ddm-watch`).
pub fn hide_folder(path: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a NUL-terminated path for the call's duration.
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs != INVALID_FILE_ATTRIBUTES && attrs & FILE_ATTRIBUTE_HIDDEN == 0 {
            SetFileAttributesW(wide.as_ptr(), attrs | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}
