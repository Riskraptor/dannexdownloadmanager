//! DDM's windows that open by themselves wait while the person can't use them: a program full
//! screen (a film, a game), a presentation, the computer locked. They open once that is over,
//! finished downloads together in one window (finish.rs) rather than one after another.
//!
//! Only windows DDM puts up by itself wait: Download complete, an archive's password, the
//! download limit's notice, a new version found. A window that answers what the person just did
//! (a link clicked in the browser, a menu) never does, nor does the countdown before the computer
//! turns off, whose Cancel must stay in reach. Downloads go on all the while.
//!
//! Where the system can't say, nothing waits: the windows open as they did before.

use std::time::{Duration, Instant};

/// Why windows wait, as the system says (`win32::person_busy`, `unix::person_busy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    /// A program fills the screen: a film, a game, a slide show.
    FullScreen,
    /// Windows' own presentation settings are on.
    Presentation,
    /// The computer is locked, its screen saver shows, or another person is signed in.
    Away,
}

/// How often the system is asked, at most: once a second, and never between frames.
const EVERY: Duration = Duration::from_secs(1);
/// How long the person must have been back before windows open: Alt+Tab past the desktop, or a
/// game's change of screen, is not "back".
const SETTLE: Duration = Duration::from_millis(1500);

/// Whether windows wait now, and what they waited for.
#[derive(Debug, Default)]
pub struct Hold {
    busy: Option<Busy>,
    looked: Option<Instant>,
    /// Since when the system has said nothing is in the way any more.
    free_since: Option<Instant>,
    /// Said instead of what the system says: pictures and tests.
    pub pretend: Option<Busy>,
}

impl Hold {
    /// Whether a window that opens by itself waits at `now`. `on`: the person's choice (Options);
    /// `here`: they are in DDM's own window (a film full screen on the other monitor is in
    /// nobody's way then); `ask`: the system's answer, asked at most once a second.
    pub fn waits(
        &mut self,
        now: Instant,
        on: bool,
        here: bool,
        ask: impl FnOnce() -> Option<Busy>,
    ) -> bool {
        if !on {
            *self = Hold::default();
            return false;
        }
        let due = self
            .looked
            .is_none_or(|t| now.saturating_duration_since(t) >= EVERY);
        if due {
            self.looked = Some(now);
            match self.pretend.or_else(ask) {
                Some(b) => {
                    if self.busy != Some(b) {
                        tracing::info!("windows that open by themselves wait: {b:?}");
                    }
                    self.busy = Some(b);
                    self.free_since = None;
                }
                None if self.busy.is_some() && self.free_since.is_none() => {
                    self.free_since = Some(now);
                }
                None => {}
            }
        }
        if self
            .free_since
            .is_some_and(|t| now.saturating_duration_since(t) >= SETTLE)
        {
            tracing::info!("windows that open by themselves open again");
            self.busy = None;
            self.free_since = None;
        }
        self.busy.is_some() && !here
    }

    /// What windows wait for now.
    pub fn busy(&self) -> Option<Busy> {
        self.busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    #[test]
    fn waits_until_the_person_has_been_back_a_moment() {
        let t = Instant::now();
        let mut h = Hold::default();
        assert!(!h.waits(t, true, false, || None));
        assert!(h.waits(at(t, 1000), true, false, || Some(Busy::FullScreen)));
        assert_eq!(h.busy(), Some(Busy::FullScreen));
        // Out of the game for a second (Alt+Tab), and in again: still waiting.
        assert!(h.waits(at(t, 2000), true, false, || None));
        assert!(h.waits(at(t, 3000), true, false, || Some(Busy::FullScreen)));
        // Over: the windows open once it has stayed so.
        assert!(h.waits(at(t, 4000), true, false, || None));
        assert!(h.waits(at(t, 5000), true, false, || None));
        assert!(!h.waits(at(t, 6000), true, false, || None));
        assert_eq!(h.busy(), None);
    }

    #[test]
    fn the_system_is_asked_once_a_second() {
        let t = Instant::now();
        let mut h = Hold::default();
        let mut asked = 0;
        for ms in (0..3000).step_by(16) {
            h.waits(at(t, ms), true, false, || {
                asked += 1;
                None
            });
        }
        assert_eq!(asked, 3);
    }

    #[test]
    fn never_in_ddms_own_window_nor_when_turned_off() {
        let t = Instant::now();
        let mut h = Hold::default();
        assert!(!h.waits(t, true, true, || Some(Busy::FullScreen)));
        // Back to the film on the other screen: it waits from there.
        assert!(h.waits(at(t, 100), true, false, || None));
        assert!(!h.waits(at(t, 200), false, false, || Some(Busy::Away)));
        assert_eq!(h.busy(), None);
    }
}
