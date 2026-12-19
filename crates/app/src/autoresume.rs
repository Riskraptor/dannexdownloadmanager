//! Downloads that failed on something that passes start again by themselves (Options → Downloads →
//! "When a download fails, try again": how often, as long as it takes by default):
//!
//! - the network did (no connection, one gone quiet or broken off): soon at first, then every half
//!   minute, and after an hour of failures every few minutes, for as long as the network stays
//!   away (a night, a trip). The moment it is back (`App::route_changed`: an adapter has an
//!   address again) every download it failed goes on at once;
//! - the server is down, or says it is too busy: after half a minute, then less and less often, for
//!   about a day;
//! - the site turned it away with its bot check: when the site has rested (siterest.rs).
//!
//! A download that got bytes since its last failure starts counting again. Stopped by hand,
//! finished or removed: forgotten. Downloads in a running queue are the queue's to retry.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The network: the first wait; doubled after each failure up to [`MOST`].
const FIRST: Duration = Duration::from_secs(5);
const MOST: Duration = Duration::from_secs(30);
/// Failures in a row (with no bytes between them) for about an hour; after them the waits are
/// [`LATER`].
pub const TRIES: u32 = 120;
const LATER: Duration = Duration::from_secs(120);

/// A server that is down: the first waits, in seconds; the last one from then on.
const SERVER: [u64; 5] = [30, 60, 120, 300, 600];
/// It is given up on after this many in a row: about a day.
const SERVER_TRIES: u32 = 147;
/// Those of about its first hour.
const SERVER_HOUR: u32 = 8;
/// The longest wait a server may ask for itself (`Retry-After`).
const MOST_SAID: Duration = Duration::from_secs(3600);

/// What a failed download waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Network,
    /// The server is down or too busy; when it said to ask again, if it did.
    Server(Option<Duration>),
    /// The site refused it with its bot check and rests this long.
    Site(Duration),
}

/// When a failed download starts again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub wait: Duration,
    /// This failure is the one after which the waits for the network grow long ([`LATER`]): said
    /// once.
    pub slowing: bool,
}

/// Failures in a row, with no bytes between them.
#[derive(Clone, Copy)]
struct Count {
    /// For this reason, and whatever the reason.
    tries: u32,
    all: u32,
    why: Why,
    /// The bytes the download had at the last one.
    bytes: u64,
}

impl Count {
    /// Whether what it waits for has kept it waiting for about an hour (a site that refused its
    /// bot check: a second time).
    fn long(&self) -> bool {
        let soon = match self.why {
            Why::Network => TRIES,
            Why::Server(_) => SERVER_HOUR,
            Why::Site(_) => 1,
        };
        self.tries > soon
    }
}

#[derive(Default)]
pub struct AutoResume {
    /// When each one starts again.
    waiting: HashMap<u64, (Instant, Count)>,
    /// Those started again: their count, kept for their next failure.
    running: HashMap<u64, Count>,
}

impl AutoResume {
    /// Download `id` failed with `downloaded` bytes, for `why`: when it starts again, if it does
    /// (`limit`: how often the person lets it, None as long as it takes).
    pub fn failed(
        &mut self,
        id: u64,
        downloaded: u64,
        why: Why,
        limit: Option<u32>,
        now: Instant,
    ) -> Option<Retry> {
        let before = self
            .running
            .remove(&id)
            .or_else(|| self.waiting.remove(&id).map(|(_, c)| c));
        let mut count = Count {
            tries: 1,
            all: 1,
            why,
            bytes: downloaded,
        };
        if let Some(before) = before.filter(|b| downloaded <= b.bytes) {
            count.all = before.all.saturating_add(1);
            if std::mem::discriminant(&before.why) == std::mem::discriminant(&why) {
                count.tries = before.tries.saturating_add(1);
            }
        }
        if limit.is_some_and(|most| count.all > most) {
            return None;
        }
        let tries = count.tries;
        let wait = match why {
            Why::Network if tries > TRIES => LATER,
            Why::Network => (FIRST * 2u32.pow((tries - 1).min(8))).min(MOST),
            Why::Server(_) if tries > SERVER_TRIES => return None,
            Why::Server(said) => {
                let own = SERVER[(tries as usize - 1).min(SERVER.len() - 1)];
                Duration::from_secs(own).max(said.unwrap_or_default().min(MOST_SAID))
            }
            Why::Site(rest) => rest,
        };
        self.waiting.insert(id, (now + wait, count));
        Some(Retry {
            wait,
            slowing: why == Why::Network && tries == TRIES + 1,
        })
    }

    /// The downloads waiting for their next try, while the network is expected back: not those
    /// that only look for it now and then (its hour is over).
    pub fn soon(&self) -> impl Iterator<Item = u64> + '_ {
        self.waiting
            .iter()
            .filter(|(_, (_, count))| !count.long())
            .map(|(id, _)| *id)
    }

    /// The downloads whose wait is over, now counted as started again.
    pub fn due(&mut self, now: Instant) -> Vec<u64> {
        let due: Vec<u64> = self
            .waiting
            .iter()
            .filter(|(_, (at, _))| *at <= now)
            .map(|(id, _)| *id)
            .collect();
        for id in &due {
            if let Some((_, count)) = self.waiting.remove(id) {
                self.running.insert(*id, count);
            }
        }
        due
    }

    /// Download `id`, due, waits on until `at` after all (another one of its site goes first).
    pub fn put_off(&mut self, id: u64, at: Instant) {
        if let Some(count) = self.running.remove(&id) {
            self.waiting.insert(id, (at, count));
        }
    }

    /// The network is back: the wait of every download it failed is over now (its count of
    /// failures kept: one that fails again waits as it would have).
    pub fn network_back(&mut self, now: Instant) {
        for (at, count) in self.waiting.values_mut() {
            if count.why == Why::Network {
                *at = (*at).min(now);
            }
        }
    }

    /// Finished, stopped by hand, removed, or failed some other way: not started again.
    pub fn forget(&mut self, id: u64) {
        self.waiting.remove(&id);
        self.running.remove(&id);
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// When download `id` starts again by itself, and what it waits for; None when it doesn't.
    pub fn waits(&self, id: u64) -> Option<(Instant, Why)> {
        self.waiting.get(&id).map(|(at, c)| (*at, c.why))
    }
}

/// What `item` waits for, in a sentence with the time left (its progress window).
pub fn waiting_text(item: &crate::model::Item) -> Option<String> {
    let time = item.again_in()?;
    let said = match item.retry?.1 {
        // i18n: a download's status: the network failed it; {time} until it starts again by itself, e.g. "25 sec"
        Why::Network => crate::i18n::t("The network failed. Trying again in {time}"),
        // i18n: a download's status: its server is down or too busy; {time} until it is asked again, e.g. "4 min 10 sec"
        Why::Server(_) => crate::i18n::t("The server is down or too busy. Trying again in {time}"),
        // i18n: a download's status: the site refused it because it takes DDM for a robot (a bot check); all of the site's downloads wait; {time} until one tries again
        Why::Site(_) => crate::i18n::t("The site takes DDM for a robot. Trying again in {time}"),
    };
    Some(crate::i18n::fmt(said, &[("time", &time)]))
}

#[cfg(test)]
mod tests;
