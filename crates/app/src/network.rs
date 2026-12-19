//! Network intelligence (beyond IDM): DDM understands the connection it runs on.
//!
//! - `metered`: the system's word on what the connection costs; big downloads wait on a metered
//!   one and go on by themselves on an unmetered one.
//! - `probe` and `backoff`: "Leave room for other apps", a tiny round-trip probe and a
//!   delay-based (LEDBAT-style) controller of DDM's total speed: it yields while someone else
//!   needs the line and takes it all back when they don't.
//! - `plan` and `usage`: the data plan (cheap hours, caps a day and a month) and what DDM
//!   downloaded by day and site (`network.json`).
//! - `gate`: which downloads wait, and why.
//! - `diagnose` and `sample`: "Why is it slow?", from the engine's measurements.
//! - `connect`: its other half for a download that receives nothing, "Why doesn't it connect?".
//! - `why` and `asks`: their windows.
//!
//! The app's side (holding and releasing downloads, the probe's targets, the limit) is
//! `app/network.rs`; the rest of the program reads what it publishes here ([`held_text`],
//! [`status`]).

mod asks;
mod backoff;
pub mod connect;
mod diagnose;
mod gate;
mod metered;
mod plan;
mod probe;
mod sample;
mod usage;
mod why;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use self::asks::{CapAsk, CapNotice};
pub use self::backoff::{Controller, Input, TARGET_ACTIVE, TARGET_AWAY, Yielding, lower};
pub use self::diagnose::{Conn, Facts, Fix, Sample, Swarm, SystemPage, Wifi};
pub use self::gate::{Item as GateItem, Now as GateNow, Reason, hold};
pub use self::metered::{CAN_TELL, Known, Watch};
// A connection's cost, read where DDM can tell it (Windows, Linux: win32/netcost, unix/netcost).
#[cfg(not(target_os = "macos"))]
pub use self::metered::Cost;
pub use self::plan::{Cap, DataPlan, Room, cycle_start, next_cycle};
pub use self::probe::{Delays, Prober};
pub use self::sample::Running as SampleRunning;
pub(crate) use self::sample::{offset as sample_offset, start as start_sample};
pub use self::usage::Store;
pub(crate) use self::usage::key as day_key;
pub use self::why::{WhyAction, WhyWindow};

#[cfg(test)]
mod tests;

/// This computer's Wi-Fi as last read (`win32::wifi`, `unix::wifi`): read beside the window at
/// most every few seconds while "Why is it slow?" asks, the last answer given meanwhile.
pub fn wifi_now() -> Option<Wifi> {
    type Read = (Option<std::time::Instant>, Option<Wifi>, bool);
    static LAST: Mutex<Read> = Mutex::new((None, None, false));
    let mut last = LAST.lock().unwrap();
    let stale = last
        .0
        .is_none_or(|at| at.elapsed() >= Duration::from_secs(5));
    let answer = last.1;
    if stale && !last.2 {
        last.2 = true;
        drop(last);
        // Started beside the window's thread (#11); asked again next time when it can't start.
        crate::launch::spawn_else(
            "ddm-wifi",
            || {
                #[cfg(windows)]
                let now = crate::win32::wifi();
                #[cfg(not(windows))]
                let now = crate::unix::wifi();
                *LAST.lock().unwrap() = (Some(std::time::Instant::now()), now, false);
            },
            || LAST.lock().unwrap().2 = false,
        );
    }
    answer
}

/// The settings (in `Settings`, flattened: their keys are its own, `net_*`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetSettings {
    /// Speed Limiter → "Leave room for other apps": DDM yields while the line's delay says
    /// someone else needs it. On.
    #[serde(rename = "net_leave_room")]
    pub leave_room: bool,
    /// Options → Connection: on a metered connection, files over `metered_mb` wait. On, 100 MB.
    #[serde(rename = "net_metered_hold")]
    pub metered_hold: bool,
    #[serde(rename = "net_metered_mb")]
    pub metered_mb: u64,
    /// Scheduler → Data plan.
    #[serde(rename = "net_plan")]
    pub plan: DataPlan,
}

impl Default for NetSettings {
    fn default() -> Self {
        NetSettings {
            leave_room: true,
            metered_hold: true,
            metered_mb: 100,
            plan: DataPlan::default(),
        }
    }
}

impl NetSettings {
    /// Files over this many bytes wait on a metered connection (None: they don't).
    pub fn metered_over(&self) -> Option<u64> {
        self.metered_hold.then(|| self.metered_mb.max(1) << 20)
    }
}

/// The app's network side, as it runs (`App::net`; what it does is `app/network.rs`).
#[derive(Default)]
pub struct Network {
    pub watch: Watch,
    pub prober: Prober,
    pub delays: Delays,
    /// A probe sample came since the controller last looked.
    pub fresh: bool,
    pub controller: Controller,
    /// The limit "Leave room for other apps" holds DDM's total speed to now.
    pub limit: Option<u64>,
    pub store: Option<Store>,
    /// The downloads waiting, and why.
    pub holds: HashMap<u64, Reason>,
    /// The gateways and DNS servers, and when they were read.
    pub fallback: Option<(std::time::Instant, Vec<std::net::IpAddr>)>,
    pub ticked: Option<std::time::Instant>,
    pub compacted: Option<std::time::Instant>,
    /// All downloads' total speed lately (the line's best is the least of 5 s of it).
    pub totals: std::collections::VecDeque<(std::time::Instant, f64)>,
    /// Since when each running download runs.
    pub running_since: HashMap<u64, std::time::Instant>,
    pub why: Option<WhyWindow>,
    /// Downloads whose cap question waits its turn, the one asked, the cap's note.
    pub asks: std::collections::VecDeque<u64>,
    pub ask: Option<CapAsk>,
    pub notice: Option<CapNotice>,
    /// A server's certificate, to allow or not.
    pub certificate: Option<connect::certificate::CertAsk>,
    /// The cap last told reached, and on which day (told once a cycle).
    pub told: Option<(Cap, chrono::NaiveDate)>,
}

impl Network {
    /// `network.json`, read at the first use.
    pub fn store(&mut self) -> &mut Store {
        self.store.get_or_insert_with(Store::load)
    }

    /// The connection's cost as last seen.
    pub fn cost(&self) -> Known {
        self.watch.now()
    }
}

/// What the network side last published, for the windows and the list.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub cost: Known,
    /// The connection is metered, and big downloads wait on such a one (Options → Connection).
    pub own_wait: bool,
    /// The downloads waiting, and why.
    pub held: HashMap<u64, Reason>,
    /// DDM yields now: its limit, and the delay that set it.
    pub yielding: Option<Yielding>,
    /// The line's queueing delay as last measured.
    pub queue: Option<Duration>,
    /// The data plan's caps now.
    pub room: Option<Room>,
    /// This cycle's busiest sites, and the days' traffic (the last 30, oldest first).
    pub sites: Vec<(String, u64)>,
    pub days: Vec<u64>,
    /// Today's and this cycle's bytes, whatever the plan counts.
    pub today: u64,
    pub cycle: u64,
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);
/// Downloads whose "Why is it slow?" was asked where the app isn't (a progress window's link).
static WHY: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The network side's last word.
pub fn status() -> Status {
    STATUS.lock().unwrap().clone().unwrap_or_default()
}

/// Whether what DDM gets for itself, with nobody waiting for it (its helpers, newer ones of
/// them), waits now: the data is paid for by the amount.
pub fn own_downloads_wait() -> bool {
    STATUS.lock().unwrap().as_ref().is_some_and(|s| s.own_wait)
}

pub(crate) fn publish(s: Status) {
    *STATUS.lock().unwrap() = Some(s);
}

/// Ask for download `id`'s "Why is it slow?" (its progress window's link).
pub fn ask_why(id: u64) {
    let mut w = WHY.lock().unwrap();
    if !w.contains(&id) {
        w.push(id);
    }
}

pub(crate) fn take_why() -> Vec<u64> {
    std::mem::take(&mut *WHY.lock().unwrap())
}

/// What the list's Time left column says of a download that waits: why, shortly.
pub fn held_text(id: u64) -> Option<String> {
    let reason = STATUS.lock().unwrap().as_ref()?.held.get(&id).copied()?;
    Some(reason_short(reason))
}

/// A reason in a few words (the list's column, a progress window).
pub fn reason_short(r: Reason) -> String {
    match r {
        // i18n: the download list's Time left column of a download waiting because the connection is metered (counted or charged data)
        Reason::Metered => crate::i18n::t("Metered").to_owned(),
        Reason::Cheap(at) => crate::i18n::fmt(
            // i18n: the download list's Time left column of a download waiting for the data plan's cheap hours; {time} when they start (22:00)
            crate::i18n::t("At {time}"),
            &[("time", &clock(at.time()))],
        ),
        // i18n: the download list's Time left column of a download waiting because the data plan's cap is reached (or would be passed)
        Reason::Cap(_) | Reason::WouldPass(_) => crate::i18n::t("Cap reached").to_owned(),
    }
}

/// A reason in a sentence (the event log, "Why is it slow?").
pub fn reason_long(r: Reason) -> String {
    match r {
        Reason::Metered => {
            // i18n: why a download waits; it starts again by itself
            crate::i18n::t(
                "Waiting: the connection is metered. It goes on by itself on another one.",
            )
            .to_owned()
        }
        Reason::Cheap(at) => crate::i18n::fmt(
            // i18n: why a download waits; {time} when the data plan's cheap hours start
            crate::i18n::t("Waiting for cheap hours, from {time}."),
            &[("time", &clock(at.time()))],
        ),
        Reason::Cap(Cap::Month) | Reason::WouldPass(Cap::Month) => {
            // i18n: why a download waits: the data plan's monthly cap is reached, or this file would pass it
            crate::i18n::t(
                "Waiting: this month's data cap. It goes on when the month starts again.",
            )
            .to_owned()
        }
        Reason::Cap(Cap::Day) | Reason::WouldPass(Cap::Day) => {
            // i18n: why a download waits: the data plan's daily cap is reached, or this file would pass it
            crate::i18n::t("Waiting: today's data cap. It goes on tomorrow.").to_owned()
        }
    }
}

/// A time of day as the interface writes one, without seconds (13:05, 1:05 PM).
pub fn clock(t: chrono::NaiveTime) -> String {
    use chrono::Timelike;
    let full = crate::regional::time_text(t.hour(), t.minute(), 0);
    // "13:05:00" → "13:05", "1:05:00 PM" → "1:05 PM": the seconds are the last ":00".
    match full.rfind(":00") {
        Some(at) if full[..at].contains(':') => format!("{}{}", &full[..at], &full[at + 3..]),
        _ => full,
    }
}

/// Bytes as the list writes sizes (1.2 GB).
pub fn size(bytes: u64) -> String {
    crate::model::size(bytes)
}
