//! Work that may wait (the disk, the system's settings, a program) off the calling thread, on
//! tokio's pool for such work as `spawn_blocking` puts it, without its panic when the system
//! can't start a thread (it is out of memory).
//!
//! tokio 1.54 (`runtime/blocking/pool.rs`): `spawn_blocking` queues the task and, when no pool
//! thread is idle and the pool isn't full, starts a thread for it. When the system refuses (on
//! Windows every time; on Linux unless it says "try again" while other pool threads are busy) it
//! panics "OS can't spawn worker thread: …" on the calling thread: on the window's thread that
//! ends DDM, in a task it ends the task, and either way the panic hook files a crash report. The
//! task stays in tokio's queue, where a pool thread that frees up later may still run it.
//!
//! So [`blocking`] asks tokio as before and catches that one panic, which the panic hooks let
//! pass ([`expected_panic`]). The work waits in a slot only one side can take, a pool thread or
//! this side, so it runs once. Taken back here, it runs on a thread of its own when the system
//! gives one now, else on DDM's spare thread ([`keep_spare`]: started while memory is fine),
//! behind the spare's other work. Its answer comes back the same way in every case.

use std::any::Any;
use std::cell::Cell;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::runtime::Handle;
use tokio::sync::oneshot;

/// How tokio's panic begins when the system gives its pool no thread.
const NO_THREAD: &str = "OS can't spawn worker thread";

/// The fallback is said at most this often in the log (a system out of memory asks many times).
const SAY_EVERY: Duration = Duration::from_secs(60);

thread_local! {
    /// This thread is asking tokio for a pool thread ([`asking`]).
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// This thread is DDM's spare: work it hands on runs at once, on it.
    static ON_SPARE: Cell<bool> = const { Cell::new(false) };
}

/// The work's answer, once it has run, or why there is none. The work runs whether or not this
/// is awaited, as with tokio's `JoinHandle`: dropping it only drops the answer.
pub struct Blocking<R>(oneshot::Receiver<Result<R, String>>);

/// Why work gave no answer.
#[derive(Debug)]
pub enum Gone {
    /// It panicked, with this message (the panic hook reported it where it happened).
    Panicked(String),
    /// It was dropped before it ran: DDM is closing (tokio drops what its pool hadn't begun).
    Dropped,
}

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Gone::Panicked(why) => write!(f, "the work panicked: {why}"),
            Gone::Dropped => f.write_str("the work was dropped before it ran"),
        }
    }
}

impl std::error::Error for Gone {}

impl<R> Future for Blocking<R> {
    type Output = Result<R, Gone>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map(|got| match got {
            Ok(Ok(answer)) => Ok(answer),
            Ok(Err(why)) => Err(Gone::Panicked(why)),
            Err(_) => Err(Gone::Dropped),
        })
    }
}

type Answer<R> = oneshot::Sender<Result<R, String>>;
type Slot<F, R> = Arc<Mutex<Option<(F, Answer<R>)>>>;
type Work = Box<dyn FnOnce() + Send>;

/// Run `f` off this thread, as `rt.spawn_blocking(f)` does (on tokio's pool, the runtime's
/// context entered), and never panic for want of a thread: see the module's text.
pub fn blocking<F, R>(rt: &Handle, f: F) -> Blocking<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    let rt = rt.clone();
    // Asked beside the window's thread (#11): tokio starts a pool thread on the thread that asks
    // when none is free, and the system can take seconds to give it one.
    super::spawner::off_window(move || {
        let slot: Slot<F, R> = Arc::new(Mutex::new(Some((f, tx))));
        let theirs = slot.clone();
        let job = move || {
            if let Some((f, tx)) = take(&theirs) {
                answer(f, tx);
            }
        };
        if let Err(why) = ask_pool(&rt, job) {
            // Taken back, unless a pool thread that freed up took it first: its answer comes
            // then.
            if let Some((f, tx)) = take(&slot) {
                elsewhere(&rt, &why, Box::new(move || answer(f, tx)));
            }
        }
    });
    Blocking(rx)
}

/// [`blocking`] on the runtime this task runs on, as `tokio::task::spawn_blocking(f)`.
pub fn blocking_here<F, R>(f: F) -> Blocking<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    blocking(&Handle::current(), f)
}

/// Start DDM's spare thread now, while the system has memory: work tokio's pool can't take
/// later runs on it. Started by the first [`blocking`] otherwise.
pub fn keep_spare() {
    let _ = spare();
}

/// Whether the panic under way on this thread is tokio's "no thread" (its `message`), caught by
/// [`blocking`]: the panic hooks let that one pass, no crash. Any other is reported as ever.
pub fn expected_panic(message: &str) -> bool {
    ASKING.get() && message.starts_with(NO_THREAD)
}

/// `f` with this thread marked as asking tokio for a thread ([`expected_panic`]).
fn asking<T>(f: impl FnOnce() -> T) -> T {
    ASKING.set(true);
    let out = f();
    ASKING.set(false);
    out
}

fn take<F, R>(slot: &Slot<F, R>) -> Option<(F, Answer<R>)> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// Run `f`, its answer (or its panic's message) to `tx`; a panic then goes on, as before.
fn answer<F, R>(f: F, tx: Answer<R>)
where
    F: FnOnce() -> R,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => {
            let _ = tx.send(Ok(r));
        }
        Err(p) => {
            let _ = tx.send(Err(message(&*p)));
            resume_unwind(p);
        }
    }
}

fn message(p: &(dyn Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(a panic without a message)".to_owned())
}

/// Hand `job` to `rt`'s pool. Err: the system gave the pool no thread (tokio's panic, caught;
/// its message). Any other panic goes on as before.
fn ask_pool(rt: &Handle, job: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let asked = asking(|| {
        catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            match tests::refusing() {
                tests::Refuse::Never => {}
                tests::Refuse::Pool | tests::Refuse::PoolAndThreads => {
                    panic!("{NO_THREAD}: refused (a test)")
                }
                tests::Refuse::PoolAfterQueueing => {
                    drop(rt.spawn_blocking(job));
                    panic!("{NO_THREAD}: refused after queueing (a test)")
                }
            }
            // Its handle isn't needed: the answer comes through the slot's sender.
            drop(rt.spawn_blocking(job));
        }))
    });
    match asked {
        Ok(()) => Ok(()),
        Err(p) => {
            let why = message(&*p);
            if why.starts_with(NO_THREAD) {
                Err(why)
            } else {
                resume_unwind(p)
            }
        }
    }
}

/// Work tokio's pool got no thread for (`why`): at once when this is the spare (work on it
/// waiting for the spare would wait forever), else on a thread of its own, else on the spare.
/// With no spare either (the system never gave one) it is dropped, and its answer says so.
fn elsewhere(rt: &Handle, why: &str, work: Work) {
    if ON_SPARE.get() {
        say(why, "DDM's spare thread, at once");
        // A panic of the work is in its answer (and was reported): it doesn't unwind the asker,
        // as it wouldn't from tokio's pool.
        let _ = catch_unwind(AssertUnwindSafe(work));
        return;
    }
    let held = Arc::new(Mutex::new(Some(work)));
    let theirs = held.clone();
    let handle = rt.clone();
    #[cfg(test)]
    let started = if tests::refusing() == tests::Refuse::PoolAndThreads {
        drop(theirs);
        Err(std::io::Error::other("refused (a test)"))
    } else {
        own_thread(handle, theirs)
    };
    #[cfg(not(test))]
    let started = own_thread(handle, theirs);
    if started.is_ok() {
        say(why, "a thread of its own");
        return;
    }
    // The thread never started: its closure, and its share of the work, are gone.
    let Some(work) = held.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return;
    };
    match spare() {
        Some(tx) if tx.send((rt.clone(), work)).is_ok() => say(why, "DDM's spare thread"),
        _ => tracing::warn!("blocking: no thread for work ({why}), nor a spare: dropped"),
    }
}

fn own_thread(rt: Handle, work: Arc<Mutex<Option<Work>>>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("blocking".into())
        .spawn(move || {
            let _rt = rt.enter();
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(work) = work {
                work();
            }
        })
        .map(drop)
}

/// The fallback, in the log at most once a minute.
fn say(why: &str, place: &str) {
    static SAID: Mutex<Option<Instant>> = Mutex::new(None);
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if said.is_none_or(|at| at.elapsed() >= SAY_EVERY) {
        *said = Some(Instant::now());
        tracing::warn!(
            "blocking: the pool got no thread ({why}); its work ran on {place} (said once a minute)"
        );
    }
}

/// DDM's spare thread, started now if it isn't yet (None: the system gives none).
fn spare() -> Option<mpsc::Sender<(Handle, Work)>> {
    static SPARE: Mutex<Option<mpsc::Sender<(Handle, Work)>>> = Mutex::new(None);
    let mut spare = SPARE.lock().unwrap_or_else(PoisonError::into_inner);
    if spare.is_none() {
        let (tx, rx) = mpsc::channel::<(Handle, Work)>();
        let started = std::thread::Builder::new()
            .name("spare".into())
            .spawn(move || {
                ON_SPARE.set(true);
                for (rt, work) in rx {
                    let _rt = rt.enter();
                    // A panic was reported where it happened; the spare goes on.
                    let _ = catch_unwind(AssertUnwindSafe(work));
                }
            });
        match started {
            Ok(_) => *spare = Some(tx),
            Err(e) => tracing::warn!("blocking: no spare thread: {e}"),
        }
    }
    spare.clone()
}

#[cfg(test)]
mod tests;
