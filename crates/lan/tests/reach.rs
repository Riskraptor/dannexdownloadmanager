//! Finding paired DDMs and pairing from one side, on 127.0.0.1 only: a DDM found by its name
//! (mDNS on loopback) while no announcement gets through, paired with one click there and the
//! other asked by its prompt; Not now never counts; a paired DDM followed to its new address by its
//! name; asked directly where it was when the network drops the rest; and each one's state (how
//! it is reached, or why not).

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use mdm_lan::{Link, PairView, Problem};

mod common;
use common::{Machine, free_udp, paired};

/// Each finds the other by its name (mDNS on 127.0.0.1).
fn names(a: &Machine, b: &Machine) {
    let (na, nb) = (free_udp(), free_udp());
    a.remote.set_mdns(mdm_mdns::Transport::Unicast {
        bind: na,
        peers: vec![nb],
    });
    b.remote.set_mdns(mdm_mdns::Transport::Unicast {
        bind: nb,
        peers: vec![na],
    });
}

async fn until<T>(what: &str, secs: u64, mut f: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(t) = f() {
            return t;
        }
        assert!(Instant::now() < end, "{what}: not in time");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// A port no one listens on: announcements sent there are lost (a router that drops them).
fn black_hole() -> SocketAddr {
    free_udp()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_click_pairs_with_a_ddm_found_by_its_name() {
    let hole = black_hole();
    let a = Machine::new("WORK-PC", free_udp(), vec![hole]);
    let b = Machine::new("LIVING-ROOM-PC", free_udp(), vec![hole]);
    names(&a, &b);
    // Only A opens Pair with DDM.
    a.lan.open_pairing();
    let found = until("A lists B by its name", 10, || match a.lan.pairing() {
        PairView::Looking(l) => l.into_iter().find(|f| f.id == b.lan.id()),
        _ => None,
    })
    .await;
    assert_eq!(found.name, "LIVING-ROOM-PC");
    a.lan.pair_with(&found);
    // B's person is asked, with the code A shows.
    let req = until("B asks", 10, || b.lan.request()).await;
    assert_eq!(req.name, "WORK-PC");
    let (code, prompted) = until("A's code", 10, || match a.lan.pairing() {
        PairView::Code { code, prompted, .. } => Some((code, prompted)),
        _ => None,
    })
    .await;
    assert_eq!(req.code, code, "the same code on both");
    assert!(prompted, "A says B asks its person");
    b.lan.approve();
    a.lan.approve();
    until("both paired", 10, || {
        (matches!(a.lan.pairing(), PairView::Paired(_))
            && matches!(b.lan.pairing(), PairView::Paired(_)))
        .then_some(())
    })
    .await;
    assert!(b.lan.request().is_none());
    // Each one's state: reached over this computer's network (127.0.0.1 here).
    let p = until("B online at A", 10, || {
        a.lan.peers().into_iter().find(|p| p.online)
    })
    .await;
    assert_eq!(
        (p.name.as_str(), p.link, p.problem),
        ("LIVING-ROOM-PC", Some(Link::Network), None)
    );
    a.lan.close_pairing();
}

/// Not now: the other side is told at once, nothing counts, and that network asks no more for a
/// while (this side can still pick it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn not_now_never_counts_and_holds_that_network_back() {
    let hole = black_hole();
    let a = Machine::new("WORK-PC", free_udp(), vec![hole]);
    let b = Machine::new("LIVING-ROOM-PC", free_udp(), vec![hole]);
    names(&a, &b);
    a.lan.open_pairing();
    let pick = || async {
        let found = until("A lists B", 10, || match a.lan.pairing() {
            PairView::Looking(l) => l.into_iter().find(|f| f.id == b.lan.id()),
            _ => None,
        })
        .await;
        a.lan.pair_with(&found);
    };
    pick().await;
    until("B asks", 10, || b.lan.request()).await;
    b.lan.decline();
    until("A told", 10, || {
        matches!(
            a.lan.pairing(),
            PairView::Failed(mdm_lan::pair::Failure::Refused)
        )
        .then_some(())
    })
    .await;
    assert!(b.lan.request().is_none());
    assert_eq!(
        b.lan.pairing(),
        PairView::Closed,
        "nothing left on B's screen"
    );
    // Asked again at once: B's side refuses it (its network is held back), quietly.
    a.lan.open_pairing();
    pick().await;
    until("refused", 10, || {
        matches!(a.lan.pairing(), PairView::Failed(_)).then_some(())
    })
    .await;
    assert!(b.lan.request().is_none(), "not asked again");
    assert!(!matches!(b.lan.pairing(), PairView::Locked(_)));
    // B picks A itself: that works.
    b.lan.open_pairing();
    let found = until("B lists A", 10, || match b.lan.pairing() {
        PairView::Looking(l) => l.into_iter().find(|f| f.id == a.lan.id()),
        _ => None,
    })
    .await;
    a.lan.close_pairing();
    b.lan.pair_with(&found);
    let req = until("A asks", 10, || a.lan.request()).await;
    assert_eq!(req.name, "LIVING-ROOM-PC");
}

/// A paired DDM whose address changed (its listener moved; no announcement gets through) is
/// followed by its name, checked there before it is believed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_ddm_is_followed_by_its_name() {
    let (a, b) = paired("WORK-PC", "LIVING-ROOM-PC").await;
    let hole = black_hole();
    a.on(vec![hole]);
    b.on(vec![hole]);
    names(&a, &b);
    let before = a.lan.address_of(&b.lan.id()).unwrap();
    // B's listener stops and starts again elsewhere (another port: another address).
    b.off();
    b.on(vec![hole]);
    let now = until("B listens again", 10, || match b.remote.status() {
        mdm_remote::Status::Listening(l) => Some(l[0]),
        _ => None,
    })
    .await;
    assert_ne!(now, before);
    until("A follows B", 15, || {
        (a.lan.address_of(&b.lan.id()) == Some(now)).then_some(())
    })
    .await;
    assert!(a.lan.peers()[0].online);
}

/// No announcement and no name gets through: each paired DDM is asked directly where it was.
/// Its state says why it isn't reached: not found (off), not answering where it was heard (a
/// firewall), unpaired there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn asked_directly_and_each_state_said() {
    let (a, b) = paired("WORK-PC", "LIVING-ROOM-PC").await;
    let hole = black_hole();
    a.on(vec![hole]);
    // B at a fixed address, so that it comes back there.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    b.remote.apply(mdm_remote::Config {
        on: false,
        port,
        listen: "127.0.0.1".into(),
        hosts: Vec::new(),
    });
    b.on(vec![hole]);
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    a.lan.hint(&b.lan.id(), at);
    until("A reaches B at its new port", 10, || {
        (a.lan.address_of(&b.lan.id()) == Some(at) && a.lan.peers()[0].online).then_some(())
    })
    .await;
    // B goes away: no longer taken as there, and not found (not "refusing").
    b.off();
    a.lan.look_now();
    let p = until("B gone at A", 10, || {
        a.lan.peers().into_iter().find(|p| !p.online)
    })
    .await;
    assert_eq!(p.problem, Some(Problem::NotFound));
    assert_eq!(p.link, None);
    // Back at its address: asked directly, it is there again.
    b.on(vec![hole]);
    a.lan.look_now();
    until("B back at A", 10, || {
        a.lan
            .peers()
            .into_iter()
            .find(|p| p.online && p.problem.is_none())
    })
    .await;
    // Heard somewhere that refuses (its firewall): not answering, there.
    let nowhere = SocketAddr::from(([127, 0, 0, 1], free_udp().port()));
    b.off();
    a.lan.look_now();
    until("B gone again", 10, || {
        a.lan.peers().into_iter().find(|p| !p.online)
    })
    .await;
    a.lan.hint(&b.lan.id(), nowhere);
    until("not answering", 10, || {
        a.lan
            .peers()
            .into_iter()
            .find(|p| p.problem == Some(Problem::NoAnswer(nowhere)))
    })
    .await;
    // B forgot A: unpaired there.
    b.on(vec![hole]);
    b.lan.remove(&a.lan.id());
    a.lan.look_now();
    until("unpaired there", 10, || {
        a.lan
            .peers()
            .into_iter()
            .find(|p| p.problem == Some(Problem::Unpaired))
    })
    .await;
}
