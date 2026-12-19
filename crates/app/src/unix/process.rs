//! The process and its threads: the program to start again, a headless run's signals, the crash
//! handler and dumps, thread ids and usage, the heap, other processes, the OpenGL driver, and
//! background priority.

use std::path::PathBuf;

/// The program to start again later: the AppImage file itself when running from one (its
/// programs sit in a temporary mount), else this executable.
pub fn program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

/// A headless run (#157) is asked to stop: SIGTERM (`docker stop`, systemd) or SIGINT (Ctrl+C).
pub async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};
    match (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) {
        (Ok(mut term), Ok(mut int)) => {
            tokio::select! {
                _ = term.recv() => {}
                _ = int.recv() => {}
            }
        }
        _ => {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

static CRASH_HANDLER: std::sync::OnceLock<mdm_crash::crash_handler::CrashHandler> =
    std::sync::OnceLock::new();

/// Catch native crashes (SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT on Linux; Mach exceptions on
/// macOS) and have `reporter`'s monitor dump this process when one comes. On Linux only the
/// monitor may read this process (ptrace).
#[allow(unsafe_code)]
pub fn attach_crash_handler() -> bool {
    use mdm_crash::crash_handler::{CrashEventResult, CrashHandler, make_crash_event};
    // SAFETY: the closure runs in the signal / exception handler; it only sends the dump request
    // over the already-open socket.
    let event = unsafe { make_crash_event(|cc| CrashEventResult::Handled(crate::crash::dump(cc))) };
    match CrashHandler::attach(event) {
        Ok(h) => CRASH_HANDLER.set(h).is_ok(),
        Err(e) => {
            tracing::warn!("crash handler not attached: {e}");
            false
        }
    }
}

/// Linux: the crash monitor, once it listens, is the one process that may read this one (ptrace).
#[cfg(target_os = "linux")]
pub fn let_monitor_read(monitor: Option<u32>) {
    if let Some(h) = CRASH_HANDLER.get() {
        h.set_ptracer(monitor);
    }
}

/// macOS: the window's thread waits in the system's event loop. It does so between DDM's frames,
/// and within one while the system runs a loop of its own there: an Open or Save panel (shown on
/// that thread whichever asks for it), a menu, a window being dragged. A thread stuck in DDM's
/// code never waits there.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn window_waits_for_events() -> bool {
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRunLoopGetMain() -> *mut std::ffi::c_void;
        fn CFRunLoopIsWaiting(run_loop: *mut std::ffi::c_void) -> u8;
    }
    // SAFETY: both may be called from any thread; the main run loop lives as long as the process.
    unsafe { CFRunLoopIsWaiting(CFRunLoopGetMain()) != 0 }
}

/// Have the monitor dump this process now (a panic, a freeze): every thread, this one asking.
/// The process goes on.
pub fn dump_now() -> bool {
    use mdm_crash::crash_handler::CrashEventResult;
    CRASH_HANDLER.get().is_some_and(|h| {
        #[cfg(target_os = "linux")]
        return matches!(
            h.simulate_signal(libc::SIGUSR2 as u32),
            CrashEventResult::Handled(true)
        );
        #[cfg(target_os = "macos")]
        return h.simulate_exception(None);
        #[allow(unreachable_code)]
        {
            let _ = (h, CrashEventResult::Handled(false));
            false
        }
    })
}

/// This thread's id as the dump knows it: the tid on Linux; on macOS none (the dump's ids are
/// Mach port names of the monitor's own; the window thread is found as the main thread).
#[allow(unsafe_code)]
pub fn thread_id() -> u32 {
    #[cfg(target_os = "linux")]
    // SAFETY: a plain query.
    return unsafe { libc::gettid() } as u32;
    #[allow(unreachable_code)]
    0
}

/// Thread `tid`'s processor time and its page faults from disk so far, from /proc (crash.rs's
/// freeze notes).
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn thread_usage(tid: u32) -> Option<crate::crash::Usage> {
    let stat = std::fs::read_to_string(format!("/proc/self/task/{tid}/stat")).ok()?;
    // The fields after the name (in parentheses, and it may hold spaces), field 3 on.
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    let num = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
    let (majflt, utime, stime) = (num(12)?, num(14)?, num(15)?);
    // SAFETY: a plain query.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let hz = if hz > 0 { hz as u64 } else { 100 };
    Some(crate::crash::Usage {
        cpu_ms: (utime + stime) * 1000 / hz,
        faults: Some(majflt),
    })
}

/// macOS: not measured, since the window thread has no id there (`thread_id` is 0).
#[cfg(not(target_os = "linux"))]
pub fn thread_usage(_tid: u32) -> Option<crate::crash::Usage> {
    None
}

/// While the window is hidden (#72): glibc hands the heap's free pages back to the system
/// (`malloc_trim`); it keeps them otherwise. Other systems: nothing to do here, since macOS and
/// non-glibc allocators return free pages by themselves, and neither has a working set to trim
/// as Windows does.
#[allow(unsafe_code)]
pub fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: a plain call; it only releases memory the allocator already holds as free.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Is process `pid` still running?
#[allow(unsafe_code)]
pub fn process_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

/// The OpenGL driver in its own words, for the log and the crash reports (#280): its renderer
/// (the graphics card) and version (Mesa's carries its own: "4.6 (Core Profile) Mesa 24.0.5").
/// Windows: win32.rs.
#[allow(unsafe_code)]
pub fn gl_driver(gl: &eframe::glow::Context) -> String {
    use eframe::glow::{self, HasContext as _};
    // SAFETY: called while eframe makes the app, with its context current on this thread;
    // glGetString only reads the driver's strings.
    let (renderer, version) = unsafe {
        (
            gl.get_parameter_string(glow::RENDERER),
            gl.get_parameter_string(glow::VERSION),
        )
    };
    format!("{renderer} ({version})")
}

/// End process `pid` (a frozen DDM the user chose to close from the crash report).
#[allow(unsafe_code)]
pub fn end_process(pid: u32) -> bool {
    // SAFETY: a signal to a process id we were given.
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) == 0 }
}

/// The crash test's segmentation fault (MDM_CRASH_TEST=1, `/show crash-test:crash`).
#[allow(unsafe_code)]
pub fn crash_now() {
    // SAFETY: none: a write through a null pointer, on purpose, to test the crash reports.
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1) };
}

/// The calling thread at background priority, for work nobody waits on (hashing finished files,
/// safety.rs): on macOS the background band (its processor and disk priorities, as
/// `PRIO_DARWIN_BG`), on Linux a nice of 10 (Linux keeps a nice per thread, and 0 is the
/// calling one; its disk share is kept by the hashes' rate cap).
#[allow(unsafe_code)]
pub fn background_thread() {
    // SAFETY: plain integer arguments; 0 is the calling thread (on Linux each thread has its own
    // nice; on macOS PRIO_DARWIN_THREAD names the calling thread).
    #[cfg(target_os = "macos")]
    let _ = unsafe { libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG) };
    #[cfg(not(target_os = "macos"))]
    let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
}

/// `work` at background priority, the thread as it was after (win32.rs's counterpart): on macOS
/// the background band for its time (`PRIO_DARWIN_BG` on, then off).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn in_background<R>(work: impl FnOnce() -> R) -> R {
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            // SAFETY: plain integer arguments; 0 is the calling thread.
            let _ = unsafe { libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, 0) };
        }
    }
    // SAFETY: as above.
    let _ = unsafe { libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG) };
    let _end = End;
    work()
}

/// Linux just runs `work`: a nice once raised can't be lowered back without privilege, so the
/// Library's thread is niced as it starts and its reading threads inherit that (their reads'
/// priority is the disk's own).
#[cfg(not(target_os = "macos"))]
pub fn in_background<R>(work: impl FnOnce() -> R) -> R {
    work()
}
