use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::time::SystemTime;

use mdm_ed2k::{PeerState, PeerView, Phase, View};
use mdm_engine::download::{ConnStatus, State};

use super::run::snapshot_of;
use super::*;

const LINK: &str = "ed2k://|file|debian%20netinst.iso|734003200|0123456789ABCDEF0123456789ABCDEF|/|sources,203.0.113.7:4662|/";

fn peer(id: u64, state: PeerState) -> PeerView {
    PeerView {
        id,
        addr: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 7), 4662)),
        name: "a client".into(),
        state,
        speed: 5000,
        downloaded: 1000 * id,
        uploaded: 0,
    }
}

/// A row added with an eD2k file's address keeps the whole link (its sources) when it came with
/// it, and only its own when not; any other address has none.
#[test]
fn a_rows_link_is_the_whole_link_handed_over() {
    let link = mdm_ed2k::FileLink::parse(LINK).unwrap();
    let url = link.to_url();
    let whole = mdm_ipc::Command {
        url: Some(LINK.into()),
        ..Default::default()
    };
    let spec = Ed2kSpec::for_row(&url, &whole).unwrap();
    assert_eq!(spec.file_link().unwrap(), link);
    assert_eq!(spec.file_link().unwrap().sources.len(), 1);
    let bare = Ed2kSpec::for_row(&url, &Default::default()).unwrap();
    assert!(bare.file_link().unwrap().sources.is_empty());
    assert_eq!(bare.file_link().unwrap().hash, link.hash);
    // Another file's link handed over isn't taken for this one.
    let other = mdm_ipc::Command {
        url: Some(LINK.replace("0123456789ABCDEF0123", "FFFF456789ABCDEF0123")),
        ..Default::default()
    };
    assert!(
        Ed2kSpec::for_row(&url, &other)
            .unwrap()
            .file_link()
            .unwrap()
            .sources
            .is_empty()
    );
    let web = url::Url::parse("https://example.com/a.iso").unwrap();
    assert_eq!(Ed2kSpec::for_row(&web, &whole), None);
}

/// The list reads an eD2k download as an engine's: its ranges as segments, the clients it
/// receives from or waits for as connections, its events numbered from its first (past the
/// last fifty kept), and its phases as the engine's states.
#[test]
fn an_ed2k_view_reads_as_the_engines() {
    let url = mdm_ed2k::FileLink::parse(LINK).unwrap().to_url();
    let mut v = View::starting(10_000, PathBuf::from("debian netinst.iso"));
    assert_eq!(snapshot_of(&v, &url).state, State::Probing);
    v.phase = Phase::Queued;
    v.done = 3_000;
    v.ranges = vec![(0, 1_000), (5_000, 7_000)];
    v.peers = vec![
        peer(1, PeerState::Downloading),
        peer(2, PeerState::Queued(4)),
        peer(3, PeerState::Asking),
        peer(4, PeerState::Uploading),
        peer(5, PeerState::NoNeededParts),
    ];
    v.events = (0..50)
        .map(|i| (SystemTime::UNIX_EPOCH, format!("event {i}")))
        .collect();
    v.events_total = 120;
    let s = snapshot_of(&v, &url);
    assert_eq!(s.state, State::Downloading);
    assert_eq!((s.downloaded, s.size), (3_000, Some(10_000)));
    let segs: Vec<_> = s
        .segments
        .iter()
        .map(|g| (g.start, g.cursor, g.end))
        .collect();
    assert_eq!(segs, [(0, 1_000, 1_000), (5_000, 7_000, 7_000)]);
    assert_eq!(s.connections.len(), 3);
    assert!(matches!(s.connections[0].status, ConnStatus::Receiving));
    assert_eq!(s.connections[0].speed, 5000);
    assert!(matches!(s.connections[1].status, ConnStatus::Queued(4)));
    assert_eq!(s.connections[1].speed, 0);
    assert!(matches!(s.connections[2].status, ConnStatus::Connecting));
    assert_eq!(s.events.first().map(|e| e.seq), Some(71));
    assert_eq!(s.events.last().map(|e| e.seq), Some(120));
    for (phase, state) in [
        (Phase::Verifying, State::Verifying),
        (Phase::Done, State::Done),
        (Phase::Stopped, State::Cancelled),
        (Phase::Failed, State::Failed),
    ] {
        v.phase = phase;
        assert_eq!(snapshot_of(&v, &url).state, state);
    }
    v.failure = Some(mdm_ed2k::Failure::HashMismatch);
    v.error = Some("the finished file's hash isn't the link's".into());
    assert!(
        snapshot_of(&v, &url)
            .error
            .is_some_and(|e| e.contains("eD2k hash"))
    );
}

/// The Status column says what an eD2k download waits for before data comes.
#[test]
fn the_status_says_what_it_waits_for() {
    let mut v = View::starting(10_000, PathBuf::from("a.iso"));
    v.phase = Phase::Searching;
    assert_eq!(status(&v).as_deref(), Some("Searching..."));
    v.no_servers = true;
    assert_eq!(status(&v).as_deref(), Some("No eD2k server"));
    v.phase = Phase::Queued;
    v.queue_rank = Some(12);
    assert_eq!(status(&v).as_deref(), Some("Queued #12"));
    v.phase = Phase::Downloading;
    assert_eq!(status(&v), None);
}

/// File Properties' Server row: the network's name while it doesn't run; the server and the
/// sources while it does.
#[test]
fn properties_say_where_it_comes_from() {
    assert_eq!(server_line(None), "eD2k network");
    let mut v = View::starting(10_000, PathBuf::from("a.iso"));
    v.phase = Phase::Downloading;
    v.sources = 12;
    v.peers = vec![peer(1, PeerState::Downloading)];
    assert_eq!(
        server_line(Some(&v)),
        "No eD2k server; 12 sources, 1 connected"
    );
    v.server = Some(mdm_ed2k::ServerView {
        addr: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 5), 4661)),
        name: "Test server".into(),
        connected: true,
        low_id: true,
        users: 0,
        files: 0,
    });
    let line = server_line(Some(&v));
    assert!(line.contains("Test server (203.0.113.5:4661)"), "{line}");
    assert!(line.contains("low ID; 12 sources, 1 connected"), "{line}");
    v.phase = Phase::Stopped;
    assert_eq!(server_line(Some(&v)), "eD2k network");
}

/// The client is made for the network adapter chosen: with another one, the next download gets
/// a new client and the one before ends, instead of staying a minute more where it was.
#[test]
fn the_client_follows_the_network_adapter() {
    use mdm_engine::Route;

    let rt = tokio::runtime::Runtime::new().unwrap();
    let host = Host::default();
    let through = |route: Route| mdm_ed2k::Config {
        route,
        ..Default::default()
    };
    let adapter = Route::Bound(std::sync::Arc::new(mdm_engine::net::Binding {
        label: "Lab adapter".into(),
        v4: Some(Ipv4Addr::new(127, 0, 0, 2)),
        ..Default::default()
    }));
    let first = host.client(rt.handle(), through(Route::Any));
    let same = host.client(rt.handle(), through(Route::Any));
    assert!(!first.ended() && !same.ended());
    let next = host.client(rt.handle(), through(adapter.clone()));
    assert_eq!(next.route(), adapter);
    assert!(first.ended() && !next.ended());
    // As the adapter goes away: its connections close at once.
    host.shutdown();
    assert!(next.ended() && host.running().is_none());
}
