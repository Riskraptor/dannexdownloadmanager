//! The main window brought back from the notification area, where the system takes a moment to
//! say how it stands (X11): it may read minimized, and not maximized, until it settles.

use std::time::{Duration, Instant};

/// How long a window brought back may take to settle.
const SETTLES: Duration = Duration::from_millis(1500);

#[derive(Debug, Default)]
#[cfg_attr(windows, allow(dead_code))]
pub struct Back {
    /// It read minimized at the last look.
    minimized: bool,
    /// When it was last brought back.
    at: Option<Instant>,
    /// It was maximized as it was hidden: to be made so again.
    maximize: bool,
}

#[cfg_attr(windows, allow(dead_code))]
impl Back {
    /// Brought back at `now`; `maximized` as it was when it went.
    pub fn shown(&mut self, maximized: bool, now: Instant) {
        self.at = Some(now);
        self.maximize = maximized;
    }

    /// Whether what the window reads isn't to be trusted yet.
    pub fn settling(&self, now: Instant) -> bool {
        self.at.is_some_and(|t| now.duration_since(t) < SETTLES)
    }

    /// True when the person minimized it just now: it reads so, read otherwise before, and isn't
    /// only being brought back (the window vanished again right after it came).
    pub fn minimized_now(&mut self, reads: bool, now: Instant) -> bool {
        let was = std::mem::replace(&mut self.minimized, reads);
        reads && !was && !self.settling(now)
    }

    /// Whether to ask for a maximized window (again): until it reads so, while it settles. The
    /// window manager forgets it when a window is hidden, and takes no word of it before the
    /// window is there.
    pub fn maximize_again(&mut self, reads: Option<bool>, now: Instant) -> bool {
        if reads == Some(true) || !self.settling(now) {
            self.maximize = false;
        }
        self.maximize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_brought_back_does_not_vanish_again() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let mut w = Back::default();
        assert!(!w.minimized_now(false, at(0)));
        assert!(w.minimized_now(true, at(10)), "minimized by the person");
        assert!(!w.minimized_now(true, at(20)), "once");
        // Brought back: it reads normal, minimized a frame later, then normal.
        w.shown(false, at(5000));
        assert!(!w.minimized_now(false, at(5000)));
        assert!(!w.minimized_now(true, at(5016)));
        assert!(!w.minimized_now(false, at(5100)));
        assert!(w.minimized_now(true, at(9000)), "and by the person again");
    }

    #[test]
    fn maximized_again_once_the_window_is_there() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let mut w = Back::default();
        assert!(!w.maximize_again(Some(false), at(0)));
        w.shown(true, at(0));
        assert!(w.maximize_again(Some(false), at(0)));
        assert!(w.maximize_again(None, at(16)));
        assert!(!w.maximize_again(Some(true), at(100)));
        assert!(
            !w.maximize_again(Some(false), at(200)),
            "made smaller since by the person"
        );
        // A window manager that has no such thing isn't asked for ever.
        w.shown(true, at(0));
        assert!(!w.maximize_again(Some(false), at(3000)));
    }
}
