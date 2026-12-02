//! Finding the paired DDMs beyond the announcements, whatever the network lets through: by their
//! name on the local network (mDNS, the remote control's [`mdm_remote::Remote::nearby`]), every
//! adapter and IPv6 too, checked before it is believed (anyone can say a name); directly at their
//! last address when the router drops broadcasts and multicast (some keep Wi-Fi devices apart);
//! and all of it again at once when the computer wakes from sleep. And the Pair window's list:
//! every DDM with LAN Boost on heard by its name, though its own window isn't open (it is asked
//! there: `pair::answer`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::{Found, Inner};

/// A paired DDM heard by its name elsewhere than where it is reached is asked there at most this
/// often.
const CHECK_EVERY: Duration = Duration::from_secs(30);
/// Every paired DDM is asked directly where it is reached (or was last) this often.
const DIRECT_EVERY: Duration = Duration::from_secs(60);
/// A tick that comes this much later than the one before by the wall clock: the computer slept
/// (a second's tick doesn't run while it does).
const WOKE_AFTER: Duration = Duration::from_secs(20);

pub(crate) struct Nearby {
    wall: SystemTime,
    checked: HashMap<String, Instant>,
    direct: Option<Instant>,
}

impl Nearby {
    pub(crate) fn new() -> Nearby {
        Nearby {
            wall: SystemTime::now(),
            checked: HashMap::new(),
            direct: None,
        }
    }

    /// Once a second. True when the computer has just woken from sleep: everything is looked at
    /// again (the caller says hello as well).
    pub(crate) fn tick(&mut self, inner: &Arc<Inner>) -> bool {
        let now = SystemTime::now();
        let woke = woke(self.wall, now);
        self.wall = now;
        if woke {
            tracing::info!("LAN Boost: the computer woke up; looking for the paired DDMs again");
            inner.remote.look_now();
            self.checked.clear();
            self.direct = None;
        }
        let nearby = inner.remote.nearby();
        self.paired_by_name(inner, &nearby);
        listed(inner, &nearby);
        if self.direct.is_none_or(|t| t.elapsed() >= DIRECT_EVERY) {
            self.direct = Some(Instant::now());
            inner.ask_directly();
        }
        woke
    }

    /// A paired DDM heard by its name (its id, and its authority's pin as paired) where it isn't
    /// reached now: asked there (`Inner::check`), the cable first while it answered there lately.
    fn paired_by_name(&mut self, inner: &Arc<Inner>, nearby: &[mdm_remote::advert::Nearby]) {
        for n in nearby {
            let Some(peer) = inner.peers.lock().unwrap().get(&n.id).cloned() else {
                continue;
            };
            if mdm_remote::authority_pin(&peer.ca()) != n.ca {
                continue;
            }
            let at = inner.addr_of(&n.id);
            if inner.is_online(&n.id) && at.is_some_and(|a| n.addrs.contains(&a)) {
                continue;
            }
            if self
                .checked
                .get(&n.id)
                .is_some_and(|t| t.elapsed() < CHECK_EVERY)
            {
                continue;
            }
            self.checked.insert(n.id.clone(), Instant::now());
            let mut order = n.addrs.clone();
            if let Some(cable) = crate::ask_order(inner.online_since(&n.id), n.addrs[0])
                .into_iter()
                .find(|a| crate::on_cable(*a))
            {
                order.retain(|a| *a != cable);
                order.insert(0, cable);
            }
            inner.check(&n.id, order, true);
        }
    }
}

/// The Pair window's list, while it is open: the DDMs with LAN Boost on heard by their name
/// (not one paired and reached now), at the address that network reaches; and the names of those
/// heard with LAN Boost off (the window says why they can't be picked).
fn listed(inner: &Arc<Inner>, nearby: &[mdm_remote::advert::Nearby]) {
    if !inner.pairing.lock().unwrap().is_open() {
        return;
    }
    let reached: Vec<bool> = nearby
        .iter()
        .map(|n| inner.is_online(&n.id) && inner.peers.lock().unwrap().get(&n.id).is_some())
        .collect();
    let mut off = Vec::new();
    let mut p = inner.pairing.lock().unwrap();
    for (n, reached) in nearby.iter().zip(reached) {
        if !n.lan {
            off.push(n.name.clone());
            continue;
        }
        if reached {
            continue;
        }
        p.heard(Found {
            id: n.id.clone(),
            name: n.name.clone(),
            addr: n.addrs[0],
        });
    }
    drop(p);
    *inner.lan_off.lock().unwrap() = off;
}

/// Whether a tick at `now` after one at `last` (by the wall clock) comes after a sleep: far later
/// than a second; a clock set back is no sleep.
fn woke(last: SystemTime, now: SystemTime) -> bool {
    now.duration_since(last).is_ok_and(|d| d > WOKE_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_is_told_by_the_wall_clock() {
        let t = SystemTime::now();
        assert!(!woke(t, t + Duration::from_secs(1)), "a tick");
        assert!(!woke(t, t + Duration::from_secs(5)), "a busy moment");
        assert!(woke(t, t + Duration::from_secs(3600)), "an hour asleep");
        assert!(
            !woke(t, t - Duration::from_secs(3600)),
            "the clock set back"
        );
    }
}
