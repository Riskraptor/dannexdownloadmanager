//! The notification area: whether a tray host is there to show DDM's icon (Linux), and the
//! small notifications shown when downloads complete.

#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

/// Linux: a tray host is there to show DDM's icon (a StatusNotifierWatcher on the session bus:
/// KDE, waybar's tray, GNOME's AppIndicator extension), #59. Without one (MangoWC, plain
/// window managers), closing the window would hide it where nothing can bring it back.
///
/// The window asks every frame, so the bus is asked on a thread of its own at most every 2 s
/// (crate::launch::Asked) and this answers what it said last; only the first answer is waited
/// for, at most a quarter of a second. A bus that doesn't answer reads as no tray host.
#[cfg(target_os = "linux")]
pub fn tray_host() -> bool {
    static ASKED: std::sync::LazyLock<crate::launch::Asked<(), bool>> =
        std::sync::LazyLock::new(Default::default);
    let has = || -> zbus::Result<bool> {
        let bus = zbus::blocking::connection::Builder::session()?
            .method_timeout(std::time::Duration::from_secs(5))
            .build()?;
        let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        let name = zbus::names::BusName::try_from("org.kde.StatusNotifierWatcher")?;
        Ok(dbus.name_has_owner(name)?)
    };
    ASKED
        .get(
            &(),
            std::time::Duration::from_secs(2),
            std::time::Duration::from_millis(250),
            None,
            move |_| has().unwrap_or(false),
        )
        .unwrap_or(false)
}

/// A small notification (`title`, `body`), quiet, as the tray's Notify when downloads complete
/// shows it. Linux: the desktop's notification service (org.freedesktop.Notifications over
/// D-Bus) at low urgency, without a sound, under DDM's icon; macOS: the system's, through
/// AppleScript's `display notification` (a program not signed for UserNotifications can't post
/// its own). Asked beside the window: either may wait for its service.
pub fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    let spawned = std::thread::Builder::new()
        .name("ddm-notify".into())
        .spawn(move || {
            #[cfg(target_os = "linux")]
            if let Err(e) = desktop_notify(&title, &body) {
                tracing::info!("notification not shown: {e}");
            }
            #[cfg(target_os = "macos")]
            {
                // The texts as arguments, never inside the script.
                let shown = Command::new("osascript")
                    .args([
                        "-e",
                        "on run argv",
                        "-e",
                        "display notification (item 2 of argv) with title (item 1 of argv)",
                        "-e",
                        "end run",
                    ])
                    .arg(&title)
                    .arg(&body)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if !shown.is_ok_and(|s| s.success()) {
                    tracing::info!("notification not shown: osascript failed");
                }
            }
        });
    if let Err(e) = spawned {
        tracing::info!("notification not shown: {e}");
    }
}

/// The desktop's notification service: `Notify` with DDM's name and icon, low urgency, no sound,
/// the service's own time on screen.
#[cfg(target_os = "linux")]
fn desktop_notify(title: &str, body: &str) -> Result<(), String> {
    use zbus::zvariant::Value;
    let conn = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let mut hints = std::collections::HashMap::new();
    hints.insert("urgency", Value::from(0u8));
    hints.insert("suppress-sound", Value::from(true));
    hints.insert("category", Value::from("transfer.complete"));
    hints.insert("desktop-entry", Value::from("dannexdownloadmanager"));
    let actions: Vec<&str> = Vec::new();
    conn.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            crate::MAIN_TITLE,
            0u32,
            "dannexdownloadmanager",
            title,
            body,
            actions,
            hints,
            -1i32,
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
