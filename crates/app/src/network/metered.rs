//! Is the connection metered? The system's own answer, watched on a thread of its own: Windows'
//! connection cost (what Settings → Network → "Metered connection" sets, and what Windows sets by
//! itself for a phone's hotspot or mobile data), NetworkManager's Metered property on Linux.
//! macOS has no such question DDM can ask yet: it says so where the setting is.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the system is asked (a few milliseconds each time).
const EVERY: Duration = Duration::from_secs(5);

/// What a connection costs, as the system says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Data is counted or charged (a fixed or variable plan, roaming).
    pub metered: bool,
    pub roaming: bool,
    /// The plan's data limit (set in the system's settings) is near, or passed.
    pub near_limit: bool,
    pub over_limit: bool,
}

/// What DDM knows of the cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Known {
    /// Not asked yet.
    #[default]
    Unknown,
    /// The system answered.
    Is(Cost),
    /// This system can't say (macOS; a Linux without NetworkManager).
    CantTell,
}

impl Known {
    pub fn metered(self) -> bool {
        matches!(self, Known::Is(c) if c.metered)
    }
}

/// Whether this system can tell a metered connection at all (the settings grey out without).
pub const CAN_TELL: bool = cfg!(any(windows, target_os = "linux"));

/// The system's answer now (blocking: a COM or D-Bus call). `MDM_TEST_METERED` (tests and the
/// screenshots' test copies) answers instead: 1 metered, 0 not.
pub fn ask() -> Known {
    if let Ok(v) = std::env::var("MDM_TEST_METERED") {
        return Known::Is(Cost {
            metered: v.trim() == "1",
            ..Cost::default()
        });
    }
    #[cfg(windows)]
    {
        crate::win32::connection_cost().map_or(Known::CantTell, Known::Is)
    }
    // NetworkManager's word, over the system bus.
    #[cfg(target_os = "linux")]
    {
        crate::unix::connection_cost().map_or(Known::CantTell, Known::Is)
    }
    // macOS: Network.framework's "expensive" path would say; DDM doesn't ask it yet.
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Known::CantTell
    }
}

/// The watch: started at the first look, then asking every few seconds.
#[derive(Clone, Default)]
pub struct Watch {
    shared: Shared,
}

/// The cost as last seen, and when the watch started.
type Shared = Arc<(Mutex<(Known, Option<Instant>)>, std::sync::Condvar)>;

/// The longest the first look waits for the system's first answer, from the watch's start.
const FIRST: Duration = Duration::from_millis(500);

impl Watch {
    /// The cost as last seen (the watch started if it isn't). The first look waits for the
    /// system's first answer a moment (a download started at once, a queue at DDM's start, must
    /// not slip through on a metered line): the question is asked on the watch's own thread,
    /// never on the window's (COM there is the window's). DDM starts the watch first of all
    /// ([`Self::begin`]), so that the answer is there by the first look.
    pub fn now(&self) -> Known {
        self.begin();
        let (lock, cv) = &*self.shared;
        let s = lock.lock().unwrap();
        let left = match (s.0, s.1) {
            (Known::Unknown, Some(began)) => FIRST.saturating_sub(began.elapsed()),
            _ => Duration::ZERO,
        };
        if left.is_zero() {
            return s.0;
        }
        cv.wait_timeout_while(s, left, |s| s.0 == Known::Unknown)
            .map(|(s, _)| s.0)
            .unwrap_or_else(|e| e.into_inner().0.0)
    }

    /// Start the watch, if it isn't: its first answer comes on its own thread.
    pub fn begin(&self) {
        let mut s = self.shared.0.lock().unwrap();
        if s.1.is_some() {
            return;
        }
        let shared = self.shared.clone();
        let started = std::thread::Builder::new()
            .name("netcost".into())
            .spawn(move || watch(shared));
        // No thread for it (the system out of memory): not known, and not waited for.
        let now = Instant::now();
        s.1 = Some(match started {
            Ok(_) => now,
            Err(_) => now.checked_sub(FIRST).unwrap_or(now),
        });
    }
}

fn watch(shared: Shared) {
    // A change counts once it is seen twice in a row (a connection switching over).
    let mut pending: Option<Known> = None;
    loop {
        let seen = ask();
        {
            let (lock, cv) = &*shared;
            let mut s = lock.lock().unwrap();
            cv.notify_all();
            if s.0 == Known::Unknown {
                s.0 = seen;
                if let Known::Is(c) = seen {
                    tracing::info!("connection cost: {c:?}");
                }
            } else if seen != s.0 {
                if pending == Some(seen) {
                    tracing::info!("connection cost changed: {seen:?}");
                    s.0 = seen;
                    pending = None;
                } else {
                    pending = Some(seen);
                }
            } else {
                pending = None;
            }
        }
        std::thread::sleep(EVERY);
    }
}
