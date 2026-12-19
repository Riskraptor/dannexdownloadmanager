//! Keeping the computer awake: while a queue that wakes it runs (Scheduler), and while anything
//! downloads (Options → Downloads), one rule for both. The screen may go off; a torrent that is
//! only sharing lets the computer sleep, and so does a download nothing has come in for a while
//! (a dead server, a torrent without peers): it would never sleep again.

use std::time::{Duration, Instant};

/// A download is waited for this long after its last bytes.
const QUIET: Duration = Duration::from_secs(5 * 60);

/// Why the computer stays awake (the system's list of what keeps it awake shows it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why<'a> {
    /// The queue of this name runs, one that wakes the computer.
    Queue(&'a str),
    Downloads,
}

/// Whether the running downloads are getting anywhere.
#[derive(Debug, Default)]
pub struct Moving {
    /// When bytes last came, or the first of them started.
    last: Option<Instant>,
}

impl Moving {
    /// A look at `now`: `running`, any download or work on a file is under way; `coming`, bytes
    /// came since the last look (or files are worked on).
    pub fn look(&mut self, running: bool, coming: bool, now: Instant) -> bool {
        if !running {
            self.last = None;
            return false;
        }
        if coming || self.last.is_none() {
            self.last = Some(now);
        }
        self.last
            .is_some_and(|t| now.saturating_duration_since(t) < QUIET)
    }
}

/// Why to stay awake now, if so: `queue`, a running queue that wakes the computer; `moving`,
/// downloads getting somewhere; `on`, Options → Downloads' switch.
pub fn why<'a>(queue: Option<&'a str>, moving: bool, on: bool) -> Option<Why<'a>> {
    match queue {
        Some(q) => Some(Why::Queue(q)),
        None => (moving && on).then_some(Why::Downloads),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any download keeps the computer awake (only a queue that wakes it did), until it ends.
    #[test]
    fn a_running_download_keeps_the_computer_awake() {
        let now = Instant::now();
        let mut m = Moving::default();
        let moving = m.look(true, false, now);
        assert_eq!(why(None, moving, true), Some(Why::Downloads));
        assert_eq!(why(None, moving, false), None, "switched off");
        assert_eq!(why(Some("Night"), moving, false), Some(Why::Queue("Night")));
        let moving = m.look(false, false, now);
        assert_eq!(why(None, moving, true), None, "done");
    }

    /// One nothing comes in for lets it sleep after a while, and not before; bytes again keep
    /// it awake again.
    #[test]
    fn a_download_that_gets_nowhere_lets_it_sleep() {
        let t0 = Instant::now();
        let mut m = Moving::default();
        assert!(m.look(true, true, t0));
        assert!(m.look(true, false, t0 + QUIET - Duration::from_secs(1)));
        assert!(!m.look(true, false, t0 + QUIET));
        assert!(!m.look(true, false, t0 + 2 * QUIET));
        assert!(m.look(true, true, t0 + 2 * QUIET));
    }
}
