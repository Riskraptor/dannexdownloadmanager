use std::time::Instant;

use crate::app::watch::{HOSTS_REFRESH, HOSTS_RETRY, hosts_due};

/// Options → Accounts: the services' host lists are asked for as the accounts are set up, and
/// again while one didn't come (DDM started with the computer before the network: without them
/// no link went through an account until Options changed); once all came, now and then. Never
/// without accounts, nor twice at once.
#[test]
fn host_lists_missing_are_asked_for_again() {
    let t = Instant::now();
    assert!(
        hosts_due(true, false, false, None, t),
        "set up: asked at once"
    );
    assert!(
        !hosts_due(false, false, false, None, t),
        "no account: nothing"
    );
    assert!(!hosts_due(true, false, true, None, t), "one ask at a time");
    assert!(!hosts_due(true, false, false, Some(t), t + HOSTS_RETRY / 2));
    assert!(hosts_due(true, false, false, Some(t), t + HOSTS_RETRY));
    assert!(
        !hosts_due(true, true, false, Some(t), t + HOSTS_RETRY),
        "all came"
    );
    assert!(hosts_due(true, true, false, Some(t), t + HOSTS_REFRESH));
}
