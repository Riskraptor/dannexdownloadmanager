//! How often a network may start a pairing here (`answer`): a hello every `HELLO_EVERY`, and
//! after a reveal that didn't hold together (anyone's junk, or a device trying codes) a wait of
//! `AFTER_BAD`, doubled at each one, up to `AFTER_BAD_MOST`. Such a reveal never counts towards
//! the Pair window's lock (only a code the person saw does): it holds back its own network only.
//! Addresses are counted by network: an IPv6 one by its /64 (a device can take as many addresses
//! in it as it likes), an IPv4 one by itself.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

/// One hello per network this often (a device that keeps trying is held back).
pub const HELLO_EVERY: Duration = Duration::from_secs(2);

/// The wait after a reveal that didn't hold together, doubled at each one, up to the most.
pub const AFTER_BAD: Duration = Duration::from_secs(5);
pub const AFTER_BAD_MOST: Duration = Duration::from_secs(600);

/// A network whose request was declined on its prompt asks no more for this long.
pub const DECLINED_FOR: Duration = Duration::from_secs(600);

/// The most networks noted at once (more: a new one waits until some are forgotten).
const MOST: usize = 256;

/// A network is forgotten this long after its last hello, or after its last bad reveal.
const KEEP: Duration = Duration::from_secs(60);
const BAD_KEPT: Duration = Duration::from_secs(1800);

/// The network an address is counted by: an IPv6 one's /64, an IPv4 one (mapped or not) itself.
pub(crate) fn net_of(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(Ipv6Addr::from(u128::from(a) & !u128::from(u64::MAX))),
        },
    }
}

struct Knock {
    last: Instant,
    bad: u32,
    /// No hello before this.
    until: Instant,
}

impl Knock {
    fn kept(&self, now: Instant) -> bool {
        let keep = if self.bad > 0 { BAD_KEPT } else { KEEP };
        now < self.until || now.duration_since(self.last) < keep
    }
}

/// Each network's last hello and bad reveals.
#[derive(Default)]
pub(crate) struct Limit {
    by: HashMap<IpAddr, Knock>,
}

impl Limit {
    /// Whether `ip` may say hello now; noted when it may.
    pub(crate) fn hello(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.by.retain(|_, k| k.kept(now));
        let net = net_of(ip);
        if let Some(k) = self.by.get_mut(&net) {
            if now < k.until {
                return false;
            }
            k.last = now;
            k.until = now + HELLO_EVERY;
            return true;
        }
        if self.by.len() >= MOST {
            return false;
        }
        self.by.insert(
            net,
            Knock {
                last: now,
                bad: 0,
                until: now + HELLO_EVERY,
            },
        );
        true
    }

    /// A request from `ip` was declined on its prompt (Not now): its network asks no more for
    /// [`DECLINED_FOR`] (this side may still pick it in its own Pair window).
    pub(crate) fn decline(&mut self, ip: IpAddr, now: Instant) {
        let k = self.by.entry(net_of(ip)).or_insert(Knock {
            last: now,
            bad: 0,
            until: now,
        });
        k.last = now;
        k.until = k.until.max(now + DECLINED_FOR);
    }

    /// A reveal from `ip` didn't hold together: its network waits longer for its next hello.
    pub(crate) fn bad(&mut self, ip: IpAddr, now: Instant) {
        let k = self.by.entry(net_of(ip)).or_insert(Knock {
            last: now,
            bad: 0,
            until: now,
        });
        k.bad = k.bad.saturating_add(1);
        k.last = now;
        let wait = AFTER_BAD
            .saturating_mul(1u32 << (k.bad - 1).min(16))
            .min(AFTER_BAD_MOST);
        k.until = now + wait;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    /// A hello every few seconds; after each reveal that didn't hold together the wait doubles,
    /// for that network only.
    #[test]
    fn a_network_waits_longer_after_each_bad_reveal() {
        let mut l = Limit::default();
        let t = Instant::now();
        let at = |s: f64| t + Duration::from_secs_f64(s);
        let a = ip("192.168.1.20");
        assert!(l.hello(a, at(0.0)));
        assert!(!l.hello(a, at(1.0)), "too soon");
        assert!(l.hello(a, at(2.1)));
        l.bad(a, at(2.2));
        assert!(!l.hello(a, at(2.2 + 4.9)));
        assert!(
            l.hello(ip("192.168.1.21"), at(3.0)),
            "another address isn't held"
        );
        assert!(l.hello(a, at(2.2 + 5.1)));
        l.bad(a, at(8.0));
        assert!(!l.hello(a, at(8.0 + 9.9)), "doubled");
        assert!(l.hello(a, at(8.0 + 10.1)));
        // Never more than the most, and remembered as long.
        for k in 0..20 {
            l.bad(a, at(20.0 + f64::from(k)));
        }
        assert!(!l.hello(a, at(39.0 + 599.0)));
        assert!(l.hello(a, at(39.0 + 601.0)));
    }

    /// A declined request holds its network back ten minutes, others not.
    #[test]
    fn a_declined_network_waits() {
        let mut l = Limit::default();
        let t = Instant::now();
        let a = ip("192.168.1.20");
        assert!(l.hello(a, t));
        l.decline(a, t);
        assert!(!l.hello(a, t + DECLINED_FOR - Duration::from_secs(1)));
        assert!(l.hello(ip("192.168.1.21"), t + Duration::from_secs(3)));
        assert!(l.hello(a, t + DECLINED_FOR + Duration::from_secs(1)));
    }

    /// Finding: 256 IPv6 addresses filled the table and every hello was refused. They count as
    /// their /64: one device's many addresses are one network, held as one.
    #[test]
    fn addresses_count_by_network() {
        let mut l = Limit::default();
        let t = Instant::now();
        assert!(l.hello(ip("fd12:3456:789a:1::1"), t));
        for k in 2..400u16 {
            let a = IpAddr::V6(Ipv6Addr::new(0xfd12, 0x3456, 0x789a, 1, k, 0, 0, k));
            assert!(!l.hello(a, t), "the same /64");
        }
        assert!(l.hello(ip("192.168.1.7"), t), "the table isn't full");
        assert!(l.hello(ip("fd12:3456:789a:2::1"), t), "another /64");
        assert_eq!(net_of(ip("::ffff:192.168.1.7")), ip("192.168.1.7"));
    }
}
