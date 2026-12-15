//! The threads the window's thread asks for, started by a thread of DDM's kept for that (#11).
//! Starting a thread is a call into the system, and in a 2.2.0 freeze report Windows took more
//! than 8 s to answer one the window's thread made (`CreateThread`: the thread waited in the
//! system, using no processor time), so the window stopped responding all that time. The window
//! now hands the start over and goes on: the work begins when the system gives its thread, and
//! only the spawner waits for it. The Library's threads, the browser's video look-ups, the work
//! handed off with [`super::spawn`] and tokio's pool threads asked for with [`super::blocking`]
//! all start here.
//!
//! Elsewhere (any other thread, a run without a window, the tests) a start is made where it is
//! asked, as before.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{SendError, Sender, channel};
use std::sync::{Mutex, PoisonError};

/// A thread's start, handed over.
type Start = Box<dyn FnOnce() + Send>;

thread_local! {
    /// This thread draws DDM's windows ([`window_thread`]).
    static WINDOW: Cell<bool> = const { Cell::new(false) };
}

/// This thread is the window's: the threads it asks for from now on are started by the spawner,
/// which starts now (while the system has memory to give it a thread).
pub fn window_thread() {
    WINDOW.set(true);
    let _ = spawner();
}

/// Run `start`, which starts a thread, beside the window's thread when this is it (on the
/// spawner, in the order asked), else here and now. Returns at once on the window's thread,
/// whatever the system does with the start.
pub fn off_window(start: impl FnOnce() + Send + 'static) {
    if !WINDOW.get() {
        return start();
    }
    match spawner() {
        Some(tx) => {
            if let Err(SendError(back)) = tx.send(Box::new(start)) {
                // The spawner is gone (it never ends while DDM runs): started here, as before.
                back();
            }
        }
        // The system never gave the spawner a thread: started here, as before.
        None => start(),
    }
}

/// The spawner's queue, its thread started now if it isn't yet (None: the system gives none).
fn spawner() -> Option<Sender<Start>> {
    static SPAWNER: Mutex<Option<Sender<Start>>> = Mutex::new(None);
    let mut spawner = SPAWNER.lock().unwrap_or_else(PoisonError::into_inner);
    if spawner.is_none() {
        let (tx, rx) = channel::<Start>();
        let started = std::thread::Builder::new()
            .name("spawner".into())
            .spawn(move || {
                for start in rx {
                    // A start that panics (it was reported where it happened) stops no other.
                    let _ = catch_unwind(AssertUnwindSafe(start));
                }
            });
        match started {
            Ok(_) => *spawner = Some(tx),
            Err(e) => tracing::warn!("spawner: no thread for it: {e}"),
        }
    }
    spawner.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// #11: the system slow to start a thread (here a start that takes 3 s) holds the spawner,
    /// never the window's thread, which asked and went on; the start still happens, in the order
    /// asked, on a thread that isn't the window's.
    #[test]
    fn a_slow_start_never_holds_the_window_thread() {
        // A thread of the test's own plays the window's (the mark is per thread).
        let finished = std::thread::spawn(move || {
            window_thread();
            let me = std::thread::current().id();
            let (tx, rx) = channel();
            let asked = Instant::now();
            let slow = tx.clone();
            off_window(move || {
                std::thread::sleep(Duration::from_secs(3));
                let _ = slow.send(("slow", std::thread::current().id()));
            });
            off_window(move || {
                let _ = tx.send(("next", std::thread::current().id()));
            });
            let waited = asked.elapsed();
            let first = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            let second = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            (me, waited, first, second)
        })
        .join()
        .unwrap();
        let (me, waited, first, second) = finished;
        assert!(
            waited < Duration::from_millis(500),
            "the window's thread waited {waited:?} for a start"
        );
        assert_eq!((first.0, second.0), ("slow", "next"), "in the order asked");
        assert_ne!(first.1, me, "started beside the window's thread");
    }

    /// Any other thread starts its threads itself, at once, as before.
    #[test]
    fn elsewhere_a_start_is_made_where_it_is_asked() {
        let here = std::thread::current().id();
        let ran = Arc::new(AtomicBool::new(false));
        let r = ran.clone();
        off_window(move || {
            assert_eq!(std::thread::current().id(), here);
            r.store(true, Ordering::SeqCst);
        });
        assert!(ran.load(Ordering::SeqCst));
    }
}
