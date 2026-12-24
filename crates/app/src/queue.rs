//! Download queues (notes/ENGINE.md §5, IDM's scheduler help): a queue downloads N files at a
//! time in list order; a file that fails moves to the end and is retried 30 s later (or up to
//! a retry limit); finished files leave download queues; a queue with nothing left to start or
//! running stops.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

/// IDM: "If the file that IDM cannot download is left alone in the queue, IDM will retry …
/// with 30 seconds interval".
pub const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub start_on_startup: bool,
    /// Daily start time (h, m, s) and the weekdays it applies to (Sunday first).
    pub start_at: Option<(u8, u8, u8)>,
    pub days: [bool; 7],
    pub stop_at: Option<(u8, u8, u8)>,
    /// "Number of retries for each file if downloading failed" (None = retry forever).
    pub retries: Option<u32>,
    /// "Once at" this date (year, month, day) instead of "Daily".
    pub once: Option<(i32, u32, u32)>,
    /// When the queue is done: open this file, hang up, exit, turn the computer off.
    pub open_when_done: Option<String>,
    pub hang_up: bool,
    pub exit_when_done: bool,
    pub turn_off: Option<TurnOff>,
    /// With `turn_off`: don't let other programs delay it.
    pub force_close: bool,
    /// "Wake the computer to run this queue" (#142): woken shortly before `start_at`, kept
    /// awake while the queue runs (wake.rs).
    pub wake: bool,
}

/// What happens when a queue, or one download, is done (besides opening a file).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WhenDone {
    pub hang_up: bool,
    pub exit: bool,
    pub turn_off: Option<TurnOff>,
    /// With `turn_off`: don't let other programs delay it.
    pub force: bool,
}

/// "Turn off computer when done" modes, in IDM's combo order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnOff {
    ShutDown,
    Sleep,
    Hibernate,
}

impl Schedule {
    pub fn when_done(&self) -> WhenDone {
        WhenDone {
            hang_up: self.hang_up,
            exit: self.exit_when_done,
            turn_off: self.turn_off,
            force: self.force_close,
        }
    }

    /// Whether the start time applies on this day: "Once at" its date, else "Daily" on the
    /// checked weekdays. `weekday` counts from Sunday = 0.
    pub fn starts_on(&self, date: (i32, u32, u32), weekday: usize) -> bool {
        match self.once {
            Some(d) => d == date,
            None => self.days[weekday % 7],
        }
    }
}

impl TurnOff {
    pub const ALL: [TurnOff; 3] = [TurnOff::ShutDown, TurnOff::Sleep, TurnOff::Hibernate];
    pub const LABELS: [&'static str; 3] = [
        // i18n: what the computer does when the queue is done (verb: shut down the computer)
        crate::i18n::mark("Shut down"),
        // i18n: what the computer does when the queue is done (verb: put it to sleep)
        crate::i18n::mark("Sleep"),
        // i18n: what the computer does when the queue is done (verb: hibernate it)
        crate::i18n::mark("Hibernate"),
    ];
}

impl Default for Schedule {
    fn default() -> Self {
        // IDM's defaults: unchecked, 11:00:00 PM / 7:30:00 AM, all days, 10 retries when enabled.
        Schedule {
            start_on_startup: false,
            start_at: None,
            days: [true; 7],
            stop_at: None,
            retries: None,
            once: None,
            open_when_done: None,
            hang_up: false,
            exit_when_done: false,
            turn_off: None,
            force_close: false,
            wake: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    pub name: String,
    /// "Download N files at the same time".
    pub files_at_once: u32,
    /// Download ids in queue order.
    pub items: Vec<u64>,
    /// Synchronization queues keep finished files (they are re-checked, not removed).
    pub sync: bool,
    #[serde(default)]
    pub schedule: Schedule,
    #[serde(skip)]
    pub running: bool,
    /// While it runs: the downloads it still had at its last look ([`look`]).
    #[serde(skip)]
    pub left: Vec<u64>,
    /// It ended because the person stopped the last of them: starting one of its downloads again
    /// starts it again.
    #[serde(skip)]
    pub cut_short: bool,
}

impl Queue {
    pub fn new(name: &str, sync: bool) -> Self {
        Queue {
            name: name.into(),
            // "Download 4 files at the same time", as the user's IDM shows (D-012).
            files_at_once: 4,
            items: Vec::new(),
            sync,
            schedule: Schedule::default(),
            running: false,
            left: Vec::new(),
            cut_short: false,
        }
    }

    /// It runs from now on.
    pub fn run(&mut self) {
        self.running = true;
        self.left.clear();
        self.cut_short = false;
    }

    /// Stopped, for good until it is started anew.
    pub fn halt(&mut self) {
        self.running = false;
        self.left.clear();
        self.cut_short = false;
    }

    /// What isn't saved goes on as in `was`, this queue before it was edited.
    pub fn runs_as(&mut self, was: Option<&Queue>) {
        self.running = was.is_some_and(|q| q.running);
        self.left = was.map(|q| q.left.clone()).unwrap_or_default();
        self.cut_short = was.is_some_and(|q| q.cut_short);
    }
}

/// What a queue needs to know about one of its downloads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Member {
    /// Not started, or stopped: can start now.
    Waiting,
    /// Waits for the network or for its new address, and goes on by itself then: left alone.
    Held,
    /// Stopped by hand while the queue runs, or handed to the browser: left alone until started
    /// again (#341). The queue is done without it.
    Stopped,
    Running,
    /// A running torrent nobody sends anything for: it goes on beside the queue, without a place
    /// in it (`torrents::rest`).
    Resting,
    Complete,
    /// Failed `tries` times, last at `at`.
    Failed {
        at: Instant,
        tries: u32,
    },
}

/// Queue `q` is processed from now on: which of its downloads the person `paused` go on. All of
/// them when the person starts the queue; when it runs for what was just `added` to it (a
/// playlist, links), only those: what was paused stays paused.
pub fn wake(q: &Queue, paused: &mut HashSet<u64>, added: Option<&[u64]>) {
    for id in added.unwrap_or(&q.items) {
        paused.remove(id);
    }
}

/// The downloads the person had stopped when DDM last ran (`marked` in its list), as DDM starts:
/// a queue that starts with it takes its own up, as one started by its schedule does.
pub fn stopped_before(marked: impl Iterator<Item = u64>, queues: &[Queue]) -> HashSet<u64> {
    let mut paused = marked.collect();
    for q in queues.iter().filter(|q| q.running) {
        wake(q, &mut paused, None);
    }
    paused
}

/// The ids to start now: in queue order, up to `files_at_once` running at once. Failed files
/// wait `RETRY_DELAY` and are skipped after `retries` attempts.
pub fn to_start(q: &Queue, member: impl Fn(u64) -> Member, now: Instant) -> Vec<u64> {
    let running = q
        .items
        .iter()
        .filter(|id| member(**id) == Member::Running)
        .count() as u32;
    let mut free = q.files_at_once.max(1).saturating_sub(running);
    let mut out = Vec::new();
    for id in &q.items {
        if free == 0 {
            break;
        }
        let ready = match member(*id) {
            Member::Waiting => true,
            Member::Failed { at, tries } => {
                q.schedule.retries.is_none_or(|max| tries < max)
                    && now.duration_since(at) >= RETRY_DELAY
            }
            Member::Running
            | Member::Resting
            | Member::Complete
            | Member::Held
            | Member::Stopped => false,
        };
        if ready {
            out.push(*id);
            free -= 1;
        }
    }
    out
}

/// Whether queue `q` has nothing more to do with a download.
fn over(q: &Queue, member: Member) -> bool {
    match member {
        Member::Complete | Member::Stopped => true,
        Member::Failed { tries, .. } => q.schedule.retries.is_some_and(|max| tries >= max),
        Member::Waiting | Member::Held | Member::Running | Member::Resting => false,
    }
}

/// How a running queue stands ([`look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    GoesOn,
    /// Nothing runs and nothing is left to start, now or after a retry's delay: what comes when
    /// it is done comes now.
    Done,
    /// The same, because the person stopped (or deleted) what it still had: someone is at the
    /// computer, and nothing comes after it.
    CutShort,
}

/// A look at the running queue `q`, after what it may start was started; it no longer runs once it
/// is over. `member`: None for a download that is gone from the list.
pub fn look(q: &mut Queue, member: impl Fn(u64) -> Option<Member>) -> Stands {
    let left: Vec<u64> = q
        .items
        .iter()
        .copied()
        .filter(|id| member(*id).is_some_and(|m| !over(q, m)))
        .collect();
    let had = std::mem::replace(&mut q.left, left);
    if !q.left.is_empty() {
        return Stands::GoesOn;
    }
    q.halt();
    // One that ended by itself, downloaded or given up, is the end it was started for.
    q.cut_short = !had.is_empty()
        && had
            .iter()
            .all(|id| matches!(member(*id), None | Some(Member::Stopped)));
    if q.cut_short {
        Stands::CutShort
    } else {
        Stands::Done
    }
}

/// A failed file goes to the end of the queue.
pub fn requeue_failed(q: &mut Queue, id: u64) {
    if let Some(i) = q.items.iter().position(|x| *x == id) {
        let v = q.items.remove(i);
        q.items.push(v);
    }
}

/// The day on which the clock passed `t` (h, m, s) between `prev` (not counted) and `now`, if it
/// did: today, or yesterday when midnight came in between. A clock that went back passed nothing:
/// taken for midnight, it started and stopped every queue, each autumn when summer time ends.
pub fn crossed(t: (u8, u8, u8), prev: NaiveDateTime, now: NaiveDateTime) -> Option<NaiveDate> {
    let at = NaiveTime::from_hms_opt(t.0.into(), t.1.into(), t.2.into())?;
    [Some(now.date()), now.date().pred_opt()]
        .into_iter()
        .flatten()
        .find(|day| prev < day.and_time(at) && day.and_time(at) <= now)
}

/// From when the next look counts ([`crossed`]): the clock as it is, but for one that went back
/// by an hour or less (the end of summer time, a correction): the times in that hour have been,
/// and don't come twice. Further back is a clock put right, or a journey: its times come again.
pub fn clock_from(prev: NaiveDateTime, now: NaiveDateTime) -> NaiveDateTime {
    // The look itself comes up to some seconds after the change.
    let hour = chrono::TimeDelta::seconds(3600);
    if now < prev && prev - now <= hour {
        prev
    } else {
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: u32, items: &[u64]) -> Queue {
        Queue {
            files_at_once: n,
            items: items.to_vec(),
            ..Queue::new("Main download queue", false)
        }
    }

    #[test]
    fn starts_in_order_up_to_the_limit() {
        let now = Instant::now();
        let st = |id| {
            if id == 1 {
                Member::Running
            } else {
                Member::Waiting
            }
        };
        assert_eq!(to_start(&q(2, &[1, 2, 3]), st, now), vec![2]);
        assert_eq!(to_start(&q(3, &[1, 2, 3]), st, now), vec![2, 3]);
        assert!(to_start(&q(1, &[1, 2, 3]), st, now).is_empty());
    }

    /// A playlist added to a queue started what the person had paused in it as well.
    #[test]
    fn what_is_added_to_a_queue_leaves_its_paused_downloads_paused() {
        let now = Instant::now();
        let all = q(9, &[1, 2, 3, 4]);
        let started = |added: Option<&[u64]>| {
            let mut paused = HashSet::from([1, 2, 3]);
            wake(&all, &mut paused, added);
            let st = |id| {
                if paused.contains(&id) {
                    Member::Held
                } else {
                    Member::Waiting
                }
            };
            to_start(&all, st, now)
        };
        assert_eq!(started(Some(&[3, 4])), vec![3, 4]);
        assert_eq!(started(None), vec![1, 2, 3, 4], "the person's own start");
    }

    /// #341: Stop in a running queue is left alone.
    #[test]
    fn a_download_stopped_by_hand_is_not_started_again() {
        let st = |id| {
            if id == 1 {
                Member::Stopped
            } else {
                Member::Waiting
            }
        };
        let now = Instant::now();
        assert_eq!(to_start(&q(2, &[1, 2]), st, now), vec![2]);
        assert!(to_start(&q(2, &[1]), st, now).is_empty());
    }

    /// What was paused before a restart stays paused when a queue runs for something added to it,
    /// but not in a queue that starts with DDM.
    #[test]
    fn what_was_paused_before_a_restart_stays_paused() {
        let mut queues = [q(2, &[1, 2, 9]), q(2, &[3, 4])];
        queues[1].running = true;
        let mut paused = stopped_before([1, 2, 3].into_iter(), &queues);
        assert_eq!(paused, HashSet::from([1, 2]));
        wake(&queues[0], &mut paused, Some(&[9]));
        assert_eq!(paused, HashSet::from([1, 2]));
        wake(&queues[0], &mut paused, None);
        assert!(paused.is_empty());
    }

    /// Looks at `q` one after the other, each with how its downloads stand then.
    fn looks(q: &mut Queue, then: &[&[(u64, Member)]]) -> Vec<Stands> {
        q.run();
        then.iter()
            .map(|all| look(q, |id| all.iter().find(|(i, _)| *i == id).map(|(_, m)| *m)))
            .collect()
    }

    /// The queue is done without the download stopped by hand: it neither runs on for ever nor
    /// keeps back what comes when it is done.
    #[test]
    fn a_queue_is_done_without_the_download_stopped_by_hand() {
        use Member::{Complete, Running, Stopped, Waiting};
        let mut queue = q(1, &[1, 2]);
        let stands = looks(
            &mut queue,
            &[
                &[(1, Running), (2, Waiting)],
                &[(1, Stopped), (2, Running)],
                &[(1, Stopped), (2, Complete)],
            ],
        );
        assert_eq!(stands, [Stands::GoesOn, Stands::GoesOn, Stands::Done]);
        assert!(!queue.running && !queue.cut_short);
        // A finished download left the queue before the look: it ended by itself all the same.
        let mut queue = q(1, &[1, 2]);
        looks(&mut queue, &[&[(1, Stopped), (2, Running)]]);
        queue.items = vec![1];
        let stands = look(&mut queue, |id| {
            Some(if id == 1 { Stopped } else { Complete })
        });
        assert_eq!(stands, Stands::Done);
        // Given up after its tries too.
        let failed = |tries| Member::Failed {
            at: Instant::now(),
            tries,
        };
        let mut queue = q(1, &[1]);
        queue.schedule.retries = Some(2);
        let stands = looks(&mut queue, &[&[(1, failed(1))], &[(1, failed(2))]]);
        assert_eq!(stands, [Stands::GoesOn, Stands::Done]);
        // Nothing in it at all.
        assert_eq!(looks(&mut q(1, &[]), &[&[]]), [Stands::Done]);
    }

    /// The person stops the last one, or deletes it: nobody wants the computer turned off then.
    #[test]
    fn a_queue_whose_last_download_is_stopped_by_hand_is_cut_short() {
        use Member::{Complete, Held, Running, Stopped};
        let mut queue = q(2, &[1, 2, 3]);
        let stands = looks(
            &mut queue,
            &[
                &[(1, Complete), (2, Running), (3, Running)],
                &[(1, Complete), (2, Running), (3, Stopped)],
                &[(1, Complete), (2, Stopped), (3, Stopped)],
            ],
        );
        assert_eq!(stands, [Stands::GoesOn, Stands::GoesOn, Stands::CutShort]);
        assert!(!queue.running && queue.cut_short && queue.left.is_empty());
        queue.run();
        assert!(queue.running && !queue.cut_short);
        let stands = looks(&mut q(1, &[1]), &[&[(1, Running)], &[]]);
        assert_eq!(stands, [Stands::GoesOn, Stands::CutShort]);
        // One waiting for the network, or for its new address, goes on by itself.
        assert_eq!(looks(&mut q(1, &[1]), &[&[(1, Held)]]), [Stands::GoesOn]);
    }

    /// The Scheduler's changes don't stop what runs, nor make it forget what it had.
    #[test]
    fn an_edited_queue_runs_on() {
        let mut was = q(1, &[1]);
        looks(&mut was, &[&[(1, Member::Running)]]);
        let mut edited = q(3, &[1]);
        edited.cut_short = true;
        edited.runs_as(Some(&was));
        assert!(edited.running && !edited.cut_short && edited.left == [1]);
        edited.runs_as(None);
        assert!(!edited.running && edited.left.is_empty());
    }

    #[test]
    fn failed_files_wait_and_respect_the_retry_limit() {
        let t0 = Instant::now();
        let failed = |tries| move |_| Member::Failed { at: t0, tries };
        assert!(
            to_start(&q(1, &[7]), failed(1), t0).is_empty(),
            "30 s delay"
        );
        assert_eq!(to_start(&q(1, &[7]), failed(1), t0 + RETRY_DELAY), vec![7]);
        let mut limited = q(1, &[7]);
        limited.schedule.retries = Some(2);
        assert!(to_start(&limited, failed(2), t0 + RETRY_DELAY).is_empty());
        assert!(over(&limited, failed(2)(7)));
        assert!(!over(&q(1, &[7]), failed(9)(7)), "no limit: keeps retrying");
    }

    #[test]
    fn once_at_a_date_or_daily_on_checked_days() {
        let mut s = Schedule::default();
        s.days[0] = false; // not on Sundays
        assert!(!s.starts_on((2026, 11, 1), 0));
        assert!(s.starts_on((2026, 11, 2), 1));
        s.once = Some((2026, 11, 3));
        assert!(!s.starts_on((2026, 11, 2), 1), "only on its date");
        assert!(s.starts_on((2026, 11, 3), 2));
    }

    #[test]
    fn failed_file_moves_to_the_end() {
        let mut qq = q(1, &[1, 2, 3]);
        requeue_failed(&mut qq, 1);
        assert_eq!(qq.items, vec![2, 3, 1]);
    }

    #[test]
    fn schedule_time_crossing() {
        let eleven_pm = (23, 0, 0);
        let day = |d| NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
        let at = |d, h, m, s| day(d).and_hms_opt(h, m, s).unwrap();
        assert_eq!(
            crossed(eleven_pm, at(6, 22, 59, 59), at(6, 23, 0, 0)),
            Some(day(6))
        );
        assert_eq!(crossed(eleven_pm, at(6, 23, 0, 0), at(6, 23, 0, 1)), None);
        // Across midnight, each on its own day.
        let midnight = (at(6, 23, 59, 58), at(7, 0, 0, 6));
        assert_eq!(crossed((0, 0, 5), midnight.0, midnight.1), Some(day(7)));
        assert_eq!(crossed((23, 59, 59), midnight.0, midnight.1), Some(day(6)));
        // The computer slept through it.
        assert_eq!(
            crossed(eleven_pm, at(6, 20, 0, 0), at(7, 8, 0, 0)),
            Some(day(6))
        );
    }

    /// The clock goes back: no queue starts or stops by it, and the hour that comes twice when
    /// summer time ends counts once.
    #[test]
    fn a_clock_put_back_passes_nothing() {
        let at = |h, m, s| {
            NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(h, m, s)
                .unwrap()
        };
        // 02:59:59 is followed by 02:00:00.
        let (before, after) = (at(2, 59, 59), at(2, 0, 1));
        for t in [(23, 0, 0), (1, 0, 0), (2, 30, 0), (8, 0, 0)] {
            assert_eq!(crossed(t, before, after), None, "{t:?}");
        }
        // Half past two came already: not again.
        let from = clock_from(before, after);
        assert_eq!(from, before);
        assert_eq!(crossed((2, 30, 0), from, at(2, 30, 1)), None);
        assert_eq!(
            crossed((3, 0, 0), from, at(3, 0, 1)),
            Some(before.date()),
            "then the clock goes on"
        );
        // Put back by hours: its times come again.
        let from = clock_from(at(20, 0, 0), at(9, 0, 0));
        assert_eq!(from, at(9, 0, 0));
        assert!(crossed((12, 0, 0), from, at(12, 0, 1)).is_some());
    }
}
