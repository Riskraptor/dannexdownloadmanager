//! The keys that show or hide DDM (crate::hotkey), asked of Windows with `RegisterHotKey`. They are
//! told to the thread that asked, in its messages: a thread of its own, which waits there.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::Key;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as keyboard;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

use crate::hotkey::{Heard, Keys, Line};

/// DDM may have let the same keys go just now, on another thread: asked for again this often, a
/// tenth of a second apart, before another program is said to have them.
const TRIES: u32 = 8;

/// The keys, until this is dropped.
pub struct Hotkey {
    /// The thread's id once it has messages; taken away as this goes.
    thread: Arc<Mutex<State>>,
}

enum State {
    Starting,
    Listening(u32),
    Gone,
}

impl Hotkey {
    pub fn new(keys: Keys, line: Line) -> Option<Hotkey> {
        let thread = Arc::new(Mutex::new(State::Starting));
        let its = thread.clone();
        crate::launch::spawn("show-key", move || listen(keys, &line, &its));
        Some(Hotkey { thread })
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        let Ok(mut state) = self.thread.lock() else {
            return;
        };
        if let State::Listening(id) = std::mem::replace(&mut *state, State::Gone) {
            // SAFETY: a plain call. The thread is still there: it leaves `Listening` under this
            // lock before it ends.
            unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
        }
    }
}

fn listen(keys: Keys, line: &Line, state: &Mutex<State>) {
    // SAFETY: `MSG` is plain data the calls fill; a null window means this thread's own messages,
    // and the first look makes the thread's queue, before its id is told.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        {
            let Ok(mut state) = state.lock() else { return };
            if matches!(*state, State::Gone) {
                return;
            }
            *state = State::Listening(GetCurrentThreadId());
        }
        let mut got = false;
        for again in 0..TRIES {
            if again > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            if state.lock().is_ok_and(|s| matches!(*s, State::Gone)) {
                return;
            }
            got =
                keyboard::RegisterHotKey(std::ptr::null_mut(), 1, held(keys), code(keys.key)) != 0;
            if got {
                break;
            }
        }
        tracing::info!("keys that show DDM: {} (given: {got})", keys.saved());
        line.answer(if got { Heard::Yes } else { Heard::Taken });
        if got {
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    line.press();
                }
            }
            keyboard::UnregisterHotKey(std::ptr::null_mut(), 1);
        }
    }
    if let Ok(mut state) = state.lock() {
        *state = State::Gone;
    }
}

/// `MOD_*`; held down, they count once.
fn held(keys: Keys) -> u32 {
    let mut all = keyboard::MOD_NOREPEAT;
    for (on, flag) in [
        (keys.ctrl, keyboard::MOD_CONTROL),
        (keys.alt, keyboard::MOD_ALT),
        (keys.shift, keyboard::MOD_SHIFT),
        (keys.cmd, keyboard::MOD_WIN),
    ] {
        if on {
            all |= flag;
        }
    }
    all
}

/// The `VK_*` of a key `crate::hotkey` knows: a letter's or a digit's is its character.
fn code(key: Key) -> u32 {
    if let Some(c) = crate::hotkey::letter(key).or(crate::hotkey::digit(key)) {
        return u32::from(c);
    }
    if let Some(n) = crate::hotkey::function(key) {
        return u32::from(keyboard::VK_F1) + u32::from(n) - 1;
    }
    u32::from(match key {
        Key::Space => keyboard::VK_SPACE,
        Key::Insert => keyboard::VK_INSERT,
        Key::Home => keyboard::VK_HOME,
        Key::End => keyboard::VK_END,
        Key::PageUp => keyboard::VK_PRIOR,
        Key::PageDown => keyboard::VK_NEXT,
        Key::ArrowUp => keyboard::VK_UP,
        Key::ArrowDown => keyboard::VK_DOWN,
        Key::ArrowLeft => keyboard::VK_LEFT,
        Key::ArrowRight => keyboard::VK_RIGHT,
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_as_windows_numbers_them() {
        let keys = Keys::parse("Ctrl+Alt+D").unwrap();
        assert_eq!(code(keys.key), 0x44);
        assert_eq!(held(keys), 0x4003);
        assert_eq!(code(Key::F9), 0x78);
        assert_eq!(code(Key::Num7), 0x37);
        assert_eq!(code(Key::PageDown), 0x22);
    }

    /// Asked of Windows for a moment (keys no keyboard has): heard, held against a second asker,
    /// and free again once let go.
    #[test]
    fn the_keys_are_heard_and_let_go() {
        let keys = Keys::parse("Ctrl+Alt+Shift+F24").unwrap();
        let ctx = egui::Context::default();
        let ask = || {
            let line = Line::new(&ctx);
            let asked = Hotkey::new(keys, line.clone()).unwrap();
            let since = std::time::Instant::now();
            while line.heard() == Heard::Asking && since.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(10));
            }
            (asked, line)
        };
        let (first, line) = ask();
        if line.heard() != Heard::Yes {
            eprintln!("Windows gives no keys in this session: not checked");
            return;
        }
        let State::Listening(id) = *first.thread.lock().unwrap() else {
            panic!("not listening");
        };
        // SAFETY: a plain call to a thread that waits for messages.
        unsafe { PostThreadMessageW(id, WM_HOTKEY, 1, 0) };
        let since = std::time::Instant::now();
        while !line.pressed() {
            assert!(since.elapsed() < Duration::from_secs(10), "never heard");
            std::thread::sleep(Duration::from_millis(10));
        }
        let (second, line) = ask();
        assert_eq!(line.heard(), Heard::Taken);
        drop((first, second));
        let (_third, line) = ask();
        assert_eq!(line.heard(), Heard::Yes);
    }
}
