//! IPv4 and IPv6, where a site answers them differently.
//!
//! Some sites refuse over one what they give over the other: a link signed for the address that
//! loaded its page (the browser went over IPv4, the download over IPv6), a host that blocks whole
//! IPv6 networks. A download refused so (401, 403) asks once more over the other family; what
//! worked is remembered for the site (`remember`) and kept in the resume state.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    V4,
    V6,
}

impl Family {
    pub fn of(ip: IpAddr) -> Family {
        match ip {
            IpAddr::V4(_) => Family::V4,
            // An IPv4 address written as IPv6 goes over IPv4.
            IpAddr::V6(v6) if v6.to_ipv4_mapped().is_some() => Family::V4,
            IpAddr::V6(_) => Family::V6,
        }
    }

    pub fn other(self) -> Family {
        match self {
            Family::V4 => Family::V6,
            Family::V6 => Family::V4,
        }
    }

    /// `ips` of this family; all of them when there is none.
    pub(crate) fn among(self, ips: Vec<IpAddr>) -> Vec<IpAddr> {
        if ips.iter().any(|ip| Family::of(*ip) == self) {
            ips.into_iter()
                .filter(|ip| Family::of(*ip) == self)
                .collect()
        } else {
            ips
        }
    }
}

impl std::fmt::Display for Family {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Family::V4 => "IPv4",
            Family::V6 => "IPv6",
        })
    }
}

/// How long a site's family is remembered, and for how many sites.
const REMEMBER: Duration = Duration::from_secs(24 * 60 * 60);
const MOST: usize = 200;

#[derive(Default)]
struct Known(HashMap<String, (Family, Instant)>);

impl Known {
    fn note(&mut self, host: &str, family: Family, now: Instant) {
        self.0.retain(|_, (_, at)| now - *at < REMEMBER);
        if self.0.len() >= MOST
            && let Some(oldest) = self.0.iter().min_by_key(|(_, (_, at))| *at)
        {
            let oldest = oldest.0.clone();
            self.0.remove(&oldest);
        }
        self.0.insert(host.to_ascii_lowercase(), (family, now));
    }

    fn get(&self, host: &str, now: Instant) -> Option<Family> {
        self.0
            .get(&host.to_ascii_lowercase())
            .filter(|(_, at)| now - *at < REMEMBER)
            .map(|(f, _)| *f)
    }
}

fn known() -> &'static Mutex<Known> {
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    KNOWN.get_or_init(Default::default)
}

/// `host` gave over `family` what it refused over the other.
pub(crate) fn remember(host: &str, family: Family) {
    known().lock().unwrap().note(host, family, Instant::now());
}

/// The family `host` is to be asked over, when it refused the other lately.
pub(crate) fn for_host(host: &str) -> Option<Family> {
    known().lock().unwrap().get(host, Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_addresses_unless_there_are_none() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let both = vec![ip("2001:db8::1"), ip("192.0.2.1"), ip("::ffff:192.0.2.2")];
        assert_eq!(
            Family::V4.among(both.clone()),
            [ip("192.0.2.1"), ip("::ffff:192.0.2.2")]
        );
        assert_eq!(Family::V6.among(both), [ip("2001:db8::1")]);
        let four = vec![ip("192.0.2.1")];
        assert_eq!(Family::V6.among(four.clone()), four);
    }

    #[test]
    fn a_sites_family_is_remembered_for_a_day_and_the_list_stays_short() {
        let start = Instant::now();
        let mut k = Known::default();
        k.note("Files.Example", Family::V4, start);
        assert_eq!(k.get("files.example", start), Some(Family::V4));
        assert_eq!(k.get("other.example", start), None);
        for i in 0..MOST as u64 {
            k.note(
                &format!("{i}.example"),
                Family::V6,
                start + Duration::from_secs(i + 1),
            );
        }
        assert_eq!(k.0.len(), MOST);
        assert_eq!(k.get("files.example", start), None, "the oldest made room");
        let later = start + REMEMBER + Duration::from_secs(MOST as u64 + 1);
        assert_eq!(k.get("0.example", later), None);
    }
}
