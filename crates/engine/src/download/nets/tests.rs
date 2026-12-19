//! The rules one network is judged by (`lane`), without a network.

use super::*;
use crate::networks::Given;

/// A network that starts at `now`.
fn lane(main: bool, now: Clock) -> Lane {
    let board = Board::new();
    board.set(vec![Given {
        id: "a".into(),
        name: "A".into(),
        route: crate::net::Route::Down { label: "A".into() },
        dns: Vec::new(),
        until: None,
        limit: None,
    }]);
    let mut lane = Lane::new(board.links()[0].clone(), main, now);
    lane.starts(None, Doing::Fine, now, 8);
    lane
}

fn timeout() -> Error {
    Error::Net {
        kind: NetKind::Timeout,
        cause: String::new(),
    }
}

/// The first request's network opens everything at once; another shows with one connection that
/// it works, and doubles while all of them receive.
#[test]
fn a_network_grows_while_all_its_connections_receive() {
    let now = Clock::now();
    assert_eq!(lane(true, now).may_have(1, 8, None, now), 8);
    let mut l = lane(false, now);
    assert_eq!(l.may_have(0, 8, None, now), 1);
    l.grow(1, 1, 8, now);
    assert_eq!(l.may_have(1, 8, None, now), 2);
    l.grow(2, 1, 8, now);
    assert_eq!(l.may_have(2, 8, None, now), 2, "one of them still waits");
    l.grow(2, 2, 8, now);
    l.grow(4, 4, 8, now);
    assert_eq!(l.may_have(4, 8, None, now), 8);
    // Fewer were chosen for the download since.
    assert_eq!(l.may_have(4, 3, None, now), 3);
    // The server takes three from this address: three, and after a minute one more is tried.
    assert_eq!(l.may_have(3, 8, Some(3), now), 3);
    assert_eq!(l.may_have(3, 8, Some(3), now + HEAL + REST), 4);
}

/// An unreachable network has exactly one connection, from its next try on; bytes bring all of
/// them back.
#[test]
fn an_unreachable_network_is_tried_with_one_connection() {
    let now = Clock::now();
    let mut l = lane(true, now);
    l.doing = Doing::Unreachable;
    l.want = 1;
    l.next_try = now + Duration::from_secs(5);
    assert_eq!(l.may_have(0, 8, None, now), 0);
    assert_eq!(l.may_have(0, 8, None, now + Duration::from_secs(5)), 1);
    assert_eq!(l.may_have(1, 8, None, now + Duration::from_secs(60)), 1);
    l.grow(1, 1, 8, now);
    assert_eq!(l.doing, Doing::Fine);
    assert_eq!(l.may_have(1, 8, None, now), 8);
}

/// With nothing left to do one connection looks again now and then; a part given back brings
/// the others.
#[test]
fn a_network_with_nothing_to_do_rests() {
    let now = Clock::now();
    let mut l = lane(true, now);
    l.resting = true;
    l.rest_until = now + REST;
    assert_eq!(l.may_have(3, 8, None, now), 3);
    assert_eq!(l.may_have(3, 8, None, now + REST), 4);
    l.resting = false;
    assert_eq!(l.may_have(3, 8, None, now), 8);
}

/// What a failure says depends on what its own network's other connections do.
#[test]
fn failures_are_judged_within_their_network() {
    use StatusCode as S;
    let busy = Error::Throttled(S::SERVICE_UNAVAILABLE, None);
    // It had received: a cut answer, whatever the reason.
    assert_eq!(judge(&Error::ShortBody, true, 0), Said::Again);
    assert_eq!(judge(&timeout(), true, 3), Said::Again);
    // Turned away while the others receive: the server's limit for this address.
    assert_eq!(judge(&busy, false, 2), Said::Extra);
    assert_eq!(judge(&Error::Status(S::FORBIDDEN), false, 2), Said::Extra);
    assert_eq!(judge(&timeout(), false, 2), Said::Extra);
    // With none receiving: the network, or the server's answer to it.
    assert_eq!(judge(&timeout(), false, 0), Said::Network);
    assert_eq!(judge(&busy, false, 0), Said::Server);
    assert_eq!(judge(&Error::Status(S::NOT_FOUND), false, 0), Said::Server);
    // Another version of the file comes this way: not a reason to stop the others.
    assert_eq!(judge(&Error::FileChanged, true, 5), Said::Server);
    assert!(!Error::FileChanged.ends_all(false));
    assert!(Error::DiskFull.ends_all(false));
    assert!(Error::Cancelled.ends_all(false) && !Error::Cancelled.ends_all(true));
}

/// Silence counts only beside others that receive.
#[test]
fn silence_is_a_networks_own_only_while_others_receive() {
    let now = Clock::now();
    let mut l = lane(true, now);
    let later = now + Duration::from_secs(20);
    assert!(!l.silent(now, 0, true));
    assert!(!l.silent(later, 0, true), "the others got nothing either");
    assert!(l.silent(later, OTHERS_GOT, true));
    assert!(
        !l.silent(later, OTHERS_GOT * 9, false),
        "it has no connection"
    );
}
