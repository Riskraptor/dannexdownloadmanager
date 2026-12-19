//! What DDM's look follows in Windows: the apps' and the taskbar's light or dark mode, the accent
//! and a contrast theme's colours. Read on a thread of its own, as Windows can take its time to
//! answer (a busy registry, a program hooking it) and the window stood still for as long. The
//! window takes the last answer; a new one is read when Windows says that something changed, and
//! while the window is drawn, every 2 s as before for what Windows tells nobody.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
};

use super::*;

/// The longest the window waits for the first answer, once, as it starts: it opens in the right
/// mode at once. Light, with no accent, until an answer comes.
const FIRST_WAIT: Duration = Duration::from_millis(500);

/// Asked again within this time, the last answer does (several ask in one frame).
const FRESH: Duration = Duration::from_secs(1);

const LOOK_SUBCLASS: usize = 0xdd4c;

/// What Windows says about the look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemLook {
    /// The apps' mode.
    pub dark: bool,
    /// The taskbar's.
    pub taskbar_light: bool,
    pub accent: Option<[[u8; 3]; 7]>,
    /// The colours of the contrast theme that is on ([`high_contrast_colors`]).
    pub contrast: Option<[egui::Color32; 6]>,
}

impl SystemLook {
    fn read() -> Self {
        SystemLook {
            dark: apps_use_dark(),
            taskbar_light: taskbar_light(),
            accent: accent_palette(),
            contrast: high_contrast_colors(),
        }
    }
}

static LOOK: LazyLock<Reading<SystemLook>> = LazyLock::new(Reading::default);

/// The window drawn again when the look changed.
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

fn read_again(unless_within: Duration) {
    LOOK.ask(unless_within, SystemLook::read, || {
        if let Some(ctx) = WINDOW.get() {
            ctx.request_repaint();
        }
    });
}

/// What Windows said last, read again beside the window. Waits only the first time
/// ([`FIRST_WAIT`] at most).
pub fn system_look(ctx: &egui::Context) -> SystemLook {
    static WAITED: AtomicBool = AtomicBool::new(false);
    let _ = WINDOW.set(ctx.clone());
    read_again(FRESH);
    let wait = if WAITED.swap(true, Ordering::Relaxed) {
        Duration::ZERO
    } else {
        FIRST_WAIT
    };
    LOOK.latest(wait).unwrap_or_default()
}

/// How many times the answer changed.
pub fn look_changes() -> u64 {
    LOOK.lock().changes
}

/// From now on what Windows tells its windows about a new look is heard, by the main window, shown
/// or in the notification area: DDM opens from there in the mode Windows is in. Call it on its
/// thread, once it is known ([`set_main_window`]).
pub fn watch_look(ctx: &egui::Context) {
    let _ = WINDOW.set(ctx.clone());
    let main = MAIN_WINDOW.load(Ordering::Relaxed) as HWND;
    if !main.is_null() {
        // SAFETY: the main window, made on this thread; the procedure lives as long as the
        // program.
        unsafe { SetWindowSubclass(main, Some(look_proc), LOOK_SUBCLASS, 0) };
    }
}

/// Whether `msg` says that something of the look may have changed. Windows sends the first for the
/// modes and the accent, the others with a contrast theme.
fn tells_of_the_look(msg: u32) -> bool {
    matches!(
        msg,
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED
    )
}

unsafe extern "system" fn look_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if tells_of_the_look(msg) {
        read_again(Duration::ZERO);
    }
    // SAFETY: the subclass's own arguments, passed on.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// A value read on a thread of its own each time it is asked for, one read at a time: nobody who
/// asks waits for it, and a read that never ends holds up nothing but the next.
struct Reading<T> {
    shared: Arc<(Mutex<State<T>>, Condvar)>,
}

struct State<T> {
    /// How many times it was asked for, and when last.
    asked: u64,
    asked_at: Option<Instant>,
    /// A thread reads it, again while it is asked for meanwhile.
    running: bool,
    latest: Option<T>,
    changes: u64,
}

impl<T> Default for Reading<T> {
    fn default() -> Self {
        let state = State {
            asked: 0,
            asked_at: None,
            running: false,
            latest: None,
            changes: 0,
        };
        Reading {
            shared: Arc::new((Mutex::new(state), Condvar::new())),
        }
    }
}

fn held<T>(state: &Mutex<State<T>>) -> MutexGuard<'_, State<T>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Reading<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        held(&self.shared.0)
    }
}

impl<T: Copy + PartialEq + Send + 'static> Reading<T> {
    /// Have it read (`read`), unless it was asked for within the time given; `changed` is told,
    /// on that thread, of an answer other than the last. Never waits.
    fn ask(
        &self,
        unless_within: Duration,
        read: impl Fn() -> T + Send + 'static,
        changed: impl Fn() + Send + 'static,
    ) {
        {
            let mut s = self.lock();
            if s.asked_at.is_some_and(|at| at.elapsed() < unless_within) {
                return;
            }
            s.asked += 1;
            s.asked_at = Some(Instant::now());
            if std::mem::replace(&mut s.running, true) {
                return;
            }
        }
        let (theirs, unstarted) = (self.shared.clone(), self.shared.clone());
        let job = move || {
            loop {
                let round = held(&theirs.0).asked;
                let value = read();
                let (news, done) = {
                    let mut s = held(&theirs.0);
                    let news = s.latest != Some(value);
                    if news {
                        s.latest = Some(value);
                        s.changes += 1;
                    }
                    // Asked for during the read: what it read may be older than that.
                    let done = s.asked == round;
                    s.running = !done;
                    (news, done)
                };
                theirs.1.notify_all();
                if news {
                    changed();
                }
                if done {
                    return;
                }
            }
        };
        // No thread to be had: asked again next time.
        crate::launch::spawn_else("system look", job, move || {
            held(&unstarted.0).running = false;
        });
    }

    /// The last answer; with none yet, the first, waited for at most `wait`.
    fn latest(&self, wait: Duration) -> Option<T> {
        let s = self.lock();
        if s.latest.is_some() || wait.is_zero() {
            return s.latest;
        }
        let (s, _) = self
            .shared
            .1
            .wait_timeout_while(s, wait, |s| s.latest.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        s.latest
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, AtomicUsize};

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    fn until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < LONG, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A registry that doesn't answer: the window goes on with what it was told last, and has the
    /// answer once it comes.
    #[test]
    fn nobody_waits_for_a_slow_answer() {
        let reading = Reading::default();
        let (go, wait) = std::sync::mpsc::channel::<u32>();
        let wait = Mutex::new(wait);
        let slow = move || wait.lock().unwrap().recv().unwrap_or(0);
        let start = Instant::now();
        reading.ask(Duration::ZERO, slow, || ());
        assert_eq!(reading.latest(Duration::ZERO), None);
        assert_eq!(reading.latest(Duration::from_millis(50)), None);
        // Asked for again and again meanwhile: no second read beside it.
        for _ in 0..100 {
            reading.ask(Duration::ZERO, || unreachable!("one at a time"), || ());
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        go.send(7).unwrap();
        assert_eq!(reading.latest(LONG), Some(7));
        // It was asked for during the read, so it is read once more.
        go.send(8).unwrap();
        until("not read again", || {
            reading.latest(Duration::ZERO) == Some(8)
        });
        until("still running", || !reading.lock().running);
    }

    /// Told of a change only when there is one, and asked within a second of the last time, not
    /// read again.
    #[test]
    fn only_a_new_answer_is_news() {
        let reading = Reading::default();
        let says = Arc::new(AtomicU32::new(1));
        let (reads, news) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let ask = |unless_within| {
            let (says, reads, news) = (says.clone(), reads.clone(), news.clone());
            let read = move || {
                reads.fetch_add(1, Ordering::SeqCst);
                says.load(Ordering::SeqCst)
            };
            reading.ask(unless_within, read, move || {
                news.fetch_add(1, Ordering::SeqCst);
            });
        };
        let count = |n: &AtomicUsize| n.load(Ordering::SeqCst);
        ask(Duration::ZERO);
        until("no first answer", || count(&news) == 1);
        until("still running", || !reading.lock().running);
        ask(LONG);
        assert_eq!(count(&reads), 1, "asked a moment ago");
        ask(Duration::ZERO);
        until("not read again", || count(&reads) == 2);
        until("still running", || !reading.lock().running);
        assert_eq!((count(&news), reading.lock().changes), (1, 1), "the same");
        says.store(2, Ordering::SeqCst);
        ask(Duration::ZERO);
        until("no news", || count(&news) == 2);
        assert_eq!(reading.latest(Duration::ZERO), Some(2));
        assert_eq!(reading.lock().changes, 2);
    }

    /// Windows' own word that the look changed, sent to a hidden window as to the main one: what
    /// it says is read, and is what it says when asked on the spot.
    #[test]
    fn a_word_from_windows_has_the_look_read() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, SendMessageW, WM_TIMER,
        };
        assert!(!tells_of_the_look(WM_TIMER));
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a window of a system class that only takes messages, on this thread, destroyed
        // below; the messages carry no pointer.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            SetWindowSubclass(hwnd, Some(look_proc), LOOK_SUBCLASS, 0);
            let asked = || LOOK.lock().asked;
            for msg in [WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED] {
                let before = asked();
                SendMessageW(hwnd, msg, 0, 0);
                assert!(asked() > before, "{msg:#x} not heard");
            }
            DestroyWindow(hwnd);
        }
        assert_eq!(LOOK.latest(LONG), Some(SystemLook::read()));
        assert!(look_changes() >= 1);
    }
}
