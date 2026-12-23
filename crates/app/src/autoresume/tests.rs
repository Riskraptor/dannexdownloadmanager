//! The waits after a failure: how long, for what, and when they end.

use super::*;

/// A failure of the network, tried again for as long as it takes.
fn net(a: &mut AutoResume, id: u64, downloaded: u64, now: Instant) -> Retry {
    a.failed(id, downloaded, Why::Network, None, now).unwrap()
}

/// Soon at first, every half minute, then every two minutes after about an hour: never
/// given up (a night without the network needs nobody at the computer in the morning).
#[test]
fn waits_grow_then_hold_and_never_give_up() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    let mut waits = Vec::new();
    for _ in 0..6 {
        let r = net(&mut a, 1, 100, t);
        assert!(!r.slowing);
        waits.push(r.wait.as_secs());
        assert!(a.due(t).is_empty(), "not before its wait");
        assert_eq!(a.due(t + MOST), vec![1]);
    }
    assert_eq!(waits, [5, 10, 20, 30, 30, 30]);
    let mut total = waits.iter().sum::<u64>();
    for _ in 6..TRIES {
        total += net(&mut a, 1, 100, t).wait.as_secs();
        a.due(t + LATER);
    }
    assert!(
        (3000..=4000).contains(&total),
        "about an hour of tries: {total} s"
    );
    let r = net(&mut a, 1, 100, t);
    assert_eq!(
        r,
        Retry {
            wait: LATER,
            slowing: true
        },
        "said once"
    );
    a.due(t + LATER);
    for _ in 0..1000 {
        let r = net(&mut a, 1, 100, t);
        assert_eq!(
            r,
            Retry {
                wait: LATER,
                slowing: false
            }
        );
        assert_eq!(a.due(t + LATER), vec![1]);
    }
}

#[test]
fn bytes_since_the_last_failure_start_the_count_again() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    for _ in 0..4 {
        net(&mut a, 7, 10, t);
        a.due(t + MOST);
    }
    assert_eq!(net(&mut a, 7, 500, t).wait, FIRST);
}

#[test]
fn forgotten_ones_are_not_started() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    net(&mut a, 3, 0, t);
    a.forget(3);
    assert!(a.due(t + MOST).is_empty());
    assert_eq!(net(&mut a, 3, 0, t).wait, FIRST, "counted from the start");
}

/// The network back: every waiting download goes on now, its count kept.
#[test]
fn the_network_back_starts_every_waiting_download_at_once() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    for _ in 0..5 {
        net(&mut a, 1, 0, t);
        a.due(t + MOST);
    }
    net(&mut a, 1, 0, t);
    net(&mut a, 2, 0, t);
    assert!(a.due(t + Duration::from_secs(1)).is_empty());
    a.network_back(t + Duration::from_secs(1));
    let mut due = a.due(t + Duration::from_secs(1));
    due.sort();
    assert_eq!(due, [1, 2]);
    assert_eq!(net(&mut a, 1, 0, t).wait, MOST, "its count kept");
}

/// A server that is down is asked less and less often, and given up on after about a day.
#[test]
fn a_server_that_is_down_is_waited_for_for_a_day() {
    let mut a = AutoResume::default();
    let mut now = Instant::now();
    let began = now;
    let mut waits = Vec::new();
    while let Some(r) = a.failed(1, 0, Why::Server(None), None, now) {
        assert_eq!(a.waits(1), Some((now + r.wait, Why::Server(None))));
        now += r.wait;
        assert_eq!(a.due(now), [1]);
        waits.push(r.wait.as_secs());
    }
    assert_eq!(waits[..7], [30, 60, 120, 300, 600, 600, 600]);
    let hours = now.duration_since(began).as_secs() / 3600;
    assert!((23..=25).contains(&hours), "{hours} hours");
    assert!(a.waits(1).is_none() && !a.is_waiting(), "given up");
    // A day later it starts from the first wait.
    let again = a.failed(1, 0, Why::Server(None), None, now).unwrap();
    assert_eq!(again.wait.as_secs(), 30);
}

/// The server's own word on when to ask again is kept when it is longer.
#[test]
fn a_servers_own_wait_is_kept() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    let mut wait = |said: Option<u64>| {
        let why = Why::Server(said.map(Duration::from_secs));
        a.failed(1, 0, why, None, t).unwrap().wait.as_secs()
    };
    assert_eq!(wait(Some(5)), 30, "never sooner than DDM's own wait");
    assert_eq!(wait(Some(900)), 900);
    assert_eq!(wait(Some(86400 * 7)), MOST_SAID.as_secs(), "never a week");
}

/// The person's number of tries: none, or that many, whatever failed; bytes since the last
/// failure start the count again.
#[test]
fn as_many_tries_as_the_person_chose() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    assert_eq!(a.failed(1, 0, Why::Network, Some(0), t), None);
    let later = t + Duration::from_secs(3600);
    let tries = |a: &mut AutoResume, bytes: u64, why: Why| {
        let r = a.failed(2, bytes, why, Some(3), t);
        a.due(later);
        r.is_some()
    };
    assert!(tries(&mut a, 0, Why::Network));
    assert!(tries(&mut a, 0, Why::Server(None)));
    assert!(tries(&mut a, 0, Why::Network));
    assert!(!tries(&mut a, 0, Why::Network), "three, whatever failed");
    for _ in 0..3 {
        assert!(tries(&mut a, 10, Why::Network));
    }
    assert!(tries(&mut a, 20, Why::Network), "more came: counted again");
}

/// Only what the network failed goes on at once when it is back: a server that is down, or a
/// site that rests, isn't asked sooner.
#[test]
fn the_network_back_leaves_the_other_waits() {
    let mut a = AutoResume::default();
    let t = Instant::now();
    net(&mut a, 1, 0, t);
    a.failed(2, 0, Why::Server(None), None, t);
    a.failed(3, 0, Why::Site(Duration::from_secs(120)), None, t);
    a.network_back(t);
    assert_eq!(a.due(t), [1]);
    assert_eq!(a.due(t + Duration::from_secs(30)), [2]);
    assert_eq!(a.due(t + Duration::from_secs(120)), [3]);
}

/// What is done when the downloads end ("Shut down", "Sleep") waits about an hour for a server or
/// the network, not the day a server that is down gets; and for a site's first rest.
#[test]
fn the_computers_end_waits_an_hour_for_them() {
    let waited = |why, bound: u32| {
        let mut a = AutoResume::default();
        let (t, mut total) = (Instant::now(), 0);
        for _ in 0..bound {
            let r = a.failed(1, 100, why, None, t).unwrap();
            if a.soon().next().is_none() {
                return Some(total);
            }
            total += r.wait.as_secs();
            a.due(t + r.wait);
        }
        None
    };
    for why in [Why::Network, Why::Server(None)] {
        let total = waited(why, 200).expect("not for ever");
        assert!((3000..=4000).contains(&total), "{why:?}: {total} s");
    }
    let rest = Duration::from_secs(1800);
    assert_eq!(waited(Why::Site(rest), 9), Some(1800));
}
