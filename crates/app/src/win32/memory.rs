//! The system's memory: how much of it is free, and how much programs have asked for (the commit
//! charge) against what the memory and the page file can hold, with a process's own share; and
//! how a process ended. For the crash reports (crash.rs, crashui.rs) and DDM easing off while the
//! system is short of memory (lowmem.rs).

use std::time::Duration;

use mdm_crash::protocol::Memory;

use super::*;

/// The system's memory now, with process `pid`'s private bytes (this process's when None; none
/// when the other can't be opened).
pub fn memory_now(pid: Option<u32>) -> Option<Memory> {
    use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    // SAFETY: the out-parameter is a zeroed local, its size given.
    let p = unsafe {
        let mut p: PERFORMANCE_INFORMATION = zeroed();
        p.cb = size_of::<PERFORMANCE_INFORMATION>() as u32;
        (GetPerformanceInfo(&mut p, p.cb) != 0).then_some(p)
    }?;
    let page = p.PageSize as u64;
    Some(Memory {
        total: p.PhysicalTotal as u64 * page,
        available: p.PhysicalAvailable as u64 * page,
        committed: Some(p.CommitTotal as u64 * page),
        commit_limit: Some(p.CommitLimit as u64 * page),
        private: private_bytes(pid),
    })
}

/// Process `pid`'s private bytes (its own memory, in RAM or in the page file): this process's
/// when None.
fn private_bytes(pid: Option<u32>) -> Option<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };
    // SAFETY: the handle is checked, and closed when it was opened here (the pseudo-handle of
    // this process needs no closing); the out-parameter is a zeroed local, its size given.
    unsafe {
        let other = pid.filter(|&p| p != GetCurrentProcessId());
        let h = match other {
            Some(pid) => OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid),
            None => GetCurrentProcess(),
        };
        if h.is_null() {
            return None;
        }
        let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = GetProcessMemoryInfo(h, (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb) != 0;
        if other.is_some() {
            CloseHandle(h);
        }
        // Nothing for a process that has ended (its handle held elsewhere keeps it listed).
        (ok && m.PrivateUsage > 0).then_some(m.PrivateUsage as u64)
    }
}

/// Another process held open to read how it ended: the crash monitor's hold on the app. An app
/// the system stopped at once (a request for memory that failed ends it so) says nothing first;
/// its exit code is all that is left.
pub struct ProcessWatch(usize);

impl ProcessWatch {
    pub fn open(pid: u32) -> Option<ProcessWatch> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        };
        // SAFETY: a plain call; the handle is checked here and closed on drop.
        let h = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        (!h.is_null()).then_some(ProcessWatch(h as usize))
    }

    /// The process's exit code once it has ended, waiting up to `wait` for that; None while it
    /// still runs.
    pub fn exit_code(&self, wait: Duration) -> Option<u32> {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        let ms = wait.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        let h = self.0 as windows_sys::Win32::Foundation::HANDLE;
        // SAFETY: the handle is ours until drop; the out-parameter is a local.
        unsafe {
            if WaitForSingleObject(h, ms) != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0u32;
            (GetExitCodeProcess(h, &mut code) != 0).then_some(code)
        }
    }
}

impl Drop for ProcessWatch {
    fn drop(&mut self) {
        // SAFETY: the handle opened in `open`, closed once.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(
                self.0 as windows_sys::Win32::Foundation::HANDLE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_memory_and_this_processs_share() {
        let m = memory_now(None).expect("measured");
        assert!(m.total > 0 && m.available <= m.total, "{m:?}");
        let (committed, limit) = (m.committed.unwrap(), m.commit_limit.unwrap());
        assert!(committed > 0 && committed <= limit, "{m:?}");
        assert!(m.private.unwrap() > 0, "{m:?}");
        // Its own id: this process's share.
        assert!(private_bytes(Some(std::process::id())).unwrap() > 0);
        // A process that isn't there: the system's memory all the same, no share.
        assert_eq!(memory_now(Some(u32::MAX - 3)).unwrap().private, None);
    }

    #[test]
    fn how_a_process_ended() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // The child's handle, held by `Child` until waited for, keeps its exit code readable.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "exit", "7"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let watch = ProcessWatch::open(child.id()).expect("opened");
        assert_eq!(watch.exit_code(Duration::from_secs(20)), Some(7));
        let _ = child.wait();
        // A process that still runs: none yet.
        let me = ProcessWatch::open(std::process::id()).unwrap();
        assert_eq!(me.exit_code(Duration::ZERO), None);
    }
}
