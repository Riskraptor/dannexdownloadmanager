//! Learned per-host connection limits (beyond IDM, D-012): when a host refuses extra connections
//! while others to it are receiving data, it allows at least those — the most ever seen working
//! at a refusal is the cap (counting connections still connecting, or keeping the smallest
//! count, learned 1 for a host that allows 2: benchmark 2026-10-30). After two such observations the
//! cap applies — to this download and to later ones — instead of every extra connection using
//! up its retries (wasted time, and a risk of being banned). Forgotten after `DECAY`.
//!
//! A host counts a person's connections, whichever download they belong to: so do these tables
//! ([`HostLimits::hold`]). A cap learned from one download's own was too low as soon as another
//! one held some of them. A download the host turns away while the others hold its connections
//! asks for one ([`HostLimits::want`]), and the one with the most gives it ([`HostLimits::give`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch;

/// How long a learned cap lasts without being seen again.
pub const DECAY: Duration = Duration::from_secs(10 * 60);
/// Observations before a cap applies (one refusal can be a hiccup).
const NEEDED: u32 = 2;

#[derive(Debug, Default)]
pub struct HostLimits {
    hosts: Mutex<HashMap<String, Learned>>,
    busy: Mutex<HashMap<String, Busy>>,
    /// Told each time an answer ends.
    ended: watch::Sender<()>,
}

/// Who holds a host's connections now, and who waits for one. A download is named by a number of
/// its own (`who`), the same for as long as it holds or wants something here.
#[derive(Debug, Default)]
struct Busy {
    held: HashMap<usize, u32>,
    /// Whether one was given up for it.
    wants: HashMap<usize, bool>,
}

/// One connection `who` has an answer of a host on, until dropped.
#[derive(Debug)]
pub struct Held {
    limits: Arc<HostLimits>,
    host: String,
    who: usize,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.limits.change(&self.host, |b| {
            if let Some(n) = b.held.get_mut(&self.who) {
                *n -= 1;
            }
            b.held.retain(|_, n| *n > 0);
        });
        self.limits.ended.send_replace(());
    }
}

/// `who` waits for a connection of a host that other downloads hold, until dropped.
#[derive(Debug)]
pub struct Want {
    limits: Arc<HostLimits>,
    host: String,
    who: usize,
}

impl Drop for Want {
    fn drop(&mut self) {
        self.limits.change(&self.host, |b| {
            b.wants.remove(&self.who);
        });
    }
}

#[derive(Debug, Clone, Copy)]
struct Learned {
    cap: u32,
    seen: u32,
    at: Instant,
}

impl HostLimits {
    /// The connections `host` is known to allow, if learned.
    pub fn cap(&self, host: &str) -> Option<u32> {
        let mut hosts = self.hosts.lock().unwrap();
        match hosts.get(host) {
            Some(l) if l.at.elapsed() >= DECAY => {
                hosts.remove(host);
                None
            }
            Some(l) if l.seen >= NEEDED => Some(l.cap),
            _ => None,
        }
    }

    fn change<T>(&self, host: &str, how: impl FnOnce(&mut Busy) -> T) -> T {
        let mut all = self.busy.lock().unwrap();
        let busy = all.entry(host.to_owned()).or_default();
        let out = how(busy);
        if busy.held.is_empty() && busy.wants.is_empty() {
            all.remove(host);
        }
        out
    }

    /// `host` answers a connection of download `who`: it counts until what this returns is
    /// dropped. More at once than a learned cap says: the cap goes up.
    pub fn hold(self: &Arc<Self>, host: &str, who: usize) -> Held {
        let now = self.change(host, |b| {
            *b.held.entry(who).or_default() += 1;
            b.held.values().sum()
        });
        self.working(host, now);
        Held {
            limits: self.clone(),
            host: host.to_owned(),
            who,
        }
    }

    /// The connections `host` answers now, every download's.
    pub fn held(&self, host: &str) -> u32 {
        self.change(host, |b| b.held.values().sum())
    }

    /// Those of them that aren't `who`'s.
    pub fn others(&self, host: &str, who: usize) -> u32 {
        self.change(host, |b| {
            let others = b.held.iter().filter(|(w, _)| **w != who);
            others.map(|(_, n)| n).sum()
        })
    }

    /// What the cap learned for `host` leaves `who` beside the other downloads' connections:
    /// never none, as whoever has none asks and waits (`download::turns`).
    pub fn room(&self, host: &str, who: usize) -> Option<u32> {
        let cap = self.cap(host)?;
        Some(cap.saturating_sub(self.others(host, who)).max(1))
    }

    /// `who` was turned away by `host` and waits: the others leave it one.
    pub fn want(self: &Arc<Self>, host: &str, who: usize) -> Want {
        self.change(host, |b| b.wants.entry(who).or_insert(false).to_owned());
        Want {
            limits: self.clone(),
            host: host.to_owned(),
            who,
        }
    }

    /// The downloads beside `who` that wait for a connection of `host`.
    pub fn wanted(&self, host: &str, who: usize) -> u32 {
        self.change(host, |b| {
            b.wants.keys().filter(|w| **w != who).count() as u32
        })
    }

    /// `who` gives up one of its connections to `host` now, for a download that has none: true
    /// once for each that waits, for the download holding the most, at least two.
    pub fn give(&self, host: &str, who: usize) -> bool {
        self.change(host, |b| {
            let mine = b.held.get(&who).copied().unwrap_or(0);
            let most = b.held.values().copied().max().unwrap_or(0);
            if mine < 2 || mine < most {
                return false;
            }
            let next = b.wants.iter_mut().find(|(w, given)| **w != who && !**given);
            next.map(|(_, given)| *given = true).is_some()
        })
    }

    /// Returns when one of the connections other downloads than `who` hold to `host` ends.
    pub async fn one_ended(&self, host: &str, who: usize) {
        let mut told = self.ended.subscribe();
        let had = self.others(host, who);
        while had > 0 && self.others(host, who) >= had {
            if told.changed().await.is_err() {
                return;
            }
        }
    }

    /// An extra connection to `host` was refused while `working` others were receiving data.
    /// Returns the cap once it applies.
    pub fn refused(&self, host: &str, working: u32) -> Option<u32> {
        let working = working.max(1);
        let mut hosts = self.hosts.lock().unwrap();
        let l = hosts.entry(host.to_owned()).or_insert(Learned {
            cap: working,
            seen: 0,
            at: Instant::now(),
        });
        if l.at.elapsed() >= DECAY {
            *l = Learned {
                cap: working,
                seen: 0,
                at: Instant::now(),
            };
        }
        l.cap = l.cap.max(working);
        l.seen += 1;
        l.at = Instant::now();
        (l.seen >= NEEDED).then_some(l.cap)
    }

    /// `working` connections to `host` are receiving data at once: a learned cap below that
    /// was too low (refusals can arrive before an accepted connection's first byte) — raise it.
    pub fn working(&self, host: &str, working: u32) {
        let mut hosts = self.hosts.lock().unwrap();
        if let Some(l) = hosts.get_mut(host)
            && working > l.cap
        {
            l.cap = working;
        }
    }

    /// What `host`'s refusals taught, forgotten: they came as the whole server or the network
    /// went (#4: every connection refused while the network was out, or answered 403 by a link
    /// that expired), not from a connection limit. Learned again from the next real refusals.
    pub fn forget(&self, host: &str) {
        self.hosts.lock().unwrap().remove(host);
    }

    /// Everything learned, for display: (host, cap).
    pub fn learned(&self) -> Vec<(String, u32)> {
        let hosts = self.hosts.lock().unwrap();
        let mut v: Vec<(String, u32)> = hosts
            .iter()
            .filter(|(_, l)| l.seen >= NEEDED && l.at.elapsed() < DECAY)
            .map(|(h, l)| (h.clone(), l.cap))
            .collect();
        v.sort();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_teach_the_most_that_worked() {
        let h = HostLimits::default();
        assert_eq!(h.refused("x.org", 1), None, "one refusal can be a hiccup");
        assert_eq!(h.cap("x.org"), None);
        // A refusal while only one other was receiving doesn't hide that two worked before.
        assert_eq!(h.refused("x.org", 2), Some(2));
        assert_eq!(h.refused("x.org", 1), Some(2));
        assert_eq!(h.cap("x.org"), Some(2));
        // More seen working later raises it; fewer never lowers it.
        h.working("x.org", 3);
        h.working("x.org", 1);
        assert_eq!(h.cap("x.org"), Some(3));
        h.working("y.org", 5);
        assert_eq!(h.cap("y.org"), None, "nothing refused there: no cap");
        assert_eq!(h.cap("other.org"), None);
        assert_eq!(h.learned(), vec![("x.org".to_owned(), 3)]);
        h.forget("x.org");
        assert_eq!(h.cap("x.org"), None, "forgotten after an outage taught it");
        assert_eq!(h.refused("x.org", 1), None, "learned again from scratch");
    }

    /// The host counts all of a person's connections: six of one download's and two of another's
    /// are eight, and each has what the other leaves.
    #[test]
    fn every_downloads_connections_count() {
        let h = Arc::new(HostLimits::default());
        let mut a: Vec<Held> = (0..6).map(|_| h.hold("x.org", 1)).collect();
        let b: Vec<Held> = (0..2).map(|_| h.hold("x.org", 2)).collect();
        let _elsewhere = h.hold("y.org", 2);
        assert_eq!((h.held("x.org"), h.others("x.org", 2)), (8, 6));
        assert_eq!(h.room("x.org", 2), None, "nothing refused: no limit");
        h.refused("x.org", h.held("x.org"));
        assert_eq!(h.refused("x.org", h.held("x.org")), Some(8));
        assert_eq!((h.room("x.org", 1), h.room("x.org", 2)), (Some(6), Some(2)));
        assert_eq!(h.room("x.org", 3), Some(1), "never none");
        a.truncate(3);
        assert_eq!(h.room("x.org", 2), Some(5));
        drop(b);
        assert_eq!(h.others("x.org", 1), 0);
        // One more than it was thought to allow, taken: it allows more.
        let _more: Vec<Held> = (0..6).map(|_| h.hold("x.org", 4)).collect();
        assert_eq!(h.cap("x.org"), Some(9));
    }

    #[test]
    fn the_one_with_the_most_gives_one_up_for_each_that_waits() {
        let h = Arc::new(HostLimits::default());
        let a: Vec<Held> = (0..3).map(|_| h.hold("x.org", 1)).collect();
        let _b: Vec<Held> = (0..2).map(|_| h.hold("x.org", 2)).collect();
        assert!(!h.give("x.org", 1), "nobody waits");
        let want = h.want("x.org", 3);
        assert_eq!((h.wanted("x.org", 1), h.wanted("x.org", 3)), (1, 0));
        assert!(!h.give("x.org", 2) && h.give("x.org", 1));
        assert!(!h.give("x.org", 1), "one, once");
        drop(want);
        assert_eq!(h.wanted("x.org", 1), 0);
        // A download's only connection is never given away.
        drop(a);
        let _c = h.hold("z.org", 1);
        let _want = h.want("z.org", 2);
        assert!(!h.give("z.org", 1));
    }

    #[tokio::test]
    async fn the_end_of_anothers_connection_is_told() {
        let h = Arc::new(HostLimits::default());
        h.one_ended("x.org", 1).await; // nobody's: nothing to wait for
        let (mine, theirs) = (h.hold("x.org", 1), h.hold("x.org", 2));
        let waits = h.one_ended("x.org", 1);
        tokio::pin!(waits);
        let soon = Duration::from_millis(30);
        assert!(tokio::time::timeout(soon, &mut waits).await.is_err());
        drop(mine);
        assert!(tokio::time::timeout(soon, &mut waits).await.is_err());
        drop(theirs);
        waits.await;
        assert!(h.busy.lock().unwrap().is_empty(), "nothing kept");
    }
}
