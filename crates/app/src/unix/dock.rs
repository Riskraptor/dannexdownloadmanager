//! `win32::taskbar_progress` on Linux and macOS: the running downloads' progress on DDM's icon in
//! the dock. Linux docks that read the launcher interface show it (Ubuntu Dock and Dash to Dock,
//! KDE Plasma's task manager, Plank); others show nothing. macOS draws it on DDM's Dock icon.

/// The bar's steps: thousandths, as the Windows taskbar is sent.
const STEPS: u32 = 1000;

/// What the dock last showed (None: nothing sent yet, so the first value goes out whatever it
/// is).
#[derive(Default)]
struct Shown(Option<Option<u32>>);

impl Shown {
    /// `progress` (0 to 1, None to clear) handed to `send` only when it changed; `send` says
    /// whether it got through, and one that didn't is sent again next time.
    fn update(&mut self, progress: Option<f64>, send: impl FnOnce(Option<u32>) -> bool) {
        let value = progress.map(|p| (p.clamp(0.0, 1.0) * f64::from(STEPS)).round() as u32);
        if self.0 != Some(value) && send(value) {
            self.0 = Some(value);
        }
    }
}

/// The running downloads' progress on DDM's icon, nothing with None. Called at every tick; only
/// changes reach the system.
pub fn dock_progress(progress: Option<f64>) {
    thread_local! {
        static SHOWN: std::cell::RefCell<Shown> = const { std::cell::RefCell::new(Shown(None)) };
    }
    // While the thread ends the last value may be gone already: nothing left to show then.
    let _ = SHOWN.try_with(|shown| shown.borrow_mut().update(progress, show));
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn show(_value: Option<u32>) -> bool {
    true
}

/// Linux: the launcher interface the docks read (`com.canonical.Unity.LauncherEntry`): a signal
/// naming DDM's desktop entry. Sent from a thread of its own, for a bus that doesn't answer must
/// not hold up the window. When DDM ends, its name on the bus goes and the docks drop the bar.
#[cfg(target_os = "linux")]
fn show(value: Option<u32>) -> bool {
    use std::sync::{OnceLock, mpsc};
    static SENDER: OnceLock<mpsc::Sender<Option<u32>>> = OnceLock::new();
    let sender = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Option<u32>>();
        let started = std::thread::Builder::new()
            .name("dock progress".into())
            .spawn(move || {
                if let Err(e) = linux::send(&rx) {
                    tracing::info!("no progress in the dock: {e}");
                }
                // No bus here: taken and thrown away from now on, not tried at every tick.
                while rx.recv().is_ok() {}
            });
        if let Err(e) = started {
            tracing::warn!("no progress in the dock: {e}");
        }
        tx
    });
    let _ = sender.send(value);
    true
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use zbus::zvariant::Value;

    /// A bar shown is sent again this often, for a dock that started after it.
    const AGAIN: Duration = Duration::from_secs(5);

    /// Sends what comes, the last of several only.
    pub(super) fn send(rx: &Receiver<Option<u32>>) -> zbus::Result<()> {
        let bus = zbus::blocking::Connection::session()?;
        let entry = super::launched_entry(
            std::env::var_os("GIO_LAUNCHED_DESKTOP_FILE").as_deref(),
            std::env::var("GIO_LAUNCHED_DESKTOP_FILE_PID")
                .ok()
                .as_deref(),
            std::process::id(),
        )
        .unwrap_or_else(|| crate::unix::DESKTOP_ENTRY.to_owned());
        let entry = format!("application://{entry}");
        let mut shown: Option<u32> = None;
        loop {
            let mut value = match rx.recv_timeout(AGAIN) {
                Ok(value) => value,
                Err(RecvTimeoutError::Timeout) if shown.is_some() => shown,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            while let Ok(newer) = rx.try_recv() {
                value = newer;
            }
            let part = f64::from(value.unwrap_or(0)) / f64::from(super::STEPS);
            let properties: HashMap<&str, Value<'_>> = HashMap::from([
                ("progress", Value::from(part)),
                ("progress-visible", Value::from(value.is_some())),
            ]);
            bus.emit_signal(
                None::<&str>,
                "/com/canonical/unity/launcherentry/dannexdownloadmanager",
                "com.canonical.Unity.LauncherEntry",
                "Update",
                &(entry.as_str(), properties),
            )?;
            shown = value;
        }
    }
}

/// The desktop entry that started this very process, as GLib's launchers (GNOME's among them) say
/// it: an AppImage manager's copy has a name of its own. Only when `pid` is ours: a terminal
/// opened from the dock passes its own entry on to what runs in it.
#[cfg(any(target_os = "linux", test))]
fn launched_entry(file: Option<&std::ffi::OsStr>, pid: Option<&str>, ours: u32) -> Option<String> {
    if pid?.trim().parse::<u32>().ok()? != ours {
        return None;
    }
    let name = std::path::Path::new(file?).file_name()?.to_str()?;
    let stem = name.strip_suffix(".desktop")?;
    (!stem.is_empty()).then(|| name.to_owned())
}

/// macOS: DDM's Dock icon with a bar along its bottom; with None the plain icon again. AppKit is
/// the main thread's: elsewhere there is nothing to draw.
#[cfg(target_os = "macos")]
fn show(value: Option<u32>) -> bool {
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly as _};
    use objc2_app_kit::{
        NSApplication, NSImageView, NSProgressIndicator, NSProgressIndicatorStyle, NSView,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    type Views = Option<(Retained<NSImageView>, Retained<NSProgressIndicator>)>;
    thread_local! {
        static VIEWS: std::cell::RefCell<Views> = const { std::cell::RefCell::new(None) };
    }
    let Some(main) = MainThreadMarker::new() else {
        return true;
    };
    let app = NSApplication::sharedApplication(main);
    let tile = app.dockTile();
    let Some(value) = value else {
        tile.setContentView(None);
        tile.display();
        return true;
    };
    VIEWS.with_borrow_mut(|views| {
        if views.is_none() {
            let Some(icon) = app.applicationIconImage() else {
                return;
            };
            let size = tile.size();
            let picture = NSImageView::imageViewWithImage(&icon, main);
            picture.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
            // Along the bottom (AppKit counts up from there), inside the icon's margin.
            let place = NSRect::new(
                NSPoint::new(size.width * 0.1, size.height * 0.06),
                NSSize::new(size.width * 0.8, size.height * 0.14),
            );
            let bar = NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(main), place);
            bar.setStyle(NSProgressIndicatorStyle::Bar);
            bar.setIndeterminate(false);
            bar.setMinValue(0.0);
            bar.setMaxValue(f64::from(STEPS));
            picture.addSubview(&bar);
            *views = Some((picture, bar));
        }
        if let Some((picture, bar)) = views.as_ref() {
            bar.setDoubleValue(f64::from(value));
            let picture: &NSView = picture;
            tile.setContentView(Some(picture));
            tile.display();
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    /// Only changes go out, the first value always, and one that didn't get through again.
    #[test]
    fn the_dock_is_told_of_changes_only() {
        let mut shown = Shown::default();
        let mut sent = Vec::new();
        let mut tell = |progress: Option<f64>, through: bool| {
            shown.update(progress, |v| {
                sent.push(v);
                through
            });
        };
        tell(None, true);
        tell(None, true);
        tell(Some(0.25), true);
        tell(Some(0.2501), true);
        tell(Some(0.5), false);
        tell(Some(0.5), true);
        // A size that shrank draws no bar past its end.
        tell(Some(1.7), true);
        tell(None, true);
        assert_eq!(
            sent,
            [None, Some(250), Some(500), Some(500), Some(STEPS), None]
        );
    }

    #[test]
    fn the_entry_that_started_ddm_is_known() {
        let file = OsStr::new("/home/a/.local/share/applications/appimagekit-ddm.desktop");
        assert_eq!(
            launched_entry(Some(file), Some("42"), 42).as_deref(),
            Some("appimagekit-ddm.desktop")
        );
        // Started from a terminal that was itself started from the dock.
        assert_eq!(launched_entry(Some(file), Some("41"), 42), None);
        assert_eq!(launched_entry(Some(file), None, 42), None);
        assert_eq!(
            launched_entry(Some(OsStr::new("/x/.desktop")), Some("42"), 42),
            None
        );
    }
}
