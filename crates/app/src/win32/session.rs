//! The session's end: the computer shutting down or restarting, the person signing out, or a
//! setup closing DDM to replace its files (the Restart Manager).

use super::*;

/// Why the session ends, as Windows' messages say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// The computer shuts down or restarts.
    ShutDown,
    SignOut,
    /// Only DDM is to close: the session goes on.
    Closed,
}

impl SessionEnd {
    fn of(lparam: LPARAM) -> SessionEnd {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ENDSESSION_CLOSEAPP, ENDSESSION_LOGOFF};
        let flags = lparam as u32;
        if flags & ENDSESSION_CLOSEAPP != 0 {
            SessionEnd::Closed
        } else if flags & ENDSESSION_LOGOFF != 0 {
            SessionEnd::SignOut
        } else {
            SessionEnd::ShutDown
        }
    }
}

const SESSION_SUBCLASS: usize = 0x5e5;

type OnEnd = Box<dyn Fn(SessionEnd)>;

thread_local! {
    /// What the end runs, on the window's thread.
    static ON_END: std::cell::RefCell<Option<std::rc::Rc<OnEnd>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `end` when the session ends, on this thread, before Windows is answered: it may end the
/// process as soon as it is, so what must be saved is saved in `end`. Heard by the main window,
/// shown or in the notification area; call it on its thread, once it is known
/// ([`set_main_window`]). (winit answers neither of the two messages, and DDM ended unsaved.)
pub fn on_session_end(end: impl Fn(SessionEnd) + 'static) {
    let hwnd = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    if hwnd.is_null() {
        tracing::warn!("the session's end isn't heard: no main window");
        return;
    }
    // SAFETY: the main window, made on this thread.
    unsafe { hear_session_end(hwnd, Box::new(end)) };
}

/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn hear_session_end(hwnd: HWND, end: OnEnd) {
    ON_END.with(|e| *e.borrow_mut() = Some(std::rc::Rc::new(end)));
    // SAFETY: a window of ours; the procedure lives as long as the program.
    unsafe { SetWindowSubclass(hwnd, Some(session_proc), SESSION_SUBCLASS, 0) };
}

/// Asked whether the session may end, DDM says yes at once: it never holds a shutdown up, since
/// its downloads go on at the next start. It saves once the end is certain (another program may
/// still keep the session).
unsafe extern "system" fn session_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
    match msg {
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                let end = ON_END.with(|e| e.try_borrow().ok().and_then(|e| e.clone()));
                if let Some(end) = end {
                    end(SessionEnd::of(lparam));
                }
            }
            0
        }
        // SAFETY: the subclass's own arguments, passed on.
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_the_session_ends() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            ENDSESSION_CLOSEAPP, ENDSESSION_CRITICAL, ENDSESSION_LOGOFF,
        };
        let of = |flags: u32| SessionEnd::of(flags as LPARAM);
        assert_eq!(of(0), SessionEnd::ShutDown);
        assert_eq!(of(ENDSESSION_LOGOFF), SessionEnd::SignOut);
        assert_eq!(of(ENDSESSION_CLOSEAPP), SessionEnd::Closed);
        assert_eq!(of(ENDSESSION_CRITICAL), SessionEnd::ShutDown);
    }

    /// A hidden window is sent what Windows sends at a shutdown: it agrees at once and saves
    /// nothing yet, nor when the shutdown is called off; when it goes ahead, all is saved before
    /// the message is answered.
    #[test]
    fn the_session_s_end_saves_before_windows_is_answered() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, ENDSESSION_LOGOFF, SendMessageW, WM_ENDSESSION,
            WM_QUERYENDSESSION, WS_OVERLAPPEDWINDOW,
        };
        let saved = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let title: Vec<u16> = "ddm session end test\0".encode_utf16().collect();
        let why = ENDSESSION_LOGOFF as LPARAM;
        // SAFETY: a window of a system class, never shown, made and destroyed here on this
        // thread; NUL-terminated strings; messages sent to it.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -20000,
                -20000,
                200,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let s = saved.clone();
            hear_session_end(hwnd, Box::new(move |why| s.borrow_mut().push(why)));
            assert_eq!(SendMessageW(hwnd, WM_QUERYENDSESSION, 0, why), 1);
            assert_eq!(SendMessageW(hwnd, WM_ENDSESSION, 0, why), 0);
            assert!(saved.borrow().is_empty(), "the session may still go on");
            SendMessageW(hwnd, WM_ENDSESSION, 1, why);
            assert_eq!(*saved.borrow(), [SessionEnd::SignOut]);
            DestroyWindow(hwnd);
        }
    }
}
