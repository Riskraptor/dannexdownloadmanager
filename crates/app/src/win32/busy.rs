//! Whether the person can use a window now (crate::desk::hold): what Windows itself goes by
//! before it shows a notification.

use crate::desk::hold::Busy;

/// What keeps the person from a window that opens by itself: a program full screen (a film, a
/// game), presentation settings, the computer locked or its screen saver on. None when nothing
/// does, or Windows doesn't say.
pub fn person_busy() -> Option<Busy> {
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    let mut state = 0;
    // SAFETY: writes the state to a local.
    if unsafe { SHQueryUserNotificationState(&mut state) } < 0 {
        return None;
    }
    match state {
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN => Some(Busy::FullScreen),
        QUNS_PRESENTATION_MODE => Some(Busy::Presentation),
        QUNS_NOT_PRESENT => Some(Busy::Away),
        // Also "quiet time" (a new Windows account's first hour): only for notifications.
        _ => None,
    }
}
