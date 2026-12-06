//! `launch::blocking`: as tokio's `spawn_blocking` while its pool gets threads; and when the
//! system refuses one (simulated here, per thread: [`Refuse`]), the work runs once elsewhere and
//! answers the same way, with no panic.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How this thread's asks for a pool thread are refused (the helper reads it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Refuse {
    /// The pool gets its thread, as ever.
    Never,
    /// tokio panics "no thread", and no pool thread ever takes the work.
    Pool,
    /// tokio queued the work, then panicked: a pool thread may still take it, before this side.
    PoolAfterQueueing,
    /// tokio panics, and a thread of its own can't start either: the spare takes the work.
    PoolAndThreads,
}

thread_local! {
    static REFUSE: Cell<Refuse> = const { Cell::new(Refuse::Never) };
}

pub(super) fn refusing() -> Refuse {
    REFUSE.get()
}

/// `f` with this thread's asks refused as `how`.
fn refused<T>(how: Refuse, f: impl FnOnce() -> T) -> T {
    REFUSE.set(how);
    let out = f();
    REFUSE.set(Refuse::Never);
    out
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

fn thread_name() -> String {
    std::thread::current().name().unwrap_or_default().to_owned()
}

#[test]
fn work_runs_on_tokios_pool_as_before() {
    let rt = runtime();
    let (sum, name) = rt
        .block_on(blocking(rt.handle(), || (2 + 2, thread_name())))
        .unwrap();
    assert_eq!(sum, 4);
    // The runtime's own name for its threads (its pool's too), not one of DDM's.
    let tokios = rt.block_on(rt.spawn(async { thread_name() })).unwrap();
    assert_eq!(name, tokios, "on tokio's pool");
    assert!(!["blocking", "spare"].contains(&name.as_str()));
    // From a task, as tokio::task::spawn_blocking: the runtime's context entered there too.
    let entered = rt
        .block_on(async { blocking_here(|| Handle::try_current().is_ok()).await })
        .unwrap();
    assert!(entered);
}

#[test]
fn a_panic_is_an_error_that_says_it() {
    let rt = runtime();
    let got = rt.block_on(blocking(rt.handle(), || -> u32 {
        panic!("the disk said no")
    }));
    match got {
        Err(Gone::Panicked(why)) => assert!(why.contains("the disk said no"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn work_the_pool_gets_no_thread_for_runs_on_a_thread_of_its_own() {
    let rt = runtime();
    // As from the window: the answer through a channel, the handle dropped at once.
    let (tx, rx) = std::sync::mpsc::channel();
    refused(Refuse::Pool, || {
        drop(blocking(rt.handle(), move || {
            let _ = tx.send((thread_name(), Handle::try_current().is_ok()));
        }))
    });
    let (name, entered) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(name, "blocking");
    assert!(
        entered,
        "the runtime's context entered, as on the pool's threads"
    );
    // Awaited in a task.
    let got = rt.block_on(async { refused(Refuse::Pool, || blocking_here(|| 7)).await });
    assert_eq!(got.unwrap(), 7);
}

#[test]
fn with_no_thread_at_all_the_spare_takes_it() {
    let rt = runtime();
    let got =
        rt.block_on(async { refused(Refuse::PoolAndThreads, || blocking_here(thread_name)).await });
    assert_eq!(got.unwrap(), "spare");
    // Work on the spare that asks for more, refused as well, has it at once: waiting for the
    // spare would wait forever.
    let handle = rt.handle().clone();
    let got = rt.block_on(async move {
        refused(Refuse::PoolAndThreads, || {
            blocking_here(move || {
                let inner = refused(Refuse::PoolAndThreads, || blocking(&handle, thread_name));
                handle.block_on(inner)
            })
        })
        .await
    });
    assert_eq!(got.unwrap().unwrap(), "spare");
    // Its panic comes in its answer, as from the pool: the work that asked goes on.
    let handle = rt.handle().clone();
    let got = rt.block_on(async move {
        refused(Refuse::PoolAndThreads, || {
            blocking_here(move || {
                let inner = refused(Refuse::PoolAndThreads, || {
                    blocking(&handle, || -> u32 { panic!("inner work broke") })
                });
                let answer = handle.block_on(inner);
                matches!(&answer, Err(Gone::Panicked(why)) if why.contains("inner work broke"))
            })
        })
        .await
    });
    assert!(
        got.unwrap(),
        "the panic in the inner answer, the outer work done"
    );
}

#[test]
fn work_queued_then_refused_runs_once() {
    // tokio queued it, then panicked: a pool thread that frees up may take it before this side
    // does. Whichever takes it, it runs once and answers.
    let rt = runtime();
    let runs = Arc::new(AtomicUsize::new(0));
    let asks: Vec<_> = (0..200)
        .map(|i| {
            let runs = runs.clone();
            refused(Refuse::PoolAfterQueueing, || {
                blocking(rt.handle(), move || {
                    runs.fetch_add(1, Ordering::SeqCst);
                    i
                })
            })
        })
        .collect();
    for (i, ask) in asks.into_iter().enumerate() {
        assert_eq!(rt.block_on(ask).unwrap(), i);
    }
    // A late taker finds the slot empty and runs nothing.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(runs.load(Ordering::SeqCst), 200);
}

#[test]
fn work_for_a_runtime_that_stopped_is_dropped_and_says_so() {
    let rt = runtime();
    let handle = rt.handle().clone();
    drop(rt);
    // tokio doesn't panic for this (it drops the task): neither does the helper.
    let ask = blocking(&handle, || 1);
    assert!(matches!(runtime().block_on(ask), Err(Gone::Dropped)));
}

#[test]
fn only_tokios_no_thread_panic_while_asking_passes_the_hooks() {
    let no_thread = "OS can't spawn worker thread: Not enough memory resources are available to \
                     process this command. (os error 8)";
    assert!(asking(|| expected_panic(no_thread)));
    assert!(!expected_panic(no_thread), "not asking: a crash as ever");
    assert!(!asking(|| expected_panic("index out of bounds")));
}
