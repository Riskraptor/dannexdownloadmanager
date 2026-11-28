//! When each subscription is checked: every N minutes after its last check, sooner the first
//! time, later after failures (each wait longer than the one before, up to a day; a site that
//! refused waits at least half an hour), and how many checks run at once: a few in all, two at
//! most per site, so one slow or broken site never holds the others.

use super::model::{MIN_MINUTES, Problem, Sub};
use super::store::Store;

/// Checks at once, in all and per site.
pub const MAX_CHECKS: usize = 6;
pub const PER_SITE: usize = 2;
/// The longest wait after failures.
const MAX_BACKOFF: i64 = 24 * 3600;
/// A subscription waiting for the video tools looks again this soon.
const TOOLS_WAIT: i64 = 60;

/// When subscription `s` is next checked (Unix seconds), checked every `minutes`; None while
/// it is paused. Spread by its id over a couple of minutes, so many due together don't all go
/// at once.
pub fn next_at(s: &Sub, minutes: u32) -> Option<i64> {
    if s.paused {
        return None;
    }
    let Some(last) = s.checked else {
        return Some(s.added);
    };
    let every = i64::from(minutes.max(MIN_MINUTES)) * 60;
    let spread = (s.id as i64 * 37) % 120;
    if s.failures == 0 {
        return Some(last + every + spread);
    }
    let wait = match s.problem {
        Some(Problem::NoTools) => TOOLS_WAIT,
        // Offline: soon, and never long (the network comes back).
        Some(Problem::Offline) => (300_i64 << (s.failures - 1).min(4)).min(3600),
        // Refused: never sooner than half an hour, doubling.
        Some(Problem::Refused) => (every.max(1800) << (s.failures - 1).min(8)).min(MAX_BACKOFF),
        _ => (every << (s.failures - 1).min(8)).min(MAX_BACKOFF),
    };
    Some(last + wait.max(60) + spread)
}

/// The subscriptions due at `now`, the longest overdue first.
pub fn due(store: &Store, now: i64) -> Vec<u64> {
    let mut due: Vec<(i64, u64)> = store
        .subs
        .iter()
        .filter_map(|s| {
            let t = next_at(s, store.minutes)?;
            // A clock put back (its last check "in the future"): due now, not days later.
            let t = if s.checked.is_some_and(|c| c > now + 300) {
                now
            } else {
                t
            };
            (t <= now).then_some((t, s.id))
        })
        .collect();
    due.sort();
    due.into_iter().map(|(_, id)| id).collect()
}

/// Of the subscriptions `due` (id, site), those to start now: at most `MAX_CHECKS` running in
/// all and `PER_SITE` per site, counting `running` (sites of the checks under way).
pub fn pick(due: &[(u64, String)], running: &[String]) -> Vec<u64> {
    let mut sites: Vec<String> = running.to_vec();
    let mut out = Vec::new();
    for (id, site) in due {
        if sites.len() >= MAX_CHECKS {
            break;
        }
        if sites.iter().filter(|s| *s == site).count() >= PER_SITE {
            continue;
        }
        sites.push(site.clone());
        out.push(*id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::model::{Opts, Problem};
    use super::super::source::Source;
    use super::*;

    fn store_with(n: usize) -> Store {
        let mut s = Store::default();
        for i in 0..n {
            s.add(
                "x",
                Source::Feed {
                    url: format!("https://f{i}.example/x.xml"),
                },
                "",
                Opts::default(),
                0,
                1000,
            );
        }
        s
    }

    #[test]
    fn checked_every_n_minutes_and_backed_off_after_failures() {
        let mut st = store_with(1);
        let id = st.subs[0].id;
        let spread = (id as i64 * 37) % 120;
        assert_eq!(due(&st, 999), Vec::<u64>::new());
        assert_eq!(due(&st, 1000), [id], "a new one at once");
        st.take(id, None, &[], 2000);
        let every = 30 * 60;
        assert_eq!(next_at(&st.subs[0], 30), Some(2000 + every + spread));
        assert!(due(&st, 2000 + every).is_empty());
        assert_eq!(due(&st, 2000 + every + spread), [id]);
        // Failures: longer each time, up to a day.
        let mut waits = Vec::new();
        for k in 0..12 {
            st.failed(id, Problem::Gone, "404".into(), 10_000 * (k + 1));
            waits.push(next_at(&st.subs[0], 30).unwrap() - 10_000 * (k + 1) - spread);
        }
        assert_eq!(&waits[..3], [every, 2 * every, 4 * every]);
        assert!(waits.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(*waits.last().unwrap(), MAX_BACKOFF);
        // Refused: half an hour at least, even checked every 5 minutes.
        st.take(id, None, &[], 50_000);
        st.failed(id, Problem::Refused, "429".into(), 60_000);
        assert_eq!(next_at(&st.subs[0], 5), Some(60_000 + 1800 + spread));
        // Offline: soon, never long.
        st.take(id, None, &[], 50_000);
        for _ in 0..10 {
            st.failed(id, Problem::Offline, "no route".into(), 70_000);
        }
        assert_eq!(next_at(&st.subs[0], 30), Some(70_000 + 3600 + spread));
        // Waiting for the tools isn't a failure.
        st.take(id, None, &[], 50_000);
        st.failed(id, Problem::NoTools, String::new(), 80_000);
        assert_eq!(st.subs[0].failures, 0);
        // Paused: never.
        st.subs[0].paused = true;
        assert_eq!(next_at(&st.subs[0], 30), None);
        assert!(due(&st, i64::MAX / 2).is_empty());
    }

    #[test]
    fn a_few_checks_at_once_and_two_per_site() {
        let due: Vec<(u64, String)> = [
            (1, "youtube.com"),
            (2, "youtube.com"),
            (3, "youtube.com"),
            (4, "feeds.a"),
            (5, "feeds.b"),
            (6, "youtube.com"),
            (7, "feeds.c"),
            (8, "feeds.d"),
            (9, "feeds.e"),
        ]
        .map(|(i, s)| (i, s.to_owned()))
        .to_vec();
        assert_eq!(pick(&due, &[]), [1, 2, 4, 5, 7, 8]);
        assert_eq!(pick(&due, &["youtube.com".to_owned()]), [1, 4, 5, 7, 8]);
        let busy: Vec<String> = (0..MAX_CHECKS).map(|i| format!("s{i}")).collect();
        assert!(pick(&due, &busy).is_empty());
    }
}
