//! Other programs DDM starts and waits for, and the files and pages it hands to the system,
//! never waited for on the window's thread (#222): a frame that waits for a program freezes the
//! window for as long as that program takes, and a program can take forever (a file manager
//! that never answers over D-Bus froze the window until the freeze report caught it). So a
//! window starts them here, on a thread of their own, each with a time limit, and goes on.

use std::ffi::OsStr;
use std::io::Read;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::network::SystemPage;
#[cfg(unix)]
use crate::unix as os;
#[cfg(windows)]
use crate::win32 as os;

mod blocking;
mod line;
mod spawner;
pub use self::blocking::{blocking, blocking_here, expected_panic, keep_spare};
pub use self::line::Line;
pub use self::spawner::window_thread;

/// Run `cmd` quietly on a thread of its own, waiting at most `limit` for it; when it can't
/// start, fails or runs out of time (it is then ended), `fallback` runs, on that thread.
/// Returns at once.
// Windows' callers start their programs (Explorer) without waiting for them.
#[cfg_attr(windows, allow(dead_code))]
pub fn run_detached_with_fallback(
    mut cmd: Command,
    limit: Duration,
    fallback: impl FnOnce() + Send + 'static,
) {
    let name = program_name(&cmd);
    spawner::off_window(move || {
        let started = std::thread::Builder::new()
            .name("launch".into())
            .spawn(move || {
                if !run_within(&mut cmd, limit) {
                    fallback();
                }
            });
        if let Err(e) = started {
            tracing::warn!("{name}: no thread to run it on: {e}");
        }
    });
}

/// Why the system opened nothing.
// Linux and macOS say only that it failed.
#[cfg_attr(unix, allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// It has no program for it.
    NoProgram,
    /// The person said no to the system's own question (its security warning, the
    /// administrator's).
    Cancelled,
    /// In the system's words.
    Failed(String),
}

/// For the log, and the box that says a file could not be opened.
impl std::fmt::Display for NotOpened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotOpened::NoProgram => f.write_str("no program opens it"),
            NotOpened::Cancelled => f.write_str("cancelled"),
            NotOpened::Failed(said) => f.write_str(said),
        }
    }
}

/// Hand `target` (a file, a folder or an address) to the system's program for it, on a thread
/// of its own ([`open_now`]): nobody is told when it can't be, the log is.
pub fn open(target: impl AsRef<OsStr>) {
    let target = target.as_ref().to_owned();
    spawn("launch", move || {
        if let Err(e) = open_now(&target) {
            tracing::warn!("not opened: {e}");
        }
    });
}

/// [`open`], waited for: until Windows has asked what it asks (its security warning), the
/// launcher has run for 250 ms (Linux) or ended (macOS). Never on the window's thread. An
/// off-screen copy opens nothing ([`crate::offscreen`]).
pub fn open_now(target: impl AsRef<OsStr>) -> Result<(), NotOpened> {
    let target = target.as_ref();
    if crate::offscreen() {
        tracing::info!("open: asked for (off-screen: nothing opened)");
        return Ok(());
    }
    #[cfg(windows)]
    return crate::win32::shell_open(target);
    #[cfg(unix)]
    open::that_detached(target).map_err(|e| NotOpened::Failed(crate::errors::io(&e)))
}

/// Open a page of the system's own settings.
pub fn open_system_page(page: SystemPage) {
    if let Some(at) = os::system_page(page) {
        open(at);
    }
}

pub fn has_system_page(page: SystemPage) -> bool {
    os::system_page(page).is_some()
}

/// Run `job` on a thread of its own named `name`, and return at once: for what a window hands
/// over that may wait (a program, a file on a sleeping hard disk, a USB drive or a network
/// folder: #743, #751). Asked on the window's thread, the thread itself is started beside it
/// (`spawner`, #11). When the system can't start one (it is out of memory) `job` is dropped
/// unrun (what it holds is dropped with it), and the log says so.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    spawn_else(name, job, || ());
}

/// [`spawn`], with `none` run in `job`'s place when the system gives no thread (on the spawner,
/// when asked on the window's thread).
pub fn spawn_else(
    name: &str,
    job: impl FnOnce() + Send + 'static,
    none: impl FnOnce() + Send + 'static,
) {
    let name = name.to_owned();
    spawner::off_window(move || {
        if !try_spawn(&name, job) {
            none();
        }
    });
}

/// [`spawn`] started here and now, saying whether the thread started, for callers off the
/// window's thread that act on the answer at once (the crash monitor's): when the system can't
/// start one `job` is dropped unrun, and false says so. Never the panic of
/// `std::thread::spawn`, which ends DDM when it comes on the window's thread.
pub fn try_spawn(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    match std::thread::Builder::new().name(name.into()).spawn(job) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("{name}: no thread to run it on: {e}");
            false
        }
    }
}

/// An answer the system may take its time to give (a D-Bus call, a look at a folder that may be
/// on a network share), asked on a thread of its own and kept: a window that needs it every frame
/// reads the last answer, and never waits for more than it says (the same rule as the programs
/// above, for calls).
pub struct Asked<K, T> {
    shared: Arc<(Mutex<AskedState<K, T>>, Condvar)>,
}

struct AskedState<K, T> {
    /// The last answer: for which key, what, and when it came.
    answer: Option<(K, T, Instant)>,
    /// A question is on its way (one at a time: a call that hangs isn't asked again meanwhile).
    asking: bool,
    /// Counted up by [`Asked::again`], and the count the last answer was asked at: one asked
    /// before is asked again.
    round: u64,
    answered_at: u64,
}

impl<K, T> Default for Asked<K, T> {
    fn default() -> Self {
        Asked {
            shared: Arc::new((
                Mutex::new(AskedState {
                    answer: None,
                    asking: false,
                    round: 0,
                    answered_at: 0,
                }),
                Condvar::new(),
            )),
        }
    }
}

impl<K, T> Asked<K, T>
where
    K: Clone + PartialEq + Send + 'static,
    T: Clone + PartialEq + Send + 'static,
{
    /// The answer for `key`. The last one is asked again (`ask`, on a thread of its own) once it
    /// is older than `every` or was for another key. None while there is none for `key` yet,
    /// after waiting at most `wait` for it (zero: not at all). `repaint` is repainted when an
    /// answer comes that differs from the last one, so the window shows it.
    pub fn get(
        &self,
        key: &K,
        every: Duration,
        wait: Duration,
        repaint: Option<&egui::Context>,
        ask: impl FnOnce(&K) -> T + Send + 'static,
    ) -> Option<T> {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = s.answered_at == s.round
            && s.answer
                .as_ref()
                .is_some_and(|(k, _, at)| k == key && at.elapsed() < every);
        if !fresh && !s.asking {
            s.asking = true;
            let round = s.round;
            let shared = self.shared.clone();
            let key = key.clone();
            let repaint = repaint.cloned();
            let theirs = shared.clone();
            let job = move || {
                let value = ask(&key);
                let (lock, cv) = &*shared;
                let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                let changed = s
                    .answer
                    .as_ref()
                    .is_none_or(|(k, v, _)| *k != key || *v != value);
                s.answer = Some((key, value, Instant::now()));
                s.answered_at = round;
                s.asking = false;
                cv.notify_all();
                drop(s);
                if changed && let Some(ctx) = repaint {
                    ctx.request_repaint();
                    // Shown at once, the main window in the notification area too (#3:
                    // Download File Info's folder look held its early start 50 ms back).
                    crate::starttime::nudge();
                }
            };
            // Started beside the window's thread (#11), the lock let go meanwhile (a start made
            // here that fails takes it); one that can't start is asked again next time.
            drop(s);
            spawner::off_window(move || {
                if let Err(e) = std::thread::Builder::new().name("asked".into()).spawn(job) {
                    tracing::warn!("asked: no thread to ask on: {e}");
                    let (lock, cv) = &*theirs;
                    lock.lock().unwrap_or_else(|e| e.into_inner()).asking = false;
                    cv.notify_all();
                }
            });
            s = lock.lock().unwrap_or_else(|e| e.into_inner());
        }
        let start = Instant::now();
        loop {
            if let Some((k, v, _)) = &s.answer
                && k == key
            {
                return Some(v.clone());
            }
            let left = wait.saturating_sub(start.elapsed());
            if left.is_zero() || !s.asking {
                return None;
            }
            s = cv
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// What it answers changed (a program installed): the next [`Asked::get`] asks again, the
    /// last answer standing until the new one comes. One on its way, asked before, doesn't count.
    pub fn again(&self) {
        let mut s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        s.round += 1;
    }

    /// The answer for `key` if it came; never asks, never waits (a window that asked once, with
    /// [`Asked::get`], and looks for its answer each frame after).
    pub fn answer(&self, key: &K) -> Option<T> {
        let s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        s.answer
            .as_ref()
            .filter(|(k, _, _)| k == key)
            .map(|(_, v, _)| v.clone())
    }
}

/// Run `cmd` quietly, waiting at most `limit` for it: true when it ran and succeeded. One that
/// runs out of time is ended. For a thread other than the window's.
pub fn run_within(cmd: &mut Command, limit: Duration) -> bool {
    run_for(cmd, limit) == Ran::Done
}

/// How a program run within a time limit went ([`run_for`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// It ran and succeeded.
    Done,
    /// It ran and failed, or ran out of time (it was ended then).
    Failed,
    /// It couldn't start: the program isn't there, or the system is out of memory.
    NotStarted,
}

/// [`run_within`], saying how it went.
pub fn run_for(cmd: &mut Command, limit: Duration) -> Ran {
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match child {
        Ok(mut child) => match wait_within(&mut child, limit) {
            Some(s) if s.success() => Ran::Done,
            _ => Ran::Failed,
        },
        Err(e) => {
            tracing::debug!("{}: {e}", program_name(cmd));
            Ran::NotStarted
        }
    }
}

/// What `cmd` writes (its output, its exit status), waiting at most `limit` for it; None when it
/// couldn't start or ran out of time (it is then ended). Its errors are dropped.
// Windows reads what these ask (versions, settings) from the registry, without a program.
#[cfg_attr(windows, allow(dead_code))]
pub fn output_within(cmd: &mut Command, limit: Duration) -> Option<Output> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read as it writes, so a long output can't fill the pipe and stall it; a program it
    // started that keeps the pipe open can't hold this caller either (the reader is let go).
    let mut pipe = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("launch-output".into())
        .spawn(move || {
            let mut out = Vec::new();
            let _ = pipe.read_to_end(&mut out);
            let _ = tx.send(out);
        })
        .ok()?;
    let start = Instant::now();
    let status = wait_within(&mut child, limit)?;
    let left = limit.saturating_sub(start.elapsed()) + Duration::from_millis(100);
    let stdout = rx.recv_timeout(left).ok()?;
    Some(Output {
        status,
        stdout,
        stderr: Vec::new(),
    })
}

/// Wait for `child` at most `limit`: its exit status, or None when it ran out of time (it is
/// ended and reaped) or couldn't be waited for.
pub(crate) fn wait_within(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                tracing::warn!("a program still running after {limit:?} was ended");
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(e) => {
                tracing::warn!("a program couldn't be waited for: {e}");
                return None;
            }
        }
    }
}

fn program_name(cmd: &Command) -> String {
    cmd.get_program().to_string_lossy().into_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// A shell script `name` in `dir`.
    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let file = dir.join(name);
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        file
    }

    /// The script run by `sh`: executing a file just written can fail with "text file busy"
    /// while another test's thread starts a program (it holds the file open for a moment).
    fn sh(file: &Path) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg(file);
        cmd
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mdm-launch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_hanging_program_never_holds_the_caller_and_falls_back() {
        let dir = temp("hang");
        let hang = script(&dir, "hang", "exec sleep 30");
        let (tx, rx) = std::sync::mpsc::channel();
        let start = Instant::now();
        run_detached_with_fallback(sh(&hang), Duration::from_millis(500), move || {
            let _ = tx.send(Instant::now());
        });
        assert!(
            start.elapsed() < Duration::from_millis(200),
            "the caller waited"
        );
        let fell_back = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("no fallback");
        // Ended at its limit, not after its 30 s.
        assert!(fell_back - start < Duration::from_secs(3));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_program_that_succeeds_has_no_fallback_and_one_that_fails_has_one() {
        let dir = temp("exit");
        for (body, falls_back) in [("exit 0", false), ("exit 3", true)] {
            let prog = script(&dir, "prog", body);
            let (tx, rx) = std::sync::mpsc::channel();
            run_detached_with_fallback(sh(&prog), Duration::from_secs(5), move || {
                let _ = tx.send(());
            });
            let got = rx.recv_timeout(Duration::from_secs(3)).is_ok();
            assert_eq!(got, falls_back, "{body}");
        }
        let missing = dir.join("no-such-program");
        let (tx, rx) = std::sync::mpsc::channel();
        run_detached_with_fallback(Command::new(missing), Duration::from_secs(5), move || {
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok(), "missing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn output_within_reads_the_output_and_gives_up_on_a_hang() {
        let dir = temp("output");
        let say = script(&dir, "say", "echo blue");
        let out = output_within(&mut sh(&say), Duration::from_secs(5)).unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "blue");
        let hang = script(&dir, "hang", "exec sleep 30");
        let start = Instant::now();
        assert!(output_within(&mut sh(&hang), Duration::from_millis(300)).is_none());
        assert!(start.elapsed() < Duration::from_secs(3));
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod asked_tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicU32, Ordering};

    const NO_WAIT: Duration = Duration::ZERO;

    /// An answer (the next number of `n`) that comes only once the test waits at the barrier: a
    /// quick one can be there before the look that asked for it returns.
    fn held(n: &Arc<AtomicU32>) -> (Arc<Barrier>, impl FnOnce(&()) -> u32 + Send + 'static) {
        let (gate, n) = (Arc::new(Barrier::new(2)), n.clone());
        let theirs = gate.clone();
        let ask = move |_: &()| {
            theirs.wait();
            n.fetch_add(1, Ordering::SeqCst) + 1
        };
        (gate, ask)
    }

    #[test]
    fn a_call_that_hangs_never_holds_the_window_and_is_asked_once() {
        let asked = Asked::<(), bool>::default();
        let calls = Arc::new(AtomicU32::new(0));
        let ask = |calls: &Arc<AtomicU32>| {
            let calls = calls.clone();
            move |_: &()| {
                calls.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_secs(3));
                true
            }
        };
        let start = Instant::now();
        let first = asked.get(
            &(),
            Duration::ZERO,
            Duration::from_millis(100),
            None,
            ask(&calls),
        );
        assert_eq!(first, None);
        // Waited what it said, not for the call.
        assert!(
            start.elapsed() < Duration::from_millis(600),
            "{:?}",
            start.elapsed()
        );
        // The next frames: at once, and the hanging call isn't asked again meanwhile.
        for _ in 0..50 {
            let t = Instant::now();
            assert_eq!(
                asked.get(&(), Duration::ZERO, NO_WAIT, None, ask(&calls)),
                None
            );
            assert!(t.elapsed() < Duration::from_millis(50));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn pending_then_done_then_asked_again_when_stale() {
        let asked = Asked::<(), u32>::default();
        let n = Arc::new(AtomicU32::new(0));
        let ask = |n: &Arc<AtomicU32>| {
            let n = n.clone();
            move |_: &()| n.fetch_add(1, Ordering::SeqCst) + 1
        };
        // A quick answer is waited for.
        let every = Duration::from_millis(200);
        let wait = Duration::from_secs(2);
        assert_eq!(asked.get(&(), every, wait, None, ask(&n)), Some(1));
        // Fresh: kept, not asked again.
        assert_eq!(asked.get(&(), every, NO_WAIT, None, ask(&n)), Some(1));
        assert_eq!(n.load(Ordering::SeqCst), 1);
        std::thread::sleep(Duration::from_millis(250));
        // Stale: the last answer at once, a new one asked meanwhile.
        let (gate, new) = held(&n);
        assert_eq!(asked.get(&(), every, NO_WAIT, None, new), Some(1));
        gate.wait();
        let start = Instant::now();
        while asked.get(&(), every, NO_WAIT, None, ask(&n)) != Some(2) {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "never asked again"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn another_key_has_no_answer_until_its_own() {
        let asked = Asked::<String, usize>::default();
        let len = |k: &String| k.len();
        let wait = Duration::from_secs(2);
        let long = Duration::from_secs(60);
        assert_eq!(asked.get(&"ab".into(), long, wait, None, len), Some(2));
        assert_eq!(asked.get(&"abcd".into(), long, wait, None, len), Some(4));
        // An answer that is slow for the new key: none for it (never the old key's).
        let slow = |k: &String| {
            std::thread::sleep(Duration::from_millis(300));
            k.len()
        };
        assert_eq!(asked.get(&"x".into(), long, NO_WAIT, None, slow), None);
        let start = Instant::now();
        while asked.get(&"x".into(), long, NO_WAIT, None, slow).is_none() {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(asked.get(&"x".into(), long, NO_WAIT, None, slow), Some(1));
    }

    /// #743: what an answer says changed (a helper installed): the next look asks again at once,
    /// fresh or not, the last answer standing until the new one comes; one already on its way,
    /// asked before the change, doesn't count as the new one.
    #[test]
    fn asked_again_after_a_change_the_last_answer_standing_meanwhile() {
        let asked = Asked::<(), u32>::default();
        let n = Arc::new(AtomicU32::new(0));
        let long = Duration::from_secs(60);
        let wait = Duration::from_secs(2);
        let quick = {
            let n = n.clone();
            move |_: &()| n.fetch_add(1, Ordering::SeqCst) + 1
        };
        assert_eq!(asked.get(&(), long, wait, None, quick.clone()), Some(1));
        asked.again();
        // Fresh by its age, but asked before the change: asked again, the last one standing.
        let (gate, new) = held(&n);
        assert_eq!(asked.get(&(), long, NO_WAIT, None, new), Some(1));
        gate.wait();
        let start = Instant::now();
        while asked.get(&(), long, NO_WAIT, None, quick.clone()) != Some(2) {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "never asked again"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(n.load(Ordering::SeqCst), 2, "then kept");
        // A change while a look is on its way: that look's answer is asked again after it.
        asked.again();
        let (gate, new) = held(&n);
        assert_eq!(asked.get(&(), long, NO_WAIT, None, new), Some(2));
        asked.again();
        gate.wait();
        let start = Instant::now();
        while asked.get(&(), long, NO_WAIT, None, quick.clone()) != Some(4) {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "never asked again"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
