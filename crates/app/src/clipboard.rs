//! The clipboard's text, read off the window's thread (#418, #661). A read waits for the program
//! that owns the clipboard: on X11 (and Wayland, through XWayland) until it answers or a time
//! limit runs out, on Windows until a program that hands its copy over late does so, which a
//! hung program never does. Read on the window's thread, that wait froze the window.
//!
//! One thread reads, for everyone: the clipboard monitor, a text box's Paste and the dialogs
//! that open with a copied link ([`Prefill`]) ask ([`ask`]) and take the answer on a later
//! frame ([`answer`]); the window is woken when it comes. A read that never answers holds up
//! nothing but the next read.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

/// One ask for the clipboard's text, answered by a read that starts after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask(u64);

/// What one read of the clipboard found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The text on it; None: nothing, or no text.
    Holds(Option<String>),
    /// It couldn't be read: another program held it. Not the same as nothing on it: taken for
    /// that, the link still there was "new" at the next look, and offered again.
    Unread,
}

impl From<Option<String>> for Found {
    fn from(text: Option<String>) -> Self {
        Found::Holds(text)
    }
}

/// How often, and how far apart, a read someone waits for is tried again while another program
/// holds the clipboard (a moment, as a rule).
const TRIES: u32 = 5;
const TRY_AGAIN: std::time::Duration = std::time::Duration::from_millis(40);

/// The thread that reads the clipboard when asked, one read at a time. Asks made while a read is
/// under way are answered together by the next one.
pub struct Reader {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    asked: Condvar,
}

#[derive(Default)]
struct State {
    /// The newest ask, and the newest one a read has answered.
    asked: u64,
    answered: u64,
    /// The newest ask whose answer wakes the window ([`Reader::ask`]; the monitor's own looks
    /// don't).
    waking: u64,
    /// What the last read that could be made found, and how many of those there have been.
    text: Option<String>,
    reads: u64,
    /// The last one couldn't be made ([`Found::Unread`]).
    unread: bool,
    /// Someone asked while it couldn't be read: the window is woken once it can be.
    owed: bool,
    /// The clipboard monitor is on: the reader looks every second by itself.
    monitor: bool,
    closed: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How often the clipboard monitor looks ([`Reader::monitor`]).
const MONITOR_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

impl Reader {
    /// `read` reads the clipboard (it may wait, for ever); `wake` is told when an answer has
    /// come (the window takes it on its next frame).
    pub fn new<F: Into<Found>>(
        read: impl Fn() -> F + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        Self::with_monitor_every(read, wake, MONITOR_EVERY)
    }

    /// [`Reader::new`] whose monitor looks every `every` (a test's, quicker).
    fn with_monitor_every<F: Into<Found>>(
        read: impl Fn() -> F + Send + 'static,
        wake: impl Fn() + Send + 'static,
        every: std::time::Duration,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            asked: Condvar::new(),
        });
        let worker = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("clipboard read".into())
            .spawn(move || {
                loop {
                    let (ask, wake_asked, before) = {
                        let mut s = worker.lock();
                        loop {
                            if s.closed {
                                return;
                            }
                            if s.asked != s.answered {
                                break;
                            }
                            if !s.monitor {
                                s = worker.asked.wait(s).unwrap_or_else(PoisonError::into_inner);
                                continue;
                            }
                            let (g, waited) = worker
                                .asked
                                .wait_timeout(s, every)
                                .unwrap_or_else(PoisonError::into_inner);
                            s = g;
                            // The monitor's own look: asked by nobody, so nobody is woken
                            // unless the text changed.
                            if waited.timed_out() && s.monitor && s.asked == s.answered {
                                s.asked += 1;
                                break;
                            }
                        }
                        (s.asked, s.waking > s.answered, s.text.clone())
                    };
                    // Not under the lock: an ask is never held up by the read under way.
                    let mut found = read().into();
                    for _ in 1..TRIES {
                        if found != Found::Unread || !wake_asked {
                            break;
                        }
                        std::thread::sleep(TRY_AGAIN);
                        found = read().into();
                    }
                    let changed = match &found {
                        Found::Holds(text) => *text != before,
                        Found::Unread => false,
                    };
                    let owed = {
                        let mut s = worker.lock();
                        s.unread = found == Found::Unread;
                        let owed = s.owed && !s.unread;
                        s.owed = s.unread && (s.owed || wake_asked);
                        if let Found::Holds(text) = found {
                            s.text = text;
                            s.reads += 1;
                        }
                        s.answered = ask;
                        owed
                    };
                    // The window is woken for an answer someone waits for, or for news: a look
                    // of the monitor's that found the same text costs it no frame (it woke the
                    // window twice a second for nothing, MDM_FRAME_STATS).
                    if wake_asked || changed || owed {
                        wake();
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("clipboard: no thread to read it ({e}), it is not read");
        }
        Reader { shared }
    }

    /// Ask for the clipboard's text, at once (never waits for a read); the window is woken when
    /// the answer comes.
    pub fn ask(&self) -> Ask {
        let mut s = self.shared.lock();
        s.asked += 1;
        s.waking = s.asked;
        self.shared.asked.notify_one();
        Ask(s.asked)
    }

    /// The clipboard monitor (Options → General → "Offer to download links copied to the
    /// clipboard"): while on, the reader looks every second by itself and wakes the window only
    /// when the text changed ([`Reader::last_read`] has it); the window needs no frames of its
    /// own to look.
    pub fn monitor(&self, on: bool) {
        let mut s = self.shared.lock();
        if s.monitor != on {
            s.monitor = on;
            self.shared.asked.notify_one();
        }
    }

    /// What the last read found, once there has been one (Some(None): no text).
    pub fn last_read(&self) -> Option<Option<String>> {
        let s = self.shared.lock();
        (s.reads > 0).then(|| s.text.clone())
    }

    /// What a read started after `ask` found; None while it hasn't answered.
    pub fn found(&self, ask: Ask) -> Option<Found> {
        let s = self.shared.lock();
        (s.answered >= ask.0).then(|| {
            if s.unread {
                Found::Unread
            } else {
                Found::Holds(s.text.clone())
            }
        })
    }

    /// The clipboard's text once a read started after `ask` has answered (None inside: no
    /// text, or it couldn't be read); None while it hasn't.
    pub fn answer(&self, ask: Ask) -> Option<Option<String>> {
        self.found(ask).map(|found| match found {
            Found::Holds(text) => text,
            Found::Unread => None,
        })
    }

    /// What the last read found (None: no text, or nothing read yet).
    pub fn latest(&self) -> Option<String> {
        self.shared.lock().text.clone()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.asked.notify_one();
    }
}

/// The window woken when an answer comes (set once the window exists).
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

/// Tests only: in an off-screen run (`MDM_OFFSCREEN`), the text of this file stands in for the
/// clipboard, so a test never reads (nor depends on) the person's own.
const TEST_CLIPBOARD: &str = "MDM_TEST_CLIPBOARD";

/// The system clipboard's text ([`crate::clipboard_text`]), or a test's file ([`TEST_CLIPBOARD`]).
fn read_clipboard() -> Found {
    match std::env::var_os(TEST_CLIPBOARD).filter(|f| !f.is_empty() && crate::offscreen()) {
        Some(file) => Found::Holds(std::fs::read_to_string(file).ok()),
        None => crate::clipboard_text(),
    }
}

/// DDM's reader, of the system clipboard ([`read_clipboard`]); started at its first ask.
fn reader() -> &'static Reader {
    static READER: OnceLock<Reader> = OnceLock::new();
    READER.get_or_init(|| {
        Reader::new(read_clipboard, || {
            // A pass of the main window's UI, which draws the dialogs, even minimized.
            if let Some(ctx) = WINDOW.get() {
                ctx.request_ui_pass(egui::ViewportId::ROOT);
            }
        })
    })
}

/// The window to wake when a read answers.
pub fn wake(ctx: &egui::Context) {
    let _ = WINDOW.set(ctx.clone());
}

/// [`Reader::ask`] of the system clipboard.
pub fn ask() -> Ask {
    reader().ask()
}

/// [`Reader::found`] of the system clipboard.
pub fn found(ask: Ask) -> Option<Found> {
    reader().found(ask)
}

/// [`Reader::answer`] of the system clipboard.
pub fn answer(ask: Ask) -> Option<Option<String>> {
    reader().answer(ask)
}

/// [`Reader::latest`] of the system clipboard.
pub fn latest() -> Option<String> {
    reader().latest()
}

/// [`Reader::monitor`] of the system clipboard.
pub fn monitor(on: bool) {
    reader().monitor(on);
}

/// [`Reader::last_read`] of the system clipboard.
pub fn last_read() -> Option<Option<String>> {
    reader().last_read()
}

/// A dialog's box filled from the clipboard as it opens (Add URL, Batch download, Add torrent,
/// Download video): asked when the dialog opens, and the text handed over once, on the frame
/// its answer comes. The dialog fills its box then if the user hasn't typed in it.
#[derive(Default)]
pub struct Prefill(Option<(Ask, &'static Reader)>);

impl Prefill {
    /// Ask the system clipboard now.
    pub fn ask() -> Self {
        Self::ask_of(reader())
    }

    /// Ask `reader` now (a test's).
    pub fn ask_of(reader: &'static Reader) -> Self {
        Prefill(Some((reader.ask(), reader)))
    }

    /// Whether the answer is still to come.
    pub fn pending(&self) -> bool {
        self.0.is_some()
    }

    /// The clipboard's text, on the frame it comes, once (None before and after; and when the
    /// clipboard holds no text).
    pub fn take(&mut self) -> Option<String> {
        let (ask, reader) = self.0?;
        let got = reader.answer(ask)?;
        self.0 = None;
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Wait (at most 5 s) for `ask`'s answer.
    fn wait(r: &Reader, ask: Ask) -> Option<Option<String>> {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Some(got) = r.answer(ask) {
                return Some(got);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    /// #418, #661: a clipboard owner that never answers holds up no frame: asking, looking for
    /// the answer, the last text and a dialog's prefill all return at once, the answer just
    /// isn't there. When the owner answers at last, the window is woken and the text taken.
    #[test]
    fn a_clipboard_owner_that_never_answers_holds_up_no_frame() {
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let stuck = Mutex::new(stuck);
        let (woke, woken) = std::sync::mpsc::channel::<()>();
        let r: &'static Reader = Box::leak(Box::new(Reader::new(
            move || {
                let _ = stuck.lock().unwrap().recv();
                Some("https://late.example/a.zip".to_owned())
            },
            move || {
                let _ = woke.send(());
            },
        )));
        let started = Instant::now();
        let first = r.ask();
        let mut prefill = Prefill::ask_of(r);
        for _ in 0..1000 {
            assert_eq!(r.answer(first), None);
            assert_eq!(prefill.take(), None);
            assert_eq!(r.latest(), None);
            // A text box's menu asks each time it opens: no second thread, no wait.
            let _ = r.ask();
        }
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "{:?} for 1000 frames",
            started.elapsed()
        );
        assert!(woken.try_recv().is_err(), "no answer, no wake");
        // The owner answers at last (and every read after it at once).
        drop(release);
        assert_eq!(
            wait(r, first),
            Some(Some("https://late.example/a.zip".into()))
        );
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        // The asks made meanwhile are answered by the next read.
        let last = r.ask();
        assert!(wait(r, last).is_some());
        assert_eq!(
            prefill.take().as_deref(),
            Some("https://late.example/a.zip")
        );
        assert_eq!(prefill.take(), None, "handed over once");
    }

    /// The monitor looks by itself, and wakes the window only when the text changed: an idle
    /// clipboard costs the window no frames (it had two a second). An ask still wakes it.
    #[test]
    fn the_monitor_wakes_the_window_only_for_news() {
        let now = Arc::new(Mutex::new("https://a.example/1.zip".to_owned()));
        let clip = now.clone();
        let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = wakes.clone();
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let read_count = reads.clone();
        let r = Reader::with_monitor_every(
            move || {
                read_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Some(clip.lock().unwrap().clone())
            },
            move || {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
            Duration::from_millis(10),
        );
        let wakes_now = || wakes.load(std::sync::atomic::Ordering::SeqCst);
        let reads_now = || reads.load(std::sync::atomic::Ordering::SeqCst);
        let until = |cond: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while !cond() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(2));
            }
            cond()
        };
        assert_eq!(r.last_read(), None, "nothing read yet");
        r.monitor(true);
        // Its first look finds text (news): one wake.
        assert!(until(&|| r.last_read().is_some()));
        assert!(until(&|| wakes_now() == 1));
        // Many looks of the same text: no more wakes.
        let seen = reads_now();
        assert!(until(&|| reads_now() >= seen + 5), "it keeps looking");
        assert_eq!(wakes_now(), 1, "the same text wakes nobody");
        // A new copy: woken, and the text is there.
        *now.lock().unwrap() = "https://a.example/2.zip".into();
        assert!(until(&|| wakes_now() == 2));
        assert_eq!(
            r.last_read(),
            Some(Some("https://a.example/2.zip".to_owned()))
        );
        // An ask (a dialog's paste) is answered with a wake, the text unchanged or not.
        let ask = r.ask();
        assert!(until(&|| r.answer(ask).is_some()));
        assert!(until(&|| wakes_now() == 3));
        // Off: no more looks.
        r.monitor(false);
        std::thread::sleep(Duration::from_millis(30));
        let stopped = reads_now();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(reads_now(), stopped, "no looks while off");
    }

    /// Another program holds the clipboard for a moment (a clipboard history, an office program):
    /// the text on it is as it was, not gone and back.
    #[test]
    fn a_clipboard_held_by_another_program_is_not_empty() {
        let held = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let busy = held.clone();
        let link = Some("https://a.example/1.zip".to_owned());
        let text = link.clone();
        let wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = wakes.clone();
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let read_count = reads.clone();
        let r = Reader::with_monitor_every(
            move || {
                read_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if busy.load(std::sync::atomic::Ordering::SeqCst) {
                    Found::Unread
                } else {
                    Found::Holds(text.clone())
                }
            },
            move || {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
            Duration::from_millis(5),
        );
        let looks = |n: usize| {
            let from = reads.load(std::sync::atomic::Ordering::SeqCst);
            let end = Instant::now() + Duration::from_secs(5);
            while reads.load(std::sync::atomic::Ordering::SeqCst) < from + n {
                assert!(Instant::now() < end, "it looks no more");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        // Nothing is known before the first read that can be made.
        held.store(true, std::sync::atomic::Ordering::SeqCst);
        r.monitor(true);
        looks(3);
        assert_eq!(r.last_read(), None);
        held.store(false, std::sync::atomic::Ordering::SeqCst);
        looks(3);
        assert_eq!(r.last_read(), Some(link.clone()));
        held.store(true, std::sync::atomic::Ordering::SeqCst);
        looks(3);
        assert_eq!(r.last_read(), Some(link.clone()), "still the same link");
        assert_eq!(wakes.load(std::sync::atomic::Ordering::SeqCst), 1);
        r.monitor(false);
        // A paste gets no old text for it: it is tried a few times, then there is none.
        let ask = r.ask();
        assert_eq!(wait(&r, ask), Some(None));
        assert_eq!(r.found(ask), Some(Found::Unread));
    }

    /// The clipboard can't be read for a long time (its owner hangs, a desktop without one): an
    /// ask is answered so once, the monitor's looks after it cost the window nothing, and the
    /// first that can be made wakes it, with or without text. The window asked again at every
    /// answer, each answer woke it, and it drew several times a second without end.
    #[test]
    fn a_clipboard_that_cant_be_read_keeps_nobody_awake() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        let readable = Arc::new(AtomicBool::new(false));
        let reads = Arc::new(AtomicUsize::new(0));
        let wakes = Arc::new(AtomicUsize::new(0));
        let (can, read_count, counted) = (readable.clone(), reads.clone(), wakes.clone());
        let r = Reader::with_monitor_every(
            move || {
                read_count.fetch_add(1, SeqCst);
                if can.load(SeqCst) {
                    Found::Holds(None)
                } else {
                    Found::Unread
                }
            },
            move || {
                counted.fetch_add(1, SeqCst);
            },
            Duration::from_millis(5),
        );
        let until = |cond: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while !cond() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(2));
            }
            cond()
        };
        r.monitor(true);
        let ask = r.ask();
        assert_eq!(wait(&r, ask), Some(None));
        assert_eq!(r.found(ask), Some(Found::Unread));
        assert!(until(&|| wakes.load(SeqCst) == 1), "told so");
        let from = reads.load(SeqCst);
        assert!(
            until(&|| reads.load(SeqCst) >= from + 5),
            "it keeps looking"
        );
        assert_eq!(wakes.load(SeqCst), 1, "and wakes nobody for it");
        readable.store(true, SeqCst);
        assert!(until(&|| wakes.load(SeqCst) == 2), "until it can be read");
        assert_eq!(r.found(ask), Some(Found::Holds(None)), "the same ask");
        let from = reads.load(SeqCst);
        assert!(until(&|| reads.load(SeqCst) >= from + 5));
        assert_eq!(wakes.load(SeqCst), 2);
    }

    /// An ask is answered by a read that started after it: a text copied just before a dialog
    /// opens is the one it gets, not an older read's.
    #[test]
    fn an_answer_is_never_older_than_its_ask() {
        let now = Arc::new(Mutex::new("old".to_owned()));
        let clip = now.clone();
        let r = Reader::new(move || Some(clip.lock().unwrap().clone()), || {});
        let first = r.ask();
        assert_eq!(wait(&r, first), Some(Some("old".into())));
        *now.lock().unwrap() = "new".into();
        assert_eq!(
            r.answer(first),
            Some(Some("old".into())),
            "still the old one"
        );
        let second = r.ask();
        assert_eq!(wait(&r, second), Some(Some("new".into())));
        assert_eq!(r.latest().as_deref(), Some("new"));
    }
}
