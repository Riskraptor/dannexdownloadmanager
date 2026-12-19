//! The session's end, which Linux tells by signals: SIGTERM at logout and shutdown (and a
//! `kill`), SIGHUP and SIGINT from the terminal DDM was started in. (macOS asks its apps to quit
//! at logout, which ends the window as Exit does; the signals are for a `kill` there.)

use std::sync::Arc;
use std::time::Duration;

/// How long the window may take to save and end once a signal asked for it: then DDM ends
/// without it, as last saved (its window's thread hangs; before the signals were heard, they
/// ended it at once).
const GRACE: Duration = Duration::from_secs(10);

/// The signals that end DDM. Not one that was ignored as it started (`nohup`'s SIGHUP, a
/// background job's SIGINT): it stays ignored.
const ENDS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGHUP, libc::SIGINT];

/// Run `ask` (once) when a signal asks DDM to end; it wakes the window, whose next frame saves
/// and ends the process (ending.rs). A second Ctrl+C ends it at once.
pub fn on_session_end(rt: &tokio::runtime::Handle, ask: impl Fn() + Send + Sync + 'static) {
    hear(rt, &ENDS, Arc::new(ask), || {
        std::thread::sleep(GRACE);
        tracing::warn!("the window didn't end within {GRACE:?}: ending without it");
        now();
    });
}

fn now() {
    crate::crash::clean_exit();
    end_process(1);
}

/// `ask` at the first of `signals`, and `late` on a thread of its own after it.
fn hear(
    rt: &tokio::runtime::Handle,
    signals: &[libc::c_int],
    ask: Arc<dyn Fn() + Send + Sync>,
    late: fn(),
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::signal::unix::{SignalKind, signal};
    let asked = Arc::new(AtomicBool::new(false));
    for &sig in signals.iter().filter(|s| !ignored(**s)) {
        let (ask, asked) = (ask.clone(), asked.clone());
        // Heard from here on, not from the task's first turn.
        let heard = {
            let _rt = rt.enter();
            signal(SignalKind::from_raw(sig))
        };
        let mut heard = match heard {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!("signal {sig} isn't heard: {e}");
                continue;
            }
        };
        rt.spawn(async move {
            while heard.recv().await.is_some() {
                if !asked.swap(true, Ordering::SeqCst) {
                    tracing::info!("asked to end by signal {sig}: saving");
                    ask();
                    crate::launch::spawn("session-end", late);
                } else if sig == libc::SIGINT {
                    // Not by another SIGHUP: systemd sends it right after its SIGTERM.
                    now();
                }
            }
        });
    }
}

/// Whether the signal `sig` is ignored, as DDM was started.
#[allow(unsafe_code)]
fn ignored(sig: libc::c_int) -> bool {
    // SAFETY: plain integers and a mask: zeroed is a valid value for the call to fill.
    let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: with no new action it only reads the one set into `old`.
    let read = unsafe { libc::sigaction(sig, std::ptr::null(), &mut old) } == 0;
    read && old.sa_sigaction == libc::SIG_IGN
}

/// The process ends now, all being saved, without the libraries' own last steps: they would talk
/// to a display that goes away with the session.
#[allow(unsafe_code)]
pub fn end_process(code: i32) -> ! {
    // SAFETY: ends the process.
    unsafe { libc::_exit(code) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The signal asks once, however often it comes (SIGUSR1 here: another test's process would
    /// not take SIGTERM well), and the process goes on until the window has saved.
    #[test]
    fn a_signal_asks_the_window_to_end_once() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let asked = Arc::new(AtomicU32::new(0));
        let n = asked.clone();
        hear(
            rt.handle(),
            &[libc::SIGUSR1],
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
            || {},
        );
        #[allow(unsafe_code)]
        // SAFETY: a signal to this very process, heard above.
        let send = || unsafe { libc::kill(libc::getpid(), libc::SIGUSR1) };
        let wait = |want| {
            let t = std::time::Instant::now();
            while asked.load(Ordering::SeqCst) < want && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        send();
        wait(1);
        send();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }
}
