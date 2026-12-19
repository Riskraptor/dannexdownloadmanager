//! What comes once the downloads are done: the computer turned off, DDM closed, the dial-up
//! connection ended. A queue's "when done" (Scheduler), one download's (its progress window) and
//! the menu's "When all downloads are done" all come here, and none acts while anything is still
//! going: another download, an archive being extracted, a file being converted or moved. Then a
//! countdown, which anything new that starts takes back.

use std::time::{Duration, Instant};

use crate::queue::{TurnOff, WhenDone};

/// The countdown before the computer is turned off, and before DDM only closes.
pub const TURN_OFF: Duration = Duration::from_secs(30);
pub const CLOSE: Duration = Duration::from_secs(10);

/// What is still going, which the end waits for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Going {
    /// Downloads running, or that a running queue, the network or a limit will start by itself.
    pub downloads: usize,
    /// Archives being extracted, files converted, sent, moved or renamed, a site explored.
    pub files: bool,
}

impl Going {
    pub fn any(&self) -> bool {
        self.downloads > 0 || self.files
    }
}

/// What was asked for, until it is done or taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Then {
    pub what: WhenDone,
    /// A queue or a download that asked is done: it acts as soon as nothing is going. Chosen in
    /// the menu it isn't ready before something ran: nobody turns off a computer on which
    /// nothing is being done by choosing what comes after.
    ready: bool,
    /// By the menu: a person at the computer who stops the last download isn't done.
    chosen: bool,
    /// The countdown's end, while it runs.
    until: Option<Instant>,
    /// The window saying what it waits for was read (OK): not shown again.
    pub read: bool,
}

/// What there is to do at this look ([`Then::look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing yet.
    Wait,
    /// The countdown runs, this much left.
    Count(Duration),
    /// Now.
    Act,
}

/// Both asked for: everything either wants, the later one's way to turn the computer off.
pub fn both(a: WhenDone, b: WhenDone) -> WhenDone {
    WhenDone {
        hang_up: a.hang_up || b.hang_up,
        exit: a.exit || b.exit,
        turn_off: b.turn_off.or(a.turn_off),
        force: if b.turn_off.is_some() {
            b.force
        } else {
            a.force
        },
    }
}

/// Whether there is anything to do at all.
pub fn is_nothing(w: &WhenDone) -> bool {
    !w.hang_up && !w.exit && w.turn_off.is_none()
}

impl Then {
    /// Asked by a queue or a download that just ended.
    pub fn asked(what: WhenDone) -> Then {
        Then {
            what,
            ready: true,
            chosen: false,
            until: None,
            read: false,
        }
    }

    /// Chosen in the menu, for when the downloads that run now (or start later) are done.
    pub fn chosen(what: WhenDone) -> Then {
        Then {
            ready: false,
            chosen: true,
            // Its tick in the menu says it: no window of its own while it waits.
            read: true,
            ..Then::asked(what)
        }
    }

    /// A queue or a download asks while this still waits.
    pub fn join(&mut self, what: WhenDone) {
        self.what = both(self.what, what);
        self.ready = true;
        self.chosen = false;
        self.read = false;
    }

    /// How long its countdown takes: ending the dial-up connection alone needs none.
    fn countdown(&self) -> Duration {
        match (self.what.turn_off, self.what.exit) {
            (Some(_), _) => TURN_OFF,
            (None, true) => CLOSE,
            (None, false) => Duration::ZERO,
        }
    }

    /// A look at `now`, with what is `going`. `by_hand`: what ended since the last look was
    /// stopped by the person.
    pub fn look(&mut self, going: Going, by_hand: bool, now: Instant) -> Step {
        if going.any() {
            self.ready = true;
            self.until = None;
            return Step::Wait;
        }
        if self.chosen && by_hand {
            self.ready = false;
            self.until = None;
        }
        if !self.ready {
            return Step::Wait;
        }
        let due = now + self.countdown();
        let until = *self.until.get_or_insert(due);
        match until.checked_duration_since(now) {
            Some(left) if !left.is_zero() => Step::Count(left),
            _ => Step::Act,
        }
    }

    /// "Turn off now", "Close now": the countdown is over.
    pub fn now(&mut self, now: Instant) {
        self.until = Some(now);
    }
}

/// The menu's choices: Downloads → When all downloads are done.
pub const CHOICES: [Option<WhenDone>; 5] = [
    None,
    Some(WhenDone {
        hang_up: false,
        exit: true,
        turn_off: None,
        force: false,
    }),
    Some(turn_off(TurnOff::ShutDown)),
    Some(turn_off(TurnOff::Sleep)),
    Some(turn_off(TurnOff::Hibernate)),
];

const fn turn_off(mode: TurnOff) -> WhenDone {
    WhenDone {
        hang_up: false,
        exit: false,
        turn_off: Some(mode),
        force: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLEEP: WhenDone = turn_off(TurnOff::Sleep);
    const IDLE: Going = Going {
        downloads: 0,
        files: false,
    };

    fn going(downloads: usize) -> Going {
        Going {
            downloads,
            files: false,
        }
    }

    /// A queue ends while two other downloads run: nothing happens until both are done, then
    /// the countdown, then it acts (it started the countdown at once and turned the computer
    /// off under them).
    #[test]
    fn the_end_waits_for_every_download() {
        let t0 = Instant::now();
        let mut t = Then::asked(SLEEP);
        for s in [0, 10, 60, 3600] {
            assert_eq!(
                t.look(going(2), false, t0 + Duration::from_secs(s)),
                Step::Wait
            );
        }
        let t1 = t0 + Duration::from_secs(4000);
        assert_eq!(t.look(IDLE, false, t1), Step::Count(TURN_OFF));
        assert_eq!(
            t.look(IDLE, false, t1 + Duration::from_secs(12)),
            Step::Count(Duration::from_secs(18))
        );
        assert_eq!(t.look(IDLE, false, t1 + TURN_OFF), Step::Act);
    }

    /// An archive still being extracted, a file converted or moved: waited for too.
    #[test]
    fn the_end_waits_for_the_files_work() {
        let now = Instant::now();
        let work = Going {
            downloads: 0,
            files: true,
        };
        let mut t = Then::asked(SLEEP);
        assert_eq!(t.look(work, false, now), Step::Wait);
        assert_eq!(t.look(IDLE, false, now), Step::Count(TURN_OFF));
    }

    /// A download that starts during the countdown takes it back; it starts whole again after.
    #[test]
    fn a_new_download_takes_the_countdown_back() {
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let mut t = Then::asked(SLEEP);
        assert_eq!(t.look(IDLE, false, t0), Step::Count(TURN_OFF));
        assert_eq!(t.look(going(1), false, at(29)), Step::Wait);
        assert_eq!(t.look(going(1), false, at(40)), Step::Wait);
        assert_eq!(t.look(IDLE, false, at(50)), Step::Count(TURN_OFF));
        t.now(at(51));
        assert_eq!(t.look(IDLE, false, at(51)), Step::Act);
    }

    /// Chosen in the menu: not before something ran, and not when the person stopped the last
    /// one; a queue that asked is done all the same.
    #[test]
    fn the_menus_choice_needs_a_download_that_ends() {
        let now = Instant::now();
        let mut t = Then::chosen(SLEEP);
        assert_eq!(t.look(IDLE, false, now), Step::Wait, "nothing ran yet");
        assert_eq!(t.look(going(1), false, now), Step::Wait);
        assert_eq!(t.look(IDLE, true, now), Step::Wait, "stopped by hand");
        assert_eq!(t.look(IDLE, false, now), Step::Wait, "nothing new ended");
        assert_eq!(t.look(going(1), false, now), Step::Wait);
        assert_eq!(t.look(IDLE, false, now), Step::Count(TURN_OFF));
        let mut q = Then::asked(SLEEP);
        assert_eq!(q.look(going(1), false, now), Step::Wait);
        assert_eq!(q.look(IDLE, true, now), Step::Count(TURN_OFF));
    }

    /// Closing DDM counts down for less, ending the connection alone not at all.
    #[test]
    fn each_end_has_its_countdown() {
        let now = Instant::now();
        let close = CHOICES[1].unwrap();
        assert_eq!(
            Then::asked(close).look(IDLE, false, now),
            Step::Count(CLOSE)
        );
        let hang_up = WhenDone {
            hang_up: true,
            ..Default::default()
        };
        assert_eq!(Then::asked(hang_up).look(IDLE, false, now), Step::Act);
    }

    /// Two ask while both wait: what either wants is done.
    #[test]
    fn two_that_ask_are_one() {
        let force = WhenDone {
            force: true,
            ..turn_off(TurnOff::ShutDown)
        };
        let close = CHOICES[1].unwrap();
        let mut t = Then::asked(force);
        t.join(close);
        assert_eq!(
            t.what,
            WhenDone {
                exit: true,
                ..force
            }
        );
        t.join(SLEEP);
        assert_eq!(t.what.turn_off, Some(TurnOff::Sleep));
        assert!(!t.what.force && t.what.exit);
        assert!(is_nothing(&WhenDone::default()) && !is_nothing(&t.what));
    }
}
