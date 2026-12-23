//! Sites that turned a download away with their bot check rest: nothing of DDM's own asks them
//! again for 2 minutes, then 5, 15 and 30, since asking on is what keeps such a check up. The
//! whole site rests, every download of it, the ones in a running queue too; what the person starts
//! by hand still goes at once. When the rest is over one download goes first and the others follow
//! once the site let it through.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The rests after the first, the second... refusal in a row, in minutes.
const RESTS: [u64; 4] = [2, 5, 15, 30];
/// After the last of them the half hour comes back this many times (about a night), then its
/// downloads stay failed.
const MORE: u32 = 14;
/// How long the one that goes first may take to be let through before another may try.
const FIRST_GOES: Duration = Duration::from_secs(60);
/// A site that refused nothing for this long has its count forgotten.
const FORGOTTEN: Duration = Duration::from_secs(2 * 3600);

#[derive(Clone, Copy, Debug)]
struct Rest {
    /// Refusals in a row.
    times: u32,
    /// It rests until then.
    until: Instant,
    /// The download that goes first after the rest, or that the person started meanwhile, and
    /// when it did.
    tried: Option<(Instant, u64)>,
}

#[derive(Default)]
pub struct SiteRests {
    sites: HashMap<String, Rest>,
}

impl SiteRests {
    /// `site` refused a download with its bot check: how long it rests now; None when it has
    /// refused for too long to go on asking. Several downloads refused together count once.
    pub fn refused(&mut self, site: &str, now: Instant) -> Option<Duration> {
        self.sites
            .retain(|_, r| now.saturating_duration_since(r.until) < FORGOTTEN);
        if let Some(r) = self.sites.get(site)
            && r.until > now
        {
            return Some(r.until - now);
        }
        let times = self.sites.get(site).map_or(0, |r| r.times) + 1;
        if times > RESTS.len() as u32 + MORE {
            self.sites.remove(site);
            return None;
        }
        let rest = RESTS[(times as usize - 1).min(RESTS.len() - 1)];
        let rest = Duration::from_secs(rest * 60);
        self.sites.insert(
            site.to_owned(),
            Rest {
                times,
                until: now + rest,
                tried: None,
            },
        );
        Some(rest)
    }

    /// Whether a download of `site` may start by itself now; else when to ask again. The first
    /// one after a rest goes ([`Self::goes`]), and the others wait for what the site says to it.
    pub fn ask(&self, site: &str, now: Instant) -> Result<(), Instant> {
        match self.sites.get(site) {
            Some(r) if r.until > now => Err(r.until),
            Some(r) if r.tried.is_some_and(|(at, _)| now < at + FIRST_GOES) => {
                Err(now + Duration::from_secs(5))
            }
            _ => Ok(()),
        }
    }

    /// Download `id` of `site` starts now, by itself or by hand.
    pub fn goes(&mut self, site: &str, id: u64, now: Instant) {
        if let Some(r) = self.sites.get_mut(site) {
            r.tried = Some((now, id));
        }
    }

    /// The downloads that went first, with their sites: what the site says to them counts.
    pub fn first_ones(&self) -> Vec<(String, u64)> {
        let first = |(site, r): (&String, &Rest)| Some((site.clone(), r.tried?.1));
        self.sites.iter().filter_map(first).collect()
    }

    /// `site` sends the download that went first: nothing of it waits any more.
    pub fn let_through(&mut self, site: &str) {
        self.sites.remove(site);
    }

    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn rests_grow_and_end_after_about_a_night() {
        let mut s = SiteRests::default();
        let began = Instant::now();
        let mut now = began;
        let mut rests = Vec::new();
        while let Some(rest) = s.refused("files.test", now) {
            rests.push(rest.as_secs() / 60);
            assert_eq!(s.ask("files.test", now), Err(now + rest));
            now += rest;
            assert_eq!(s.ask("files.test", now), Ok(()), "rested");
            s.goes("files.test", 1, now);
        }
        assert_eq!(rests[..6], [2, 5, 15, 30, 30, 30]);
        let hours = now.duration_since(began).as_secs() / 3600;
        assert!((6..=9).contains(&hours), "{hours} hours");
        assert!(s.is_empty(), "given up: a start by hand begins anew");
    }

    /// Ten downloads refused at once are one refusal, and only one of them asks after the rest.
    #[test]
    fn the_whole_site_rests_and_one_goes_first() {
        let mut s = SiteRests::default();
        let t = Instant::now();
        assert_eq!(s.refused("a.test", t), Some(2 * MIN));
        assert_eq!(s.refused("a.test", t + MIN), Some(MIN), "the same refusal");
        assert!(s.ask("a.test", t + MIN).is_err());
        assert_eq!(s.ask("b.test", t), Ok(()), "another site doesn't rest");
        let after = t + 2 * MIN;
        assert_eq!(s.ask("a.test", after), Ok(()));
        s.goes("a.test", 7, after);
        assert!(s.ask("a.test", after).is_err(), "one at a time");
        assert_eq!(s.first_ones(), [("a.test".to_owned(), 7)]);
        // It got through: the others follow at once.
        s.let_through("a.test");
        assert_eq!(s.ask("a.test", after), Ok(()));
        assert!(s.is_empty());
    }

    /// The first one was stopped, or failed another way: the next may try after a minute.
    #[test]
    fn a_first_one_that_says_nothing_doesnt_hold_the_others() {
        let mut s = SiteRests::default();
        let t = Instant::now();
        s.refused("a.test", t);
        let after = t + 2 * MIN;
        s.goes("a.test", 7, after);
        assert!(s.ask("a.test", after).is_err());
        assert_eq!(s.ask("a.test", after + MIN), Ok(()));
        // Refused again: the longer rest.
        assert_eq!(s.refused("a.test", after + MIN), Some(5 * MIN));
    }

    #[test]
    fn an_old_refusal_is_forgotten() {
        let mut s = SiteRests::default();
        let t = Instant::now();
        s.refused("a.test", t);
        assert_eq!(s.refused("a.test", t + 180 * MIN), Some(2 * MIN));
    }
}
