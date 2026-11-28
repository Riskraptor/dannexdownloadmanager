//! Which downloads wait, and why: on a metered connection (big files), outside cheap hours (big
//! or chosen files), past a cap. Pure: the app hands in what it knows of a download and of the
//! connection, and acts on the answer (`app/network.rs`).

use chrono::NaiveDateTime;

use super::plan::{Cap, DataPlan, Room};

/// Why a download waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The connection is metered and the file is big: it goes on by itself on an unmetered one.
    Metered,
    /// It waits for cheap hours, which start at this time.
    Cheap(NaiveDateTime),
    /// A cap is reached: it goes on when the day or the month starts again.
    Cap(Cap),
    /// Its size would take a cap past its limit: asked, then waiting for the next day or month.
    WouldPass(Cap),
}

/// What the gate knows of one download.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// Bytes still to come (None: its size isn't known yet).
    pub remaining: Option<u64>,
    /// "Download anyway": it never waits.
    pub anyway: bool,
    /// Chosen for cheap hours (right-click → Wait for cheap hours).
    pub chosen: bool,
    /// It runs now: a cap that would pass doesn't stop it (only one reached does).
    pub running: bool,
}

/// What the gate knows of the connection and the plan, now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now<'a> {
    pub metered: bool,
    /// Options → Connection: hold files over this many bytes on a metered connection (None:
    /// off).
    pub metered_over: Option<u64>,
    pub plan: &'a DataPlan,
    pub room: Room,
    pub at: NaiveDateTime,
}

/// Why `item` must wait now, or None when it may run. The order says which reason is told: a
/// cap first (it stops everything), then the metered connection, then cheap hours.
pub fn hold(item: &Item, now: &Now) -> Option<Reason> {
    if item.anyway {
        return None;
    }
    let plan_on = now.plan.applies(now.metered);
    if plan_on {
        if let Some(cap) = now.room.reached() {
            return Some(Reason::Cap(cap));
        }
        if !item.running
            && now.plan.warn
            && let Some(cap) = item.remaining.and_then(|r| now.room.passed_by(r))
        {
            return Some(Reason::WouldPass(cap));
        }
    }
    let big = |over: Option<u64>| over.is_some_and(|o| item.remaining.is_some_and(|r| r > o));
    if now.metered && big(now.metered_over) {
        return Some(Reason::Metered);
    }
    if plan_on
        && now.plan.cheap_on
        && !now.plan.in_cheap_hours(now.at.time())
        && (item.chosen || big(now.plan.cheap_threshold()))
    {
        return Some(Reason::Cheap(now.plan.cheap_opens(now.at)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    const MB: u64 = 1 << 20;

    fn noon() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 28)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    }

    fn room() -> Room {
        Room {
            month_used: 0,
            month_limit: None,
            day_used: 0,
            day_limit: None,
        }
    }

    fn big(mb: u64) -> Item {
        Item {
            remaining: Some(mb * MB),
            ..Item::default()
        }
    }

    #[test]
    fn metered_holds_big_files_only() {
        let plan = DataPlan::default();
        let now = Now {
            metered: true,
            metered_over: Some(100 * MB),
            plan: &plan,
            room: room(),
            at: noon(),
        };
        assert_eq!(hold(&big(500), &now), Some(Reason::Metered));
        assert_eq!(hold(&big(50), &now), None, "a small file goes");
        assert_eq!(
            hold(&Item::default(), &now),
            None,
            "an unknown size goes, checked later"
        );
        let anyway = Item {
            anyway: true,
            ..big(500)
        };
        assert_eq!(hold(&anyway, &now), None, "Download anyway");
        let unmetered = Now {
            metered: false,
            ..now
        };
        assert_eq!(hold(&big(500), &unmetered), None);
        let off = Now {
            metered_over: None,
            ..now
        };
        assert_eq!(hold(&big(500), &off), None, "the hold turned off");
    }

    #[test]
    fn cheap_hours_hold_big_or_chosen_files_outside_them() {
        let plan = DataPlan {
            on: true,
            ..DataPlan::default()
        };
        let now = Now {
            metered: false,
            metered_over: Some(100 * MB),
            plan: &plan,
            room: room(),
            at: noon(),
        };
        let opens = NaiveDate::from_ymd_opt(2026, 11, 29)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        assert_eq!(hold(&big(800), &now), Some(Reason::Cheap(opens)));
        assert_eq!(hold(&big(100), &now), None, "under 500 MB");
        let chosen = Item {
            chosen: true,
            ..big(1)
        };
        assert_eq!(hold(&chosen, &now), Some(Reason::Cheap(opens)));
        let night = Now {
            at: opens + chrono::Duration::hours(2),
            ..now
        };
        assert_eq!(hold(&big(800), &night), None, "inside cheap hours");
        let only_chosen = DataPlan {
            cheap_big: false,
            ..plan.clone()
        };
        let now2 = Now {
            plan: &only_chosen,
            ..now
        };
        assert_eq!(hold(&big(800), &now2), None);
        assert!(hold(&chosen, &now2).is_some());
        let metered_only = DataPlan {
            metered_only: true,
            ..plan.clone()
        };
        let home = Now {
            plan: &metered_only,
            ..now
        };
        assert_eq!(hold(&chosen, &home), None, "the plan sleeps at home");
    }

    #[test]
    fn caps_stop_everything_and_would_pass_waits_before_starting() {
        let plan = DataPlan {
            on: true,
            cheap_on: false,
            month_on: true,
            month_gb: 1,
            ..DataPlan::default()
        };
        let mut r = room();
        r.month_limit = plan.month_limit();
        r.month_used = 900 * MB;
        let now = Now {
            metered: false,
            metered_over: None,
            plan: &plan,
            room: r,
            at: noon(),
        };
        assert_eq!(hold(&big(50), &now), None);
        assert_eq!(hold(&big(200), &now), Some(Reason::WouldPass(Cap::Month)));
        let running = Item {
            running: true,
            ..big(200)
        };
        assert_eq!(
            hold(&running, &now),
            None,
            "a running one isn't stopped before the cap"
        );
        let full = Now {
            room: Room {
                month_used: 1 << 30,
                ..r
            },
            ..now
        };
        assert_eq!(hold(&running, &full), Some(Reason::Cap(Cap::Month)));
        assert_eq!(hold(&Item::default(), &full), Some(Reason::Cap(Cap::Month)));
        let quiet = DataPlan {
            warn: false,
            ..plan.clone()
        };
        let no_warn = Now {
            plan: &quiet,
            ..now
        };
        assert_eq!(hold(&big(200), &no_warn), None, "no warning asked for");
    }
}
