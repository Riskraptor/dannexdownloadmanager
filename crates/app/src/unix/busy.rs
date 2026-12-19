//! `win32::person_busy`'s counterparts: whether the person can use a window now
//! (crate::desk::hold).

use crate::desk::hold::Busy;

/// Linux: the session locked (logind's `LockedHint`, which the desktops' lock screens set), or
/// X11's active window full screen: a game, a film, a presentation. On Wayland that is told only
/// of the programs that run through XWayland (as most games do): Wayland lets no program know of
/// another's windows, so a film full screen in a Wayland program holds nothing, and DDM's
/// windows open as they did before ([`busy_known`]). The desktop's "don't sleep" requests aren't
/// taken for it: music, or a film in a small window, makes them too.
#[cfg(target_os = "linux")]
pub fn person_busy() -> Option<Busy> {
    if linux::locked() {
        return Some(Busy::Away);
    }
    linux::active_full_screen().then_some(Busy::FullScreen)
}

/// macOS opens no window of a program in the background over a full-screen one: it is on a
/// screen (a "space") of its own, and DDM's windows open on the desktop. Nothing to wait for.
#[cfg(not(target_os = "linux"))]
pub fn person_busy() -> Option<Busy> {
    None
}

/// Whether this desktop tells of every program's full screen: Options says so where it doesn't.
pub fn busy_known() -> bool {
    #[cfg(target_os = "linux")]
    return !super::on_wayland();
    #[cfg(not(target_os = "linux"))]
    true
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Once;
    use std::sync::atomic::{AtomicBool, Ordering};

    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    use x11rb::rust_connection::RustConnection;

    static LOCKED: AtomicBool = AtomicBool::new(false);

    /// Whether the session is locked, followed from the first call on a thread of its own (the
    /// bus answers when it likes: never the window's thread waiting for it).
    pub(super) fn locked() -> bool {
        static FOLLOW: Once = Once::new();
        FOLLOW.call_once(|| {
            crate::launch::spawn("session-lock", || {
                if let Err(e) = follow_lock() {
                    tracing::info!("whether the session is locked isn't known: {e}");
                }
            });
        });
        LOCKED.load(Ordering::Relaxed)
    }

    /// logind's word on this person's session: the graphical one (its user's `Display`), else
    /// the one DDM runs in.
    fn follow_lock() -> zbus::Result<()> {
        const LOGIND: &str = "org.freedesktop.login1";
        let conn = zbus::blocking::Connection::system()?;
        let user = zbus::blocking::Proxy::new(
            &conn,
            LOGIND,
            "/org/freedesktop/login1/user/self",
            "org.freedesktop.login1.User",
        )?;
        let shown = user
            .get_property::<(String, zbus::zvariant::OwnedObjectPath)>("Display")
            .ok()
            .map(|(_, path)| path.to_string())
            .filter(|path| path != "/");
        let mut session = None;
        for path in shown.into_iter().chain([
            "/org/freedesktop/login1/session/auto".to_owned(),
            "/org/freedesktop/login1/session/self".to_owned(),
        ]) {
            let proxy =
                zbus::blocking::Proxy::new(&conn, LOGIND, path, "org.freedesktop.login1.Session")?;
            if let Ok(now) = proxy.get_property::<bool>("LockedHint") {
                LOCKED.store(now, Ordering::Relaxed);
                session = Some(proxy);
                break;
            }
        }
        let Some(session) = session else {
            return Err(zbus::Error::Failure("logind has no session".into()));
        };
        for change in session.receive_property_changed::<bool>("LockedHint") {
            LOCKED.store(change.get()?, Ordering::Relaxed);
        }
        Ok(())
    }

    /// The X server's connection for the question below, and the atoms it asks with.
    struct X11 {
        conn: RustConnection,
        root: u32,
        active: u32,
        state: u32,
        full: u32,
    }

    /// Whether the X server's active window is full screen (EWMH); false without an X server.
    pub(super) fn active_full_screen() -> bool {
        // Not tried yet: None; no X server: Some(None).
        static KEPT: std::sync::Mutex<Option<Option<X11>>> = std::sync::Mutex::new(None);
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            return false;
        }
        let Ok(mut kept) = KEPT.lock() else {
            return false;
        };
        let Some(x) = kept.get_or_insert_with(|| connect().ok()) else {
            return false;
        };
        match ask(x) {
            Ok(full) => full,
            Err(_) => {
                // A window gone between the two questions, or the connection lost: asked again
                // next time, over a new one.
                *kept = None;
                false
            }
        }
    }

    type Answer<T> = Result<T, Box<dyn std::error::Error>>;

    fn connect() -> Answer<X11> {
        let (conn, screen) = RustConnection::connect(None)?;
        let atom =
            |name: &[u8]| -> Answer<u32> { Ok(conn.intern_atom(false, name)?.reply()?.atom) };
        let (active, state, full) = (
            atom(b"_NET_ACTIVE_WINDOW")?,
            atom(b"_NET_WM_STATE")?,
            atom(b"_NET_WM_STATE_FULLSCREEN")?,
        );
        let root = conn
            .setup()
            .roots
            .get(screen)
            .map(|s| s.root)
            .ok_or("no such screen")?;
        Ok(X11 {
            conn,
            root,
            active,
            state,
            full,
        })
    }

    fn ask(x: &X11) -> Answer<bool> {
        let active = x
            .conn
            .get_property(false, x.root, x.active, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        let Some(window) = active
            .value32()
            .and_then(|mut v| v.next())
            .filter(|w| *w != x11rb::NONE)
        else {
            return Ok(false);
        };
        let state = x
            .conn
            .get_property(false, window, x.state, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        Ok(state.value32().is_some_and(|mut v| v.any(|a| a == x.full)))
    }
}
