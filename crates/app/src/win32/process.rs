//! The process and its threads: the installer's mutex, the crash handler and dumps, thread ids and
//! usage, the working set, other processes, the console of a command line, the OpenGL driver.

use super::*;

// ---- Crash reports (crash.rs, mdm-crash) -------------------------------------------------------

pub(super) static CRASH_HANDLER: std::sync::OnceLock<mdm_crash::crash_handler::CrashHandler> =
    std::sync::OnceLock::new();

/// A named mutex held while the app runs, so the installer can tell (Inno Setup's `AppMutex`)
/// and wait for `/exit` to finish before replacing or removing the program. The handle closes
/// with the process. The crash monitor holds it too (it runs the same program).
pub fn mark_running() {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "DannexDownloadManager.Running\0".encode_utf16().collect();
    // SAFETY: NUL-terminated name; the handle is deliberately kept for the process's life.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    }
}

// ---- `/exit` by a named event (mdm_ipc::exit_signal_name) --------------------------------------

/// `name` as Windows takes it: UTF-16, NUL-terminated.
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(Some(0)).collect()
}

/// Who may open the exit event: its owner (the user whose DDM it is) and the system, fully;
/// administrators, to set it and wait on it (an all-users uninstaller elevated as another
/// account). Nobody else.
const EXIT_EVENT_ACCESS: &str = "D:(A;;GA;;;OW)(A;;GA;;;SY)(A;;0x00100002;;;BA)";

/// Wait on the exit event `name` on a thread of its own, for the whole life of the process:
/// each time it is set (`/exit`, the setup), `on_exit` runs. The event lives while this process
/// (or another holding it, [`hold_exit_signal`]) does, so its being there says the app runs.
/// False when it couldn't be made.
pub fn listen_for_exit(name: &str, on_exit: impl Fn() + Send + 'static) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, INFINITE, ResetEvent, WaitForSingleObject,
    };
    let wname = wide(name);
    let sddl = wide(EXIT_EVENT_ACCESS);
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings; the descriptor Windows allocates is freed below, after
    // CreateEventW has copied it into the event.
    let event = unsafe {
        let described = ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        ) != 0;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        // Auto-reset, not set: one wake per `/exit`. Without the descriptor, the default one
        // (the user's own access) still serves `/exit` run as the user.
        let event = CreateEventW(
            if described { &sa } else { std::ptr::null() },
            0,
            0,
            wname.as_ptr(),
        );
        // Already there: held by a `/exit` that set it as the copy before this one quit, or by
        // that copy's crash monitor still closing. Not this copy's exit.
        if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            ResetEvent(event);
        }
        if described {
            LocalFree(sd);
        }
        event
    };
    if event.is_null() {
        return false;
    }
    // A handle isn't Send; its value is, and the handle stays open for the process's life.
    let handle = event as usize;
    std::thread::Builder::new()
        .name("ddm-exit-signal".into())
        .spawn(move || {
            loop {
                // SAFETY: the event's handle, never closed.
                let woke = unsafe { WaitForSingleObject(handle as _, INFINITE) };
                if woke != 0 {
                    return; // WAIT_OBJECT_0 is 0; anything else: the handle is unusable
                }
                on_exit();
            }
        })
        .is_ok()
}

/// Set the exit event `name`: the copy waiting on it saves and quits. False when none is (no
/// copy runs, or one of Dannex 2.0.1 or earlier, which knows only the command channel).
pub fn signal_exit(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let wname = wide(name);
    // SAFETY: NUL-terminated name; the handle is checked and closed.
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, wname.as_ptr());
        if event.is_null() {
            return false;
        }
        let set = SetEvent(event) != 0;
        CloseHandle(event);
        set
    }
}

/// Whether a copy still holds the exit event `name` (the app, or its crash monitor).
pub fn exit_signal_held(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SYNCHRONIZATION_SYNCHRONIZE};
    let wname = wide(name);
    // SAFETY: NUL-terminated name; the handle is checked and closed.
    unsafe {
        let event = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, wname.as_ptr());
        if event.is_null() {
            return false;
        }
        CloseHandle(event);
        true
    }
}

/// The crash monitor: keep the app's exit event (when there is one) and the setup's mutex
/// ([`mark_running`]) for as long as it lives, so `/exit` and the setup wait for it too: it
/// runs the same program, which can't be replaced while it does. It ends moments after the app.
pub fn hold_exit_signal(name: &str) {
    use windows_sys::Win32::System::Threading::{OpenEventW, SYNCHRONIZATION_SYNCHRONIZE};
    let wname = wide(name);
    // SAFETY: NUL-terminated name; the handle is deliberately kept for the process's life.
    unsafe {
        OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, wname.as_ptr());
    }
    mark_running();
}

/// Catch native crashes (access violations, stack overflows, … : Windows' structured exceptions)
/// and have `reporter`'s monitor dump this process when one comes. False when it can't attach.
pub fn attach_crash_handler(reporter: std::sync::Arc<mdm_crash::client::Reporter>) -> bool {
    use mdm_crash::crash_handler::{CrashEventResult, CrashHandler, make_crash_event};
    // SAFETY: the closure runs in the exception's context; it only sends the dump request over
    // the already-open socket (no allocation needed by minidumper's request).
    let event = unsafe { make_crash_event(move |cc| CrashEventResult::Handled(reporter.dump(cc))) };
    match CrashHandler::attach(event) {
        Ok(h) => CRASH_HANDLER.set(h).is_ok(),
        Err(e) => {
            tracing::warn!("crash handler not attached: {e}");
            false
        }
    }
}

/// Have the monitor dump this process now (a panic, a freeze): every thread, this one asking.
/// The process goes on.
pub fn dump_now() -> bool {
    CRASH_HANDLER.get().is_some_and(|h| {
        matches!(
            h.simulate_exception(None),
            mdm_crash::crash_handler::CrashEventResult::Handled(true)
        )
    })
}

/// This thread's id as Windows (and so the dump) knows it.
pub fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Give this process's working set back to the system while the window is hidden (#72): the
/// pages go to the standby list, still in RAM, and come back on first touch (soft faults, no
/// disk). What Task Manager's "Memory" column shows for a tray app is this working set.
pub fn trim_working_set() {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: a plain call on this process's own pseudo-handle.
    let ok = unsafe { EmptyWorkingSet(GetCurrentProcess()) } != 0;
    if !ok {
        tracing::debug!("EmptyWorkingSet failed");
    }
}

/// Thread `tid`'s processor time so far, and this process's page faults so far (soft ones
/// included: Windows counts no hard faults per process here): crash.rs's freeze notes.
pub fn thread_usage(tid: u32) -> Option<crate::crash::Usage> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
    };
    // 100 ns units to ms.
    let ms = |t: FILETIME| (((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) / 10_000;
    // SAFETY: the handle is checked and closed; the out-parameters are locals of the right size.
    unsafe {
        let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if h.is_null() {
            return None;
        }
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (z, z, z, z);
        let ok = GetThreadTimes(h, &mut created, &mut exited, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let faults = (GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) != 0)
            .then_some(m.PageFaultCount as u64);
        Some(crate::crash::Usage {
            cpu_ms: ms(kernel) + ms(user),
            faults,
        })
    }
}

/// Is process `pid` still running?
pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked and closed.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        running
    }
}

/// The command line in this windowed program (main.rs, `dannexdownloadmanager-cli`'s
/// launcher started it): the console it was started from, for what it prints and reads and for
/// Ctrl+C. Input and output the launcher handed over stay as they are (a file, a pipe, the console
/// itself); only those it didn't have get the console's. With the launcher's process id, this
/// process ends when the launcher does first (killed): nothing else would wait for it.
pub fn cli_console(launcher: Option<u32>) {
    use windows_sys::Win32::Foundation::{
        GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetStdHandle,
    };
    use windows_sys::Win32::System::Threading::{
        INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    let usable = |h: HANDLE| !h.is_null() && h != INVALID_HANDLE_VALUE;
    let ids = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    // SAFETY: plain queries and settings of this process's standard handles; the names are
    // NUL-terminated, and the handles opened are kept for the process's life.
    unsafe {
        let given = ids.map(|id| GetStdHandle(id));
        if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            for (id, h) in ids.into_iter().zip(given) {
                if usable(h) {
                    SetStdHandle(id, h);
                } else if !usable(GetStdHandle(id)) {
                    let name = if id == STD_INPUT_HANDLE {
                        "CONIN$\0"
                    } else {
                        "CONOUT$\0"
                    };
                    let name: Vec<u16> = name.encode_utf16().collect();
                    let console = CreateFileW(
                        name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        0,
                        std::ptr::null_mut(),
                    );
                    if usable(console) {
                        SetStdHandle(id, console);
                    }
                }
            }
        }
        let watched = launcher.map_or(std::ptr::null_mut(), |pid| {
            OpenProcess(PROCESS_SYNCHRONIZE, 0, pid)
        });
        if !watched.is_null() {
            // A handle isn't Send; its value is, and the handle stays open.
            let watched = watched as usize;
            std::thread::spawn(move || {
                WaitForSingleObject(watched as HANDLE, INFINITE);
                std::process::exit(1);
            });
        }
    }
}

/// The OpenGL driver in its own words, for the log and the crash reports (#280): its renderer
/// (the graphics card) and version, which on Windows carries the driver's build (Intel's
/// "4.6.0 - Build 31.0.101.…", NVIDIA's "4.6.0 NVIDIA 5xx.xx"). Linux and macOS: unix.rs.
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
pub fn end_process(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: the handle is checked and closed.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = TerminateProcess(h, 1) != 0;
        CloseHandle(h);
        ok
    }
}

/// The crash test's access violation (MDM_CRASH_TEST=1, `/show crash-test:crash`).
pub fn crash_now() {
    // SAFETY: none: a write through a null pointer, on purpose, to test the crash reports.
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1) };
}

// ---- Background work (safety.rs) ----------------------------------------------------------------

/// The calling thread in Windows' background mode: its processor, disk and memory priorities
/// lowered, so hashing a large finished file never slows what the person is doing.
pub fn background_thread() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
    };
    // SAFETY: the pseudo-handle of the calling thread, always valid; no memory is passed.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

/// `work` with the calling thread in Windows' background mode, the thread back as it was after
/// (also when `work` panics): for work that waits on the disk anyway, as the Library's reads. A
/// thread left in that mode has its memory taken first when the system runs short of it, and read
/// back from the disk at the lowest priority, behind everything else: a Library pass with no file
/// at all took 344 s to make its snapshot so. Already in background mode, it stays so.
pub fn in_background<R>(work: impl FnOnce() -> R) -> R {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        THREAD_MODE_BACKGROUND_END,
    };
    struct End(bool);
    impl Drop for End {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: the pseudo-handle of the calling thread, always valid.
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) };
            }
        }
    }
    // SAFETY: as above. It fails when the thread is in background mode already: then it isn't
    // ended here either.
    let began = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) } != 0;
    let _end = End(began);
    work()
}

#[cfg(test)]
mod background_tests {
    use windows_sys::Win32::Foundation::{ERROR_THREAD_MODE_ALREADY_BACKGROUND, GetLastError};
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        THREAD_MODE_BACKGROUND_END,
    };

    /// Whether the calling thread is in background mode (beginning it again fails then); left
    /// as it was.
    fn in_background_mode() -> bool {
        // SAFETY: the calling thread's pseudo-handle.
        unsafe {
            if SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) != 0 {
                SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
                return false;
            }
            GetLastError() == ERROR_THREAD_MODE_ALREADY_BACKGROUND
        }
    }

    #[test]
    fn background_mode_lasts_as_long_as_the_work() {
        std::thread::spawn(|| {
            assert!(!in_background_mode());
            assert!(super::in_background(in_background_mode));
            assert!(!in_background_mode(), "ended with the work");
            // Inside another: the outer one's mode kept to its end.
            let (inner, after_inner) = super::in_background(|| {
                (
                    super::in_background(in_background_mode),
                    in_background_mode(),
                )
            });
            assert!(inner && after_inner);
            assert!(!in_background_mode());
            // Ended when the work panics too.
            let _ = std::panic::catch_unwind(|| super::in_background(|| panic!("work failed")));
            assert!(!in_background_mode());
        })
        .join()
        .unwrap();
    }
}

#[cfg(test)]
mod exit_signal_tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// A name no other test, copy or DDM uses.
    fn test_name(what: &str) -> String {
        format!(
            "Local\\DannexDownloadManager.Exit.test-{what}-{}-{}",
            std::process::id(),
            mdm_ipc::random_token()
        )
    }

    /// `/exit`'s way without the command channel: nothing answers before a copy listens; once
    /// one does, its event is there, and each setting of it runs the copy's exit once.
    #[test]
    fn an_exit_signal_reaches_the_copy_listening() {
        let name = test_name("reach");
        assert!(!signal_exit(&name), "no copy listens yet");
        assert!(!exit_signal_held(&name));
        let (tx, rx) = channel();
        assert!(listen_for_exit(&name, move || {
            let _ = tx.send(());
        }));
        assert!(exit_signal_held(&name));
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "nothing asked yet"
        );
        assert!(signal_exit(&name));
        rx.recv_timeout(Duration::from_secs(5))
            .expect("the exit ran");
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "once per signal"
        );
        assert!(signal_exit(&name));
        rx.recv_timeout(Duration::from_secs(5))
            .expect("and again for the next one");
        // Another copy's name reaches nobody.
        assert!(!signal_exit(&test_name("other")));
    }

    /// The event left set by a `/exit` for the copy before (it quit before it woke) isn't taken
    /// by the next copy as its own exit.
    #[test]
    fn a_signal_left_for_the_copy_before_is_not_taken() {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::CreateEventW;
        let name = test_name("left");
        let wname = wide(&name);
        // SAFETY: NUL-terminated name; the handle is closed below.
        let earlier = unsafe { CreateEventW(std::ptr::null(), 0, 1, wname.as_ptr()) };
        assert!(!earlier.is_null());
        let (tx, rx) = channel();
        assert!(listen_for_exit(&name, move || {
            let _ = tx.send(());
        }));
        // SAFETY: our own handle.
        unsafe { CloseHandle(earlier) };
        assert!(
            rx.recv_timeout(Duration::from_millis(500)).is_err(),
            "the earlier copy's exit"
        );
        assert!(signal_exit(&name));
        rx.recv_timeout(Duration::from_secs(5))
            .expect("this copy's own");
    }
}
