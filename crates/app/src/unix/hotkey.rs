//! The keys that show or hide DDM (crate::hotkey), asked of X11 (a grab on the root window) or of
//! macOS (Carbon's hot keys, which need no permission). Wayland lets no program hear keys pressed
//! in another one: `Heard::Never`, and the window that asks for them says what to do there.

#[cfg(target_os = "linux")]
pub use linux::Hotkey;
#[cfg(target_os = "macos")]
pub use macos::Hotkey;

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use egui::Key;
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::rust_connection::RustConnection;

    use crate::hotkey::{Heard, Keys, Line};

    /// How often its thread looks for them (and for its end).
    const LOOK: Duration = Duration::from_millis(60);

    /// The keys, until this is dropped.
    pub struct Hotkey {
        gone: Arc<AtomicBool>,
    }

    impl Hotkey {
        pub fn new(keys: Keys, line: Line) -> Option<Hotkey> {
            // XWayland gets the keys only while a window of its own has the focus.
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                line.answer(Heard::Never);
                return None;
            }
            let gone = Arc::new(AtomicBool::new(false));
            let its = gone.clone();
            crate::launch::spawn("show-key", move || {
                if let Err(e) = listen(keys, &line, &its) {
                    tracing::warn!("keys that show DDM: {e}");
                    line.answer(Heard::Never);
                }
            });
            Some(Hotkey { gone })
        }
    }

    impl Drop for Hotkey {
        fn drop(&mut self) {
            self.gone.store(true, Ordering::SeqCst);
        }
    }

    /// With Caps Lock and Num Lock on or off: X11 counts them as keys held.
    const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, (1 << 1) | (1 << 4)];

    fn listen(
        keys: Keys,
        line: &Line,
        gone: &AtomicBool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (conn, screen) = RustConnection::connect(None)?;
        let root = conn.setup().roots.get(screen).ok_or("no screen")?.root;
        let (low, high) = (conn.setup().min_keycode, conn.setup().max_keycode);
        let count = high.saturating_sub(low).saturating_add(1);
        let map = conn.get_keyboard_mapping(low, count)?.reply()?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let wanted = symbol(keys.key);
        // The key by its first symbol, as it is without Shift; on a keyboard without Latin
        // letters, by any.
        let mut all = map.keysyms.chunks(per);
        let at = all
            .clone()
            .position(|symbols| symbols.first() == Some(&wanted))
            .or_else(|| all.position(|symbols| symbols.contains(&wanted)))
            .ok_or("no such key on this keyboard")?;
        let code = low.saturating_add(u8::try_from(at)?);
        let mut given = true;
        for locks in LOCKS {
            let held = ModMask::from(held(keys) | locks);
            let asked = conn.grab_key(true, root, held, code, GrabMode::ASYNC, GrabMode::ASYNC)?;
            given &= asked.check().is_ok();
        }
        tracing::info!("keys that show DDM: {} (given: {given})", keys.saved());
        line.answer(if given { Heard::Yes } else { Heard::Taken });
        // The grabs end with the connection.
        while given && !gone.load(Ordering::SeqCst) {
            while let Some(event) = conn.poll_for_event()? {
                if matches!(event, Event::KeyPress(_)) {
                    line.press();
                }
            }
            std::thread::sleep(LOOK);
        }
        Ok(())
    }

    /// Shift, Control and Alt (Mod1), as X11 numbers them.
    pub(super) fn held(keys: Keys) -> u16 {
        u16::from(keys.shift) | (u16::from(keys.ctrl) << 2) | (u16::from(keys.alt) << 3)
    }

    /// The keysym of a key `crate::hotkey` knows (X11's `keysymdef.h`): a small letter's or a
    /// digit's is its character.
    pub(super) fn symbol(key: Key) -> u32 {
        if let Some(c) = crate::hotkey::letter(key).or(crate::hotkey::digit(key)) {
            return u32::from(c.to_ascii_lowercase());
        }
        if let Some(n) = crate::hotkey::function(key) {
            return 0xffbe + u32::from(n) - 1;
        }
        match key {
            Key::Space => 0x20,
            Key::Insert => 0xff63,
            Key::Home => 0xff50,
            Key::ArrowLeft => 0xff51,
            Key::ArrowUp => 0xff52,
            Key::ArrowRight => 0xff53,
            Key::ArrowDown => 0xff54,
            Key::PageUp => 0xff55,
            Key::PageDown => 0xff56,
            Key::End => 0xff57,
            _ => 0,
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    use std::ffi::c_void;

    use egui::Key;

    use crate::hotkey::{Heard, Keys, Line};

    #[repr(C)]
    struct EventType {
        class: u32,
        kind: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct HotKeyId {
        signature: u32,
        id: u32,
    }

    type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    // Carbon's event manager (CarbonEvents.h): still the one way that needs no permission.
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(
            target: *mut c_void,
            handler: Handler,
            count: usize,
            types: *const EventType,
            data: *mut c_void,
            out: *mut *mut c_void,
        ) -> i32;
        fn RemoveEventHandler(handler: *mut c_void) -> i32;
        fn RegisterEventHotKey(
            code: u32,
            modifiers: u32,
            id: HotKeyId,
            target: *mut c_void,
            options: u32,
            out: *mut *mut c_void,
        ) -> i32;
        fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    }

    /// The keys, until this is dropped.
    pub struct Hotkey {
        key: *mut c_void,
        handler: *mut c_void,
        /// What the handler is given: freed after it is gone.
        line: *mut Line,
    }

    unsafe extern "C" fn pressed(_: *mut c_void, _: *mut c_void, line: *mut c_void) -> i32 {
        // SAFETY: the line `Hotkey` keeps until the handler is removed.
        if let Some(line) = unsafe { line.cast::<Line>().as_ref() } {
            line.press();
        }
        0
    }

    impl Hotkey {
        /// On the window's thread, as macOS' events are.
        pub fn new(keys: Keys, line: Line) -> Option<Hotkey> {
            let kinds = EventType {
                class: u32::from_be_bytes(*b"keyb"),
                // kEventHotKeyPressed
                kind: 5,
            };
            let id = HotKeyId {
                signature: u32::from_be_bytes(*b"DDMk"),
                id: 1,
            };
            let answer = line.clone();
            let mut this = Hotkey {
                key: std::ptr::null_mut(),
                handler: std::ptr::null_mut(),
                line: Box::into_raw(Box::new(line)),
            };
            // SAFETY: the calls as CarbonEvents.h gives them; `kinds` is read in the call only, and
            // `this.line` lives until the handler is removed (`Drop`).
            let given = unsafe {
                let target = GetApplicationEventTarget();
                InstallEventHandler(
                    target,
                    pressed,
                    1,
                    &kinds,
                    this.line.cast(),
                    &mut this.handler,
                ) == 0
                    && RegisterEventHotKey(code(keys.key), held(keys), id, target, 0, &mut this.key)
                        == 0
            };
            tracing::info!("keys that show DDM: {} (given: {given})", keys.saved());
            answer.answer(if given { Heard::Yes } else { Heard::Taken });
            given.then_some(this)
        }
    }

    impl Drop for Hotkey {
        fn drop(&mut self) {
            // SAFETY: what `new` was given, each once; the line after the handler that reads it.
            unsafe {
                if !self.key.is_null() {
                    UnregisterEventHotKey(self.key);
                }
                if !self.handler.is_null() {
                    RemoveEventHandler(self.handler);
                }
                drop(Box::from_raw(self.line));
            }
        }
    }

    /// cmdKey, shiftKey, optionKey and controlKey (Events.h).
    pub(super) fn held(keys: Keys) -> u32 {
        (u32::from(keys.cmd) << 8)
            | (u32::from(keys.shift) << 9)
            | (u32::from(keys.alt) << 11)
            | (u32::from(keys.ctrl) << 12)
    }

    /// The `kVK_*` of a key `crate::hotkey` knows (HIToolbox's Events.h): where it is on the
    /// keyboard.
    pub(super) fn code(key: Key) -> u32 {
        const LETTERS: [u32; 26] = [
            0x00, 0x0b, 0x08, 0x02, 0x0e, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2e, 0x2d,
            0x1f, 0x23, 0x0c, 0x0f, 0x01, 0x11, 0x20, 0x09, 0x0d, 0x07, 0x10, 0x06,
        ];
        const DIGITS: [u32; 10] = [0x1d, 0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];
        const FUNCTIONS: [u32; 20] = [
            0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b,
            0x71, 0x6a, 0x40, 0x4f, 0x50, 0x5a,
        ];
        /// No key has it: the system refuses it, which is told.
        const NONE: u32 = 0xffff;
        if let Some(c) = crate::hotkey::letter(key) {
            return LETTERS[usize::from(c - b'A')];
        }
        if let Some(c) = crate::hotkey::digit(key) {
            return DIGITS[usize::from(c - b'0')];
        }
        if let Some(n) = crate::hotkey::function(key) {
            return FUNCTIONS.get(usize::from(n) - 1).copied().unwrap_or(NONE);
        }
        match key {
            Key::Space => 0x31,
            Key::Home => 0x73,
            Key::End => 0x77,
            Key::PageUp => 0x74,
            Key::PageDown => 0x79,
            Key::ArrowLeft => 0x7b,
            Key::ArrowRight => 0x7c,
            Key::ArrowDown => 0x7d,
            Key::ArrowUp => 0x7e,
            _ => NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::hotkey::Keys;

    #[test]
    fn keys_as_the_system_numbers_them() {
        let keys = Keys::parse("Ctrl+Alt+D").unwrap();
        let nine = Keys::parse("Ctrl+Shift+F9").unwrap();
        #[cfg(target_os = "linux")]
        {
            use super::linux::{held, symbol};
            assert_eq!((held(keys), symbol(keys.key)), (0b1100, 0x64));
            assert_eq!((held(nine), symbol(nine.key)), (0b101, 0xffc6));
        }
        #[cfg(target_os = "macos")]
        {
            use super::macos::{code, held};
            assert_eq!((held(keys), code(keys.key)), (0x1800, 0x02));
            assert_eq!((held(nine), code(nine.key)), (0x1200, 0x65));
        }
    }
}
