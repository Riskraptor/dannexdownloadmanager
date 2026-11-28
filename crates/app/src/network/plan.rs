//! The data plan (Scheduler → Data plan): cheap hours ("night bundle") when big or chosen
//! downloads run, and caps a day and a month. Pure: every question is given the time it is
//! about, so the tests decide the dates.

use chrono::{Datelike, Duration as Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

/// The plan as the Scheduler's Data plan page keeps it (`Settings::network.plan`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DataPlan {
    /// The plan applies (its page's own checkbox).
    pub on: bool,
    /// Only while the connection is metered (a phone's data, a hotspot): at home on Wi-Fi
    /// nothing waits and nothing counts against the caps.
    pub metered_only: bool,
    /// Cheap hours: from `cheap_from` to `cheap_to` (h, m, s), across midnight when the end is
    /// earlier than the start.
    pub cheap_on: bool,
    pub cheap_from: (u8, u8, u8),
    pub cheap_to: (u8, u8, u8),
    /// What waits for them: files over `cheap_mb` (true), or only the ones chosen (right-click →
    /// Wait for cheap hours).
    pub cheap_big: bool,
    pub cheap_mb: u64,
    /// "Stop at N GB a month", the month starting on `month_day` (1 to 28: a billing day).
    pub month_on: bool,
    pub month_gb: u64,
    pub month_day: u8,
    /// "Stop at N MB a day".
    pub day_on: bool,
    pub day_mb: u64,
    /// Ask before a download whose size would take a cap past its limit starts.
    pub warn: bool,
}

impl Default for DataPlan {
    fn default() -> Self {
        DataPlan {
            on: false,
            metered_only: false,
            cheap_on: true,
            cheap_from: (0, 0, 0),
            cheap_to: (6, 0, 0),
            cheap_big: true,
            cheap_mb: 500,
            month_on: false,
            month_gb: 20,
            month_day: 1,
            day_on: false,
            day_mb: 2048,
            warn: true,
        }
    }
}

/// Which cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Day,
    Month,
}

/// What the plan's caps have room for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// Bytes the month (its cycle) and the day have used, and their limits (None: that cap is
    /// off).
    pub month_used: u64,
    pub month_limit: Option<u64>,
    pub day_used: u64,
    pub day_limit: Option<u64>,
}

impl Room {
    /// The cap already reached, the month's first.
    pub fn reached(&self) -> Option<Cap> {
        if self.month_limit.is_some_and(|l| self.month_used >= l) {
            Some(Cap::Month)
        } else if self.day_limit.is_some_and(|l| self.day_used >= l) {
            Some(Cap::Day)
        } else {
            None
        }
    }

    /// The cap `more` bytes would take past its limit (one already reached included).
    pub fn passed_by(&self, more: u64) -> Option<Cap> {
        let over = |used: u64, limit: Option<u64>| limit.is_some_and(|l| used + more > l);
        if over(self.month_used, self.month_limit) {
            Some(Cap::Month)
        } else if over(self.day_used, self.day_limit) {
            Some(Cap::Day)
        } else {
            None
        }
    }
}

impl DataPlan {
    /// Whether the plan applies now (`metered`: the connection is).
    pub fn applies(&self, metered: bool) -> bool {
        self.on && (!self.metered_only || metered)
    }

    pub fn month_limit(&self) -> Option<u64> {
        (self.on && self.month_on).then(|| self.month_gb.max(1) << 30)
    }

    pub fn day_limit(&self) -> Option<u64> {
        (self.on && self.day_on).then(|| self.day_mb.max(1) << 20)
    }

    /// Bytes over which a file waits for cheap hours (None: only the chosen wait).
    pub fn cheap_threshold(&self) -> Option<u64> {
        self.cheap_big.then_some(self.cheap_mb << 20)
    }

    /// Cheap hours are on and `now` is inside them.
    pub fn in_cheap_hours(&self, now: NaiveTime) -> bool {
        in_window(
            self.cheap_from,
            self.cheap_to,
            now.num_seconds_from_midnight(),
        )
    }

    /// When the next cheap hours start, after `now` (now itself when inside them).
    pub fn cheap_opens(&self, now: NaiveDateTime) -> NaiveDateTime {
        if self.in_cheap_hours(now.time()) {
            return now;
        }
        let (h, m, s) = self.cheap_from;
        let at = NaiveTime::from_hms_opt(u32::from(h) % 24, u32::from(m) % 60, u32::from(s) % 60)
            .unwrap_or(NaiveTime::MIN);
        let today = now.date().and_time(at);
        if today > now {
            today
        } else {
            today + Days::days(1)
        }
    }
}

/// Seconds since midnight of (h, m, s).
fn secs((h, m, s): (u8, u8, u8)) -> u32 {
    (u32::from(h) % 24) * 3600 + (u32::from(m) % 60) * 60 + u32::from(s) % 60
}

/// Is `now` (seconds since midnight) inside the window from `from` to `to`? Across midnight
/// when `to` is earlier than `from`; the same time both ends is no window at all.
pub fn in_window(from: (u8, u8, u8), to: (u8, u8, u8), now: u32) -> bool {
    let (a, b) = (secs(from), secs(to));
    match a.cmp(&b) {
        std::cmp::Ordering::Less => a <= now && now < b,
        std::cmp::Ordering::Greater => now >= a || now < b,
        std::cmp::Ordering::Equal => false,
    }
}

/// The first day of the monthly cycle `today` is in, the cycle starting on `day` of each month
/// (1 to 28; a later day is clamped to 28 so every month has it).
pub fn cycle_start(today: NaiveDate, day: u8) -> NaiveDate {
    let day = u32::from(day.clamp(1, 28));
    if today.day() >= day {
        today.with_day(day).unwrap_or(today)
    } else {
        let (y, m) = if today.month() == 1 {
            (today.year() - 1, 12)
        } else {
            (today.year(), today.month() - 1)
        };
        NaiveDate::from_ymd_opt(y, m, day).unwrap_or(today)
    }
}

/// The first day of the next cycle after `today`'s.
pub fn next_cycle(today: NaiveDate, day: u8) -> NaiveDate {
    let start = cycle_start(today, day);
    let (y, m) = if start.month() == 12 {
        (start.year() + 1, 1)
    } else {
        (start.year(), start.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, start.day()).unwrap_or(start + Days::days(30))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn windows_wrap_around_midnight() {
        let night = DataPlan {
            cheap_from: (23, 0, 0),
            cheap_to: (6, 0, 0),
            ..DataPlan::default()
        };
        assert!(night.in_cheap_hours(at(23, 30)));
        assert!(night.in_cheap_hours(at(0, 0)));
        assert!(night.in_cheap_hours(at(5, 59)));
        assert!(!night.in_cheap_hours(at(6, 0)), "the end is outside");
        assert!(!night.in_cheap_hours(at(12, 0)));
        let day = DataPlan::default(); // 00:00 to 06:00
        assert!(day.in_cheap_hours(at(0, 0)));
        assert!(!day.in_cheap_hours(at(22, 0)));
        assert!(
            !in_window((5, 0, 0), (5, 0, 0), 5 * 3600),
            "an empty window"
        );
    }

    #[test]
    fn the_next_cheap_hours() {
        let plan = DataPlan::default();
        let now = d(2026, 11, 28).and_time(at(14, 0));
        assert_eq!(plan.cheap_opens(now), d(2026, 11, 29).and_time(at(0, 0)));
        let inside = d(2026, 11, 28).and_time(at(3, 0));
        assert_eq!(plan.cheap_opens(inside), inside);
        let evening = DataPlan {
            cheap_from: (22, 0, 0),
            cheap_to: (2, 0, 0),
            ..DataPlan::default()
        };
        assert_eq!(
            evening.cheap_opens(now),
            d(2026, 11, 28).and_time(at(22, 0))
        );
    }

    #[test]
    fn cycles_start_on_their_billing_day() {
        assert_eq!(cycle_start(d(2026, 11, 28), 1), d(2026, 11, 1));
        assert_eq!(cycle_start(d(2026, 11, 14), 15), d(2026, 10, 15));
        assert_eq!(cycle_start(d(2026, 11, 15), 15), d(2026, 11, 15));
        assert_eq!(
            cycle_start(d(2026, 1, 3), 10),
            d(2025, 12, 10),
            "across a year"
        );
        assert_eq!(
            cycle_start(d(2026, 2, 28), 31),
            d(2026, 2, 28),
            "clamped to 28"
        );
        assert_eq!(next_cycle(d(2026, 11, 28), 1), d(2026, 12, 1));
        assert_eq!(next_cycle(d(2026, 12, 20), 15), d(2027, 1, 15));
        assert_eq!(next_cycle(d(2026, 12, 2), 15), d(2026, 12, 15));
    }

    #[test]
    fn caps_say_what_is_reached_and_what_would_pass() {
        let plan = DataPlan {
            on: true,
            month_on: true,
            month_gb: 20,
            day_on: true,
            day_mb: 1024,
            ..DataPlan::default()
        };
        let room = Room {
            month_used: 19 << 30,
            month_limit: plan.month_limit(),
            day_used: 100 << 20,
            day_limit: plan.day_limit(),
        };
        assert_eq!(room.reached(), None);
        assert_eq!(room.passed_by(500 << 20), None);
        assert_eq!(
            room.passed_by(1000 << 20),
            Some(Cap::Day),
            "the day's first"
        );
        assert_eq!(room.passed_by(2 << 30), Some(Cap::Month));
        let full = Room {
            month_used: 20 << 30,
            ..room
        };
        assert_eq!(full.reached(), Some(Cap::Month));
        let off = DataPlan::default();
        assert_eq!(off.month_limit(), None, "a plan that is off caps nothing");
        assert!(!off.applies(true));
        let metered_only = DataPlan {
            on: true,
            metered_only: true,
            ..DataPlan::default()
        };
        assert!(metered_only.applies(true) && !metered_only.applies(false));
    }
}
