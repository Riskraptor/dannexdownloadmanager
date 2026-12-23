//! One download over several networks at once (`Options::networks`, #12), on this computer's
//! loopback: 127.0.0.2, .3 and .4 stand for a computer's internet connections, and the lab server
//! gives each a line of its own (`LabServer::set_client`). macOS answers on 127.0.0.1 only, so
//! these run on Windows and Linux.
#![cfg(not(target_os = "macos"))]

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::download::State;
use mdm_engine::net::{Binding, Route};
use mdm_engine::networks::{Board, Choice, Given};
use mdm_engine::{Destination, Download, NetworkState, NetworkView, Options, Request};
use mdm_labserver::{Client, Config, Faults, LabServer, content};

mod fake_dns;
use fake_dns::fake_dns;

const SEED: u64 = 12;

fn ip(n: u8) -> IpAddr {
    IpAddr::from([127, 0, 0, n])
}

/// The network at 127.0.0.`n`.
fn network(n: u8) -> Given {
    Given {
        id: format!("net{n}"),
        name: format!("Network {n}"),
        route: Route::Bound(Arc::new(Binding {
            label: format!("Network {n}"),
            v4: Some([127, 0, 0, n].into()),
            loopback_too: true,
            ..Binding::default()
        })),
        dns: Vec::new(),
        until: None,
        limit: None,
    }
}

/// The same, its cable pulled out.
fn down(n: u8) -> Given {
    Given {
        route: Route::Down {
            label: format!("Network {n}"),
        },
        ..network(n)
    }
}

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

fn line(s: &LabServer, n: u8, how: &str) {
    s.set_client(ip(n), Some(Client::parse(how).unwrap()));
}

fn opts(choice: &Choice) -> Options {
    Options {
        networks: Some(choice.clone()),
        ..Options::default()
    }
}

/// A download under way and its folder.
struct Under {
    dl: Download,
    dir: tempfile::TempDir,
}

fn start(s: &LabServer, path: &str, opts: Options) -> Under {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: s.url(path).parse().unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    Under {
        dl: Download::start(req, opts),
        dir,
    }
}

fn check(path: &Path, size: u64) {
    let data = std::fs::read(path).unwrap();
    assert_eq!(data.len() as u64, size);
    let mut want = vec![0; data.len()];
    content::fill(SEED, 0, &mut want);
    assert!(data == want, "content mismatch");
}

impl Under {
    fn view(&self, n: u8) -> Option<NetworkView> {
        let id = format!("net{n}");
        let all = self.dl.networks()?;
        all.list.into_iter().find(|v| v.id == id)
    }

    /// Waits until `what` holds (at most half a minute), the download still running.
    async fn until(&self, what: &str, holds: impl Fn(&Under) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !holds(self) {
            let s = self.dl.snapshot();
            assert!(
                !matches!(s.state, State::Failed | State::Done | State::Cancelled),
                "{what}: {:?} {:?}\n{:#?}",
                s.state,
                s.error,
                s.events
            );
            assert!(Instant::now() < deadline, "{what}: {:#?}", s.events);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The whole file, right byte for byte; its events.
    async fn whole(self, size: u64) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !matches!(self.dl.snapshot().state, State::Done | State::Failed) {
            let s = self.dl.snapshot();
            assert!(
                Instant::now() < deadline,
                "{:?} {:#?}",
                self.dl.networks(),
                s.events
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let s = self.dl.snapshot();
        let events: Vec<String> = s.events.into_iter().map(|e| e.text).collect();
        let out = match self.dl.wait().await {
            Ok(out) => out,
            Err(e) => panic!("{e}\n{events:#?}"),
        };
        check(&out.path, size);
        drop(self.dir);
        events
    }
}

fn both() -> (Arc<Board>, Choice) {
    let board = Board::new();
    board.set(vec![network(2), network(3)]);
    let choice = Choice::all(board.clone());
    (board, choice)
}

/// Two lines of unequal speed: the file is whole and right, the faster one brought more, and it
/// took about what both lines together need.
#[tokio::test]
async fn two_networks_bring_one_file_each_at_its_speed() {
    let s = server("").await;
    line(&s, 2, "line=4M");
    line(&s, 3, "line=2M");
    let (_board, choice) = both();
    let began = Instant::now();
    let d = start(&s, &format!("/gen/24M/a.bin?seed={SEED}"), opts(&choice));
    d.whole(24 << 20).await;
    let took = began.elapsed().as_secs_f64();
    let (fast, slow) = (s.sent_to(ip(2)) as f64, s.sent_to(ip(3)) as f64);
    // 4 s at 6 MB/s; the fast line alone needs 6 s.
    assert!(took < 5.6, "took {took:.1} s");
    assert!(fast > slow * 1.4, "{fast} against {slow}");
    assert!(slow > (24 << 20) as f64 * 0.2, "{fast} against {slow}");
    // The limiters count what each brought.
    let brought: u64 = choice
        .board()
        .links()
        .iter()
        .map(|l| l.limiter().taken())
        .sum();
    assert!(brought >= 24 << 20, "{brought}");
}

/// A network whose line goes dead for good, in silence or with its connections cut: the other
/// brings the rest, the dead one's parts too.
#[tokio::test]
async fn a_network_that_dies_leaves_its_parts_to_the_other() {
    for dies in ["line=2M&gone_after=2M", "line=2M&gone_after=2M&cut=1"] {
        let s = server("").await;
        line(&s, 2, "line=4M");
        line(&s, 3, dies);
        let (_board, choice) = both();
        let began = Instant::now();
        let d = start(&s, &format!("/gen/24M/b.bin?seed={SEED}"), opts(&choice));
        let events = d.whole(24 << 20).await;
        let took = began.elapsed();
        assert!(
            took < Duration::from_secs(16),
            "{dies}: {took:?} {events:#?}"
        );
    }
}

/// The only network goes (its cable pulled out) and comes back: the download waits, without
/// failing, and goes on.
#[tokio::test]
async fn the_only_network_goes_and_comes_back() {
    let s = server("").await;
    line(&s, 2, "line=6M");
    let board = Board::new();
    board.set(vec![network(2)]);
    let d = start(
        &s,
        &format!("/gen/24M/c.bin?seed={SEED}"),
        opts(&Choice::all(board.clone())),
    );
    d.until("it starts", |d| d.dl.snapshot().downloaded > 4 << 20)
        .await;
    board.set(vec![down(2)]);
    d.until("it is seen", |d| {
        d.view(2)
            .is_some_and(|v| v.state == NetworkState::Offline && v.connections == 0)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let had = d.dl.snapshot().downloaded;
    assert_eq!(d.dl.snapshot().state, State::Downloading);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(d.dl.snapshot().downloaded, had, "nothing without a network");
    board.set(vec![network(2)]);
    d.whole(24 << 20).await;
}

/// A network that appears while the download runs joins it; switched off in the progress window
/// it stops at once, and on again it goes on.
#[tokio::test]
async fn networks_join_and_are_switched_while_it_runs() {
    let s = server("").await;
    line(&s, 2, "line=2M");
    line(&s, 3, "line=2M");
    let board = Board::new();
    board.set(vec![network(2)]);
    let choice = Choice::all(board.clone());
    let d = start(&s, &format!("/gen/24M/d.bin?seed={SEED}"), opts(&choice));
    d.until("it starts", |d| d.dl.snapshot().downloaded > 1 << 20)
        .await;
    assert_eq!(s.sent_to(ip(3)), 0);
    board.set(vec![network(2), network(3)]);
    d.until("the new one brings bytes", |_| s.sent_to(ip(3)) > 512 << 10)
        .await;
    choice.switch("net3", false);
    d.until("it stops", |d| {
        d.view(3)
            .is_some_and(|v| v.state == NetworkState::Off && v.connections == 0)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let had = s.sent_to(ip(3));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.sent_to(ip(3)), had, "off is off");
    choice.switch("net3", true);
    d.until("it goes on", |_| s.sent_to(ip(3)) > had + (256 << 10))
        .await;
    d.whole(24 << 20).await;
}

/// A server that takes two connections per address takes two from each network.
#[tokio::test]
async fn a_limit_per_address_holds_for_each_network() {
    let s = server("max_conns=2&rate=1M").await;
    let (_board, choice) = both();
    let d = start(&s, &format!("/gen/20M/e.bin?seed={SEED}"), opts(&choice));
    d.until("each has its two", |d| {
        (2..=3).all(|n| d.view(n).is_some_and(|v| v.receiving == 2))
    })
    .await;
    let began = Instant::now();
    d.whole(20 << 20).await;
    // Four connections of 1 MB/s; one network's two would need 10 s.
    assert!(
        began.elapsed() < Duration::from_secs(9),
        "{:?}",
        began.elapsed()
    );
}

/// The number of connections chosen while it runs holds for each network: more on both, then
/// fewer on both, and the file comes whole.
#[tokio::test]
async fn the_number_of_connections_changes_on_every_network() {
    let s = server("rate=512K").await;
    let (_board, choice) = both();
    let o = Options {
        max_connections: 2,
        ..opts(&choice)
    };
    let d = start(&s, &format!("/gen/32M/a.bin?seed={SEED}"), o);
    let on = |d: &Under, n: u8| d.view(n).map_or(0, |v| v.receiving);
    let are = |n: usize| move |d: &Under| [2, 3].iter().all(|i| on(d, *i) as usize == n);
    d.until("two on each", are(2)).await;
    d.dl.set_connections(5);
    d.until("five on each", are(5)).await;
    d.dl.set_connections(1);
    d.until("one on each", are(1)).await;
    d.dl.set_connections(6);
    s.set_faults(Faults::default());
    d.whole(32 << 20).await;
}

/// A slow phone beside a fast fibre stays in, without being asked over and over.
#[tokio::test]
async fn a_slow_network_is_not_left_out() {
    let s = server("").await;
    line(&s, 2, "line=8M");
    line(&s, 3, "line=128K");
    let (_board, choice) = both();
    let d = start(&s, &format!("/gen/32M/f.bin?seed={SEED}"), opts(&choice));
    d.until("the slow one receives", |d| {
        d.view(3).is_some_and(|v| v.receiving > 0)
    })
    .await;
    let began = Instant::now();
    let slow = |d: &Under| d.view(3).map(|v| v.state);
    d.until("most is in", |d| {
        assert_eq!(slow(d), Some(NetworkState::Active));
        d.dl.snapshot().downloaded > 28 << 20
    })
    .await;
    d.whole(32 << 20).await;
    // It never holds the end up for long.
    assert!(
        began.elapsed() < Duration::from_secs(8),
        "{:?}",
        began.elapsed()
    );
    let asked = s.log().iter().filter(|e| e.peer.ip() == ip(3)).count();
    assert!(asked < 40, "{asked} requests");
    assert!(s.sent_to(ip(3)) > 256 << 10);
}

/// A film played while it comes over a fast fibre and a slow phone: the phone brings parts it has
/// in a moment, so what the player reads next is never long in coming.
#[tokio::test]
async fn a_slow_network_keeps_no_player_waiting() {
    let s = server("").await;
    // Where the first request, to this computer, can't be held to its network, it comes from here.
    line(&s, 1, "line=8M");
    line(&s, 2, "line=8M");
    line(&s, 3, "line=128K");
    let (_board, choice) = both();
    let d = start(&s, &format!("/gen/64M/p.bin?seed={SEED}"), opts(&choice));
    let reading = d.dl.reading();
    let began = Instant::now();
    // Where the player has come to, since when it waits there, and its longest wait.
    let (mut at, mut since, mut longest) = (0, Instant::now(), Duration::ZERO);
    while at < 64 << 20 {
        assert!(began.elapsed() < Duration::from_secs(60), "{at}");
        let to = reading.there_from(at);
        if to > at {
            longest = longest.max(since.elapsed());
            (at, since) = (to, Instant::now());
        } else {
            reading.play_from(Some(at));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    d.whole(64 << 20).await;
    assert!(longest < Duration::from_millis(4500), "{longest:?}");
    assert!(s.sent_to(ip(3)) > 256 << 10, "the phone helped");
}

/// The last part sits on a network that went silent: the other fetches it too instead of
/// waiting for it to be given up, and the file is right.
#[tokio::test]
async fn the_last_part_is_raced_for() {
    let s = server("").await;
    line(&s, 2, "line=8M");
    line(&s, 3, "line=512K&gone_after=512K");
    let (_board, choice) = both();
    let began = Instant::now();
    let d = start(&s, &format!("/gen/24M/g.bin?seed={SEED}"), opts(&choice));
    let events = d.whole(24 << 20).await;
    assert!(
        began.elapsed() < Duration::from_secs(9),
        "{:?} {events:#?}",
        began.elapsed()
    );
    assert!(
        events.iter().any(|e| e.contains("a slower network's last")),
        "{events:#?}"
    );
}

/// Stopped while a race runs, and gone on with one network: nothing of the race is taken for
/// downloaded.
#[tokio::test]
async fn a_pause_in_a_race_keeps_only_what_counts() {
    let s = server("").await;
    line(&s, 2, "line=3M");
    line(&s, 3, "line=512K&gone_after=512K");
    let (board, choice) = both();
    let d = start(&s, &format!("/gen/20M/h.bin?seed={SEED}"), opts(&choice));
    // Near its end, where the races are.
    d.until("nearly done", |d| {
        d.dl.snapshot().downloaded > (20 << 20) - (700 << 10)
    })
    .await;
    let file = d.dl.snapshot().file.unwrap();
    d.dl.cancel();
    let Under { dl, dir } = d;
    let _ = dl.wait().await;
    if file.exists() {
        check(&file, 20 << 20); // it was done before the stop
        return;
    }
    let state = mdm_engine::state::state_path(&file);
    let saved = mdm_engine::state::ResumeState::load(&state).unwrap();
    assert!(saved.downloaded() < 20 << 20);
    // Its other network is gone when it goes on.
    board.set(vec![network(2)]);
    s.set_client(ip(2), None);
    let again = Download::resume(state, Default::default(), opts(&choice)).unwrap();
    Under { dl: again, dir }.whole(20 << 20).await;
}

/// A network's data limit reached mid-way stops that network only; more allowed, it is back.
#[tokio::test]
async fn a_spent_allowance_stops_its_network_alone() {
    let s = server("").await;
    line(&s, 2, "line=2M");
    line(&s, 3, "line=2M");
    let (board, choice) = both();
    let d = start(&s, &format!("/gen/24M/i.bin?seed={SEED}"), opts(&choice));
    d.until("both bring", |_| s.sent_to(ip(3)) > 1 << 20).await;
    // One more megabyte is allowed from here.
    let end = board.links()[1].limiter().taken() + (1 << 20);
    let nearly = Given {
        until: Some(end),
        ..network(3)
    };
    board.set(vec![network(2), nearly]);
    d.until("it stops", |d| {
        d.view(3)
            .is_some_and(|v| v.state == NetworkState::LimitReached && v.connections == 0)
    })
    .await;
    let had = d.dl.snapshot().downloaded;
    d.until("the other goes on", |d| {
        d.dl.snapshot().downloaded > had + (1 << 20)
    })
    .await;
    // It went past by what comes in the moment until it is seen, no more.
    let over = board.links()[1].limiter().taken() - end;
    assert!(over < 2 << 20, "{over} bytes past its limit");
    let stopped_at = s.sent_to(ip(3));
    board.set(vec![network(2), network(3)]);
    d.until("it is back", |_| {
        s.sent_to(ip(3)) > stopped_at + (512 << 10)
    })
    .await;
    d.whole(24 << 20).await;
}

/// A speed limit of one network leaves the other alone.
#[tokio::test]
async fn a_speed_limit_holds_for_its_network() {
    let s = server("").await;
    line(&s, 2, "line=4M");
    line(&s, 3, "line=4M");
    let board = Board::new();
    let slowed = Given {
        limit: Some(512 << 10),
        ..network(3)
    };
    board.set(vec![network(2), slowed]);
    let choice = Choice::all(board);
    let began = Instant::now();
    let d = start(&s, &format!("/gen/20M/j.bin?seed={SEED}"), opts(&choice));
    d.whole(20 << 20).await;
    let secs = began.elapsed().as_secs_f64();
    let taken = choice.board().links()[1].limiter().taken() as f64;
    assert!(
        taken < (secs + 2.0) * (512 << 10) as f64,
        "{taken} in {secs:.1} s"
    );
    assert!(secs < 7.0, "{secs:.1} s");
}

/// A server that refuses one network's address is left to the other; one that refuses both fails
/// the download with its answer, at once.
#[tokio::test]
async fn refusals_fail_it_only_when_every_network_meets_them() {
    let s = server("").await;
    line(&s, 2, "line=6M");
    line(&s, 3, "refuse=403");
    let (_board, choice) = both();
    let d = start(&s, &format!("/gen/20M/k.bin?seed={SEED}"), opts(&choice));
    d.until("the refusal is seen", |d| {
        d.view(3)
            .is_some_and(|v| matches!(v.state, NetworkState::Refused(_)))
    })
    .await;
    d.whole(20 << 20).await;

    let s = server("refuse=404").await;
    let d = start(&s, &format!("/gen/20M/k.bin?seed={SEED}"), opts(&choice));
    let failed = tokio::time::timeout(Duration::from_secs(10), d.dl.wait())
        .await
        .expect("at once");
    assert!(failed.is_err());
}

/// A computer that woke: a network given up for unreachable is tried at once, not at its next
/// turn.
#[tokio::test]
async fn waking_tries_every_network_afresh() {
    let s = server("").await;
    line(&s, 2, "line=1M");
    line(&s, 3, "line=1M&gone_after=256K&cut=1");
    let (board, choice) = both();
    // Its next turn is a minute away.
    let opts = Options {
        retry_delay: Duration::from_secs(12),
        ..opts(&choice)
    };
    let d = start(&s, &format!("/gen/18M/l.bin?seed={SEED}"), opts);
    d.until("it is given up", |d| {
        d.view(3)
            .is_some_and(|v| v.state == NetworkState::Unreachable)
    })
    .await;
    line(&s, 3, "line=2M");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.sent_to(ip(3)), 0);
    board.woke();
    d.until("it is back", |_| s.sent_to(ip(3)) > 256 << 10)
        .await;
    d.whole(18 << 20).await;
}

/// With a network adapter chosen in Options (the VPN kill switch), everything goes that one way:
/// none of it over the networks ticked. (A server on this computer is asked from 127.0.0.1 then:
/// only connections that leave it are held to the adapter.)
#[tokio::test]
async fn the_kill_switch_wins() {
    let s = server("").await;
    let (_board, choice) = both();
    let opts = Options {
        route: network(4).route,
        ..opts(&choice)
    };
    let d = start(&s, &format!("/gen/4M/m.bin?seed={SEED}"), opts);
    let events = d.whole(4 << 20).await;
    assert!(
        events.iter().any(|e| e.starts_with("One network: ")),
        "{events:#?}"
    );
    let log = s.log();
    assert!(!log.is_empty());
    let over = |e: &mdm_labserver::LogEntry| [ip(2), ip(3)].contains(&e.peer.ip());
    assert!(!log.iter().any(over), "{log:?}");
}

/// A signed link that expires mid-way: whichever network meets it asks the original address for
/// today's link, and both go on there.
#[tokio::test]
async fn an_expired_link_is_renewed_for_every_network() {
    let s = server("").await;
    line(&s, 2, "line=3M");
    line(&s, 3, "line=3M");
    let (_board, choice) = both();
    let target = format!("/gen/24M/n.bin?seed={SEED}");
    let path = format!(
        "/redirect?ttl_ms=1500&to={}",
        url::form_urlencoded::byte_serialize(target.as_bytes()).collect::<String>()
    );
    let d = start(&s, &path, opts(&choice));
    d.whole(24 << 20).await;
    let from = |n| s.log().iter().filter(|e| e.peer.ip() == ip(n)).count();
    assert!(from(2) > 0 && from(3) > 0);
}

/// Small files: no more requests than they are worth, whichever networks there are.
#[tokio::test]
async fn a_small_file_stays_small_work() {
    let s = server("").await;
    let (_board, choice) = both();
    let d = start(&s, &format!("/gen/200K/o.bin?seed={SEED}"), opts(&choice));
    d.whole(200 << 10).await;
    s.settled().await;
    assert!(s.log().len() <= 5, "{} requests", s.log().len());
}

/// Each network asks its own DNS servers, through itself: a provider's answer (its nearest copy
/// of the file) is for its own line.
#[tokio::test]
async fn each_network_asks_its_own_dns() {
    let s = server("").await;
    line(&s, 2, "line=2M");
    line(&s, 3, "line=2M");
    let port = s.url("/").parse::<url::Url>().unwrap().port().unwrap();
    let (first, second) = (fake_dns().await, fake_dns().await);
    let board = Board::new();
    let with = |n, dns| Given {
        dns: vec![dns],
        ..network(n)
    };
    board.set(vec![with(2, first.0), with(3, second.0)]);
    let choice = Choice::all(board);
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: format!("http://files.mdm.test:{port}/gen/12M/dns.bin?seed={SEED}")
            .parse()
            .unwrap(),
        headers: Default::default(),
        dest: Destination::Dir(dir.path().to_owned()),
    };
    let d = Under {
        dl: Download::start(req, opts(&choice)),
        dir,
    };
    d.whole(12 << 20).await;
    for (n, (_, asked, from)) in [(2, &first), (3, &second)] {
        let asked = asked.lock().unwrap();
        assert!(
            asked.iter().any(|a| a == "files.mdm.test"),
            "{n}: {asked:?}"
        );
        let from = from.lock().unwrap();
        assert!(from.iter().all(|a| *a == ip(n)), "{n}: {from:?}");
        assert!(s.sent_to(ip(n)) > 1 << 20, "network {n} brought its share");
    }
}
