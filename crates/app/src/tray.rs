//! The notification-area icon (IDM: "IDM menu pops up when you right click on IDM icon"
//! [IDM-doc]). Left click shows the window again, or hides it there while it shows; right click
//! shows the menu. The menu's
//! contents are ours ([unknown] IDM's exact items, lab). Windows, macOS (menu bar) and Linux
//! (StatusNotifierItem over D-Bus: KDE, GNOME with its AppIndicator extension).
//!
//! Beyond IDM's: the icon's bar shows the running downloads' progress together; its tip lists
//! each running download with its part done and speed; its menu pauses and resumes them all,
//! turns the Speed Limiter on at a speed chosen there, and shows each one's progress window; a
//! small, quiet notification can say a download is complete (`notify`).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

mod watch;

pub use watch::Icon;

use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

mod icon;
mod picture;
#[cfg(test)]
mod tests;
mod words;

pub use self::icon::*;
pub use self::picture::*;
pub use self::words::*;

/// What the tray asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCmd {
    Show,
    /// Left click on the icon, where (the screen's own pixels, as far as the system says): the
    /// window back when hidden or behind other windows, hidden there when frontmost; or the
    /// running downloads beside the icon (View → DDM tray icon).
    Toggle(Option<(i32, i32)>),
    /// A double click on it: the window, in front. Windows sends a click before and after it.
    Double,
    /// The small window of the running downloads: there or not.
    SmallWindow,
    AddUrl,
    Batch,
    /// Pause every running download (Stop all), and resume those it paused.
    PauseAll,
    ResumeAll,
    LimiterOn,
    LimiterOff,
    /// The Speed Limiter on at this speed for one file, KBytes/sec.
    LimiterAt(u64),
    /// Speed Limiter → Settings...
    LimiterSettings,
    /// Notify when downloads complete: on or off.
    ToggleNotify,
    Scheduler,
    StartQueue,
    StopQueue,
    Options,
    Exit,
    /// "Downloads in progress" → a download: its progress window, shown again (#63).
    ShowDownload(u64),
}

/// Whether a tray shows DDM's icon at all, so hiding a window there can be undone. Windows and
/// macOS (the menu bar) always have one; on Linux only when a StatusNotifierItem host runs (#59),
/// asked each time: it may come and go.
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    return crate::unix::tray_host();
    #[cfg(not(target_os = "linux"))]
    true
}

/// What closing the main window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnClose {
    /// Hidden in the notification area (the menu bar on macOS); downloads go on.
    Hide,
    /// Left in the taskbar (the Dock on macOS), minimized: the tray has no icon to come back
    /// from; downloads go on.
    Minimize,
    Quit,
}

/// What closing the main window does: `keep_running` is Options' "Keep running when closing the
/// window", `tray` whether a tray object exists, `icon` what the shell last said of its icon
/// ([`Tray::icon`]; Linux: there when a tray host runs), `taskbar` whether a window can wait in the
/// taskbar or the Dock instead (not Linux: #59, a window there that merely minimized could never
/// be closed).
///
/// Never a hidden window with no icon to bring it back: the taskbar (or quitting) only when the
/// shell said the icon is gone. No answer, or an old one, hides the window as an icon that is
/// there does (#750, #718, #754: a shell that couldn't confirm the icon left the window in the
/// taskbar with the icon right there); such a window still comes back from the icon once the
/// shell answers, and a second start of DDM always brings it back.
pub fn on_close(keep_running: bool, tray: bool, icon: Icon, taskbar: bool) -> OnClose {
    if !(keep_running && tray) {
        OnClose::Quit
    } else if icon != Icon::Gone {
        OnClose::Hide
    } else if taskbar {
        OnClose::Minimize
    } else {
        OnClose::Quit
    }
}

/// What the app keeps for the tray's menu and notifications.
#[derive(Default)]
pub struct Kept {
    /// The downloads and queues Pause all downloads paused, for Resume all downloads.
    pub paused: Vec<u64>,
    pub paused_queues: Vec<usize>,
    /// Completed downloads' notification, gathered (`crate::notify`).
    pub notifier: crate::notify::Notifier,
}
