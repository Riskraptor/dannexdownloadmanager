//! DDM's own windows: the main window's nudge (none here), a saved place trusted, and the
//! menus' windows on X11.

/// Windows' `win32::nudge_main_window` (a hidden main window's next pass at once, #3) has no
/// counterpart here: winit gives an app no way to ask its X11, Wayland or macOS window for a
/// redraw from outside its event loop that eframe would answer before its 100 ms wait for a
/// hidden window's pass (`request_redraw` is what it waits on, and a hidden window isn't drawn).
/// A download handed over to a hidden DDM there still opens its window within that wait.
pub fn nudge_main_window() {}

/// `win32::on_a_screen`: winit has no monitor list before the window exists, so a saved
/// position is trusted (the window manager keeps windows on screen on Linux and macOS).
pub fn on_a_screen(_x: i32, _y: i32) -> bool {
    true
}

/// Linux, X11 and XWayland (DDM's default): a menu's window as X11 menus are (GTK's, Qt's).
/// Override-redirect: no window manager manages it, so it opens exactly where it's placed (a
/// tiling compositor, sway, centred a managed one, #267), and compositors treat it as a menu:
/// Hyprland gives it no border and doesn't slide or pop it in as it does a new window (it only
/// fades it, as any X11 menu), where a managed one came down from the top of the screen (#277).
/// Its type says which menu it is (`menu_window_type`), for the compositors that style each.
/// Never activated either way: the main window keeps the keyboard, and the menu's keys reach it
/// (chrome::popup). Native Wayland (`DDM_WAYLAND=1`) ignores both: winit 0.30 has no popup
/// windows (xdg_popup) there, so a menu is a window the compositor places and animates as any.
#[cfg(target_os = "linux")]
pub fn menu_window(
    builder: egui::ViewportBuilder,
    kind: crate::chrome::MenuKind,
) -> egui::ViewportBuilder {
    builder
        .with_override_redirect(true)
        .with_window_type(menu_window_type(kind))
}

/// The X11 window type (`_NET_WM_WINDOW_TYPE`) of a menu's window: the menu bar's are drop-down
/// menus, context menus popup menus, a drop-down list's choices a combo's.
#[cfg(target_os = "linux")]
fn menu_window_type(kind: crate::chrome::MenuKind) -> egui::X11WindowType {
    use crate::chrome::MenuKind;
    match kind {
        MenuKind::Bar => egui::X11WindowType::DropdownMenu,
        MenuKind::Context => egui::X11WindowType::PopupMenu,
        MenuKind::List => egui::X11WindowType::Combo,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::menu_window_type;

    /// #277: each menu's window says which menu it is, as GTK's and Qt's do.
    #[test]
    fn menu_windows_have_their_x11_type() {
        use crate::chrome::MenuKind;
        use egui::X11WindowType;
        assert_eq!(menu_window_type(MenuKind::Bar), X11WindowType::DropdownMenu);
        assert_eq!(
            menu_window_type(MenuKind::Context),
            X11WindowType::PopupMenu
        );
        assert_eq!(menu_window_type(MenuKind::List), X11WindowType::Combo);
        let b = super::menu_window(egui::ViewportBuilder::default(), MenuKind::Bar);
        assert_eq!(b.override_redirect, Some(true));
        assert_eq!(b.window_type, Some(X11WindowType::DropdownMenu));
    }
}

/// A file picker for a dialog another program asked for (the Dannex Player's Add files...),
/// as it is: mpv's window id here is an X11 window, a Wayland surface or another process's
/// NSWindow, none of which the picker (an XDG portal, NSOpenPanel) can be owned by; the desktop
/// itself brings the picker forward.
pub fn picker_over(dialog: rfd::FileDialog, _id: Option<i64>) -> rfd::FileDialog {
    dialog
}
