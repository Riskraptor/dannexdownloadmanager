//! The system's memory, as win32.rs measures it on Windows: how much is free, how much is in use
//! against what the memory and swap can hold, and a process's own share; Linux from /proc, macOS
//! from sysctl. For the crash reports (crash.rs, crashui.rs) and DDM easing off while the system
//! is short of memory (lowmem.rs).

use std::time::Duration;

use mdm_crash::protocol::Memory;

/// The system's memory now, with process `pid`'s own (this process's when None).
///
/// Linux promises programs more memory than it has (overcommit), so its own commit figures
/// (`Committed_AS` past `CommitLimit`) say nothing of trouble. What it runs out of is memory and
/// swap together: what is in use of both stands for the commit charge, their sum for its limit.
/// When both are full its out-of-memory killer ends a program.
#[cfg(target_os = "linux")]
pub fn memory_now(pid: Option<u32>) -> Option<Memory> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb = |name: &str| field_kb(&info, name);
    let total = kb("MemTotal")?;
    let available = kb("MemAvailable")?;
    let (swap, swap_free) = (kb("SwapTotal").unwrap_or(0), kb("SwapFree").unwrap_or(0));
    let status = match pid {
        Some(pid) => std::fs::read_to_string(format!("/proc/{pid}/status")),
        None => std::fs::read_to_string("/proc/self/status"),
    };
    // A process's own memory: its anonymous pages in RAM and what of it is in swap.
    let private = status.ok().and_then(|s| {
        let anon = field_kb(&s, "RssAnon")?;
        Some(anon + field_kb(&s, "VmSwap").unwrap_or(0))
    });
    Some(Memory {
        total,
        available,
        committed: Some(total.saturating_sub(available) + swap.saturating_sub(swap_free)),
        commit_limit: Some(total + swap),
        private,
    })
}

/// Field `name` of a /proc file ("MemTotal:  16314136 kB"), in bytes.
#[cfg(target_os = "linux")]
fn field_kb(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let v = l.strip_prefix(name)?.strip_prefix(':')?;
        Some(v.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
    })
}

/// macOS: its memory and the share of it the system counts free (`kern.memorystatus_level`, what
/// Activity Monitor's memory pressure shows). No commit limit (swap grows as needed, on the disk
/// that has room) and no process's share without Mach calls: those stay unknown.
#[cfg(target_os = "macos")]
pub fn memory_now(_pid: Option<u32>) -> Option<Memory> {
    let total: u64 = sysctl("hw.memsize\0")?;
    let level: u32 = sysctl("kern.memorystatus_level\0")?;
    Some(Memory {
        total,
        available: total / 100 * u64::from(level.min(100)),
        committed: None,
        commit_limit: None,
        private: None,
    })
}

/// A number from sysctl by its NUL-terminated name.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn sysctl<T: Copy + Default>(name: &str) -> Option<T> {
    let mut value = T::default();
    let mut len = std::mem::size_of::<T>();
    // SAFETY: a NUL-terminated name; the out-parameter is a local of the size given.
    let ok = unsafe {
        libc::sysctlbyname(
            name.as_ptr().cast(),
            (&raw mut value).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    } == 0;
    (ok && len == std::mem::size_of::<T>()).then_some(value)
}

/// Other systems: not measured.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn memory_now(_pid: Option<u32>) -> Option<Memory> {
    None
}

/// How another process ended (win32.rs reads the app's exit code for the crash monitor). Here only
/// a process's parent can learn that, and the monitor isn't the app's parent (the app starts it):
/// nothing to hold.
pub struct ProcessWatch;

impl ProcessWatch {
    pub fn open(_pid: u32) -> Option<ProcessWatch> {
        None
    }

    pub fn exit_code(&self, _wait: Duration) -> Option<u32> {
        None
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn the_systems_memory_and_this_processs_share() {
        let m = memory_now(None).expect("measured");
        assert!(m.total > 0 && m.available <= m.total, "{m:?}");
        assert!(m.committed.unwrap() <= m.commit_limit.unwrap(), "{m:?}");
        assert!(m.private.unwrap() > 0, "{m:?}");
        assert_eq!(
            field_kb("MemTotal:       16314136 kB\nMemFree: 1 kB", "MemTotal"),
            Some(16314136 * 1024)
        );
        assert_eq!(field_kb("MemTotalX: 5 kB", "MemTotal"), None);
    }
}
