//! The system's memory as DDM goes by it: measured for the crash reports (a freeze's, the
//! monitor's when the app ends), and whether the system is short of it now, so that what can wait
//! does (a thumbnail, a thread nobody waits on) rather than DDM asking for memory the system
//! hasn't got. The measures are win32.rs's and unix.rs's, the thresholds mdm-crash's.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use mdm_crash::memory::Short;
use mdm_crash::protocol::Memory;

/// The system's name as the reports' session gives it.
pub const OS: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};

/// How long a measure is taken as still true by [`short`].
const FRESH: Duration = Duration::from_secs(5);

/// The system's memory now, with process `pid`'s own share (this process's when None).
///
/// `MDM_TEST_LOW_MEMORY=1` makes it a system out of memory (its commit limit reached, 380 MB
/// free), DDM's own share as it is: the reports' and the easing off's checks and screenshots
/// (the crash monitor, started by the app, has it too).
pub fn now(pid: Option<u32>) -> Option<Memory> {
    #[cfg(windows)]
    let m = crate::win32::memory_now(pid);
    #[cfg(unix)]
    let m = crate::unix::memory_now(pid);
    if std::env::var_os("MDM_TEST_LOW_MEMORY").is_some_and(|v| v == "1") {
        const MB: u64 = 1 << 20;
        return Some(Memory {
            total: 16_384 * MB,
            available: 380 * MB,
            committed: Some(23_000 * MB),
            commit_limit: Some(23_600 * MB),
            private: m.and_then(|m| m.private),
        });
    }
    m
}

/// The last measure's time and verdict.
static LAST: Mutex<Option<(Instant, Option<Short>)>> = Mutex::new(None);

/// How short of memory the system is (measured at most every few seconds); None when it has
/// enough, or can't say. The log says when it becomes short and when it has enough again.
pub fn short() -> Option<Short> {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, verdict)) = *last
        && at.elapsed() < FRESH
    {
        return verdict;
    }
    let m = now(None);
    let verdict = m.as_ref().and_then(mdm_crash::memory::short);
    let changed = match *last {
        Some((_, was)) => was != verdict,
        None => verdict.is_some(),
    };
    if changed {
        match (verdict, &m) {
            (Some(_), Some(m)) => tracing::warn!(
                "memory: the system is short of it ({}): DDM eases off",
                mdm_crash::memory::describe(m, OS)
            ),
            _ => tracing::info!("memory: the system has enough again"),
        }
    }
    *last = Some((Instant::now(), verdict));
    verdict
}

/// Of two looks at the memory moments apart, the one that shows the system shorter of it, with
/// the app's share from either: an app that just ended has given its memory back by the time it
/// is looked at after (the crash monitor's measure).
pub fn worse(now: Option<Memory>, before: Option<Memory>) -> Option<Memory> {
    let (Some(now), Some(before)) = (now, before) else {
        return now.or(before);
    };
    let key = |m: &Memory| {
        let rank = match mdm_crash::memory::short(m) {
            Some(Short::Out) => 2,
            Some(Short::Nearly) => 1,
            None => 0,
        };
        let full = m
            .commit_share()
            .unwrap_or(0.0)
            .max(f64::from(m.load()) / 100.0);
        (rank, full)
    };
    let (mut pick, other) = if key(&before) > key(&now) {
        (before, now)
    } else {
        (now, before)
    };
    pick.private = pick.private.or(other.private);
    Some(pick)
}

#[cfg(test)]
mod tests {
    use mdm_crash::protocol::Memory;

    const GB: u64 = 1 << 30;

    #[test]
    fn the_look_that_shows_the_system_shorter_of_memory() {
        let before = Memory {
            total: 16 * GB,
            available: GB / 4,
            committed: Some(23 * GB),
            commit_limit: Some(24 * GB),
            private: Some(GB),
        };
        // The app gone: its memory given back, its share no longer readable.
        let after = Memory {
            available: 2 * GB,
            committed: Some(20 * GB),
            private: None,
            ..before
        };
        assert_eq!(super::worse(Some(after), Some(before)), Some(before));
        // Shorter now: now's, with the share from before.
        let worse_now = Memory {
            available: GB / 8,
            private: None,
            ..before
        };
        let got = super::worse(Some(worse_now), Some(before)).unwrap();
        assert_eq!((got.available, got.private), (GB / 8, Some(GB)));
        assert_eq!(super::worse(None, Some(before)), Some(before));
        assert_eq!(super::worse(None, None), None);
    }

    #[test]
    fn the_systems_memory_is_measured() {
        let m = super::now(None).expect("measured here");
        assert!(m.total > 0 && m.available <= m.total, "{m:?}");
        // Measured once, then taken as true for a while: the same answer at once.
        assert_eq!(super::short(), super::short());
    }
}
