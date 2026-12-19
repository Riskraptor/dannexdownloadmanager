//! The torrent search held to a chosen network adapter, played by a second address of this
//! computer (127.0.0.2, or the loopback device on Linux): its questions to nodes and its
//! connections to peers leave through it, and nothing leaves while it is down. Not on macOS,
//! which holds sockets by the interface's index.
#![cfg(not(target_os = "macos"))]

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;

use mdm_engine::Route;
use mdm_engine::net::Binding;
use mdm_search::dht::{self, Dht, Rpc, Table};
use mdm_search::krpc::Node;
use mdm_search::wire::{self, Want, WireError};
use mdm_search::{Budget, Counters, Id, fetch};
use tokio_util::sync::CancellationToken;

fn adapter() -> Route {
    Route::Bound(Arc::new(Binding {
        label: "Lab adapter".into(),
        name: "lo".into(),
        v4: Some(Ipv4Addr::new(127, 0, 0, 2)),
        loopback_too: true,
        ..Default::default()
    }))
}

fn down() -> Route {
    Route::Down {
        label: "Lab adapter".into(),
    }
}

/// Where the adapter's packets come from (Linux holds a socket to the device, not the address).
fn source() -> IpAddr {
    let last = if cfg!(windows) { 2 } else { 1 };
    Ipv4Addr::new(127, 0, 0, last).into()
}

/// A node through `route`; with no adapter it stays on this computer (a test never waits on
/// the computer's networks).
async fn node(route: &Route, stop: &CancellationToken) -> std::io::Result<Arc<Rpc>> {
    let local = if route.is_any() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    Rpc::bind(
        SocketAddr::from((local, 0)),
        route,
        Arc::new(Counters::default()),
        Arc::new(Budget::new(0)),
        true,
        stop.clone(),
    )
    .await
}

fn v4(a: SocketAddr) -> SocketAddrV4 {
    match a {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!("loopback IPv4"),
    }
}

#[tokio::test]
async fn nodes_and_peers_are_asked_through_the_adapter() {
    let other = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let peer = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let stop = CancellationToken::new();
    let rpc = node(&adapter(), &stop).await.unwrap();
    let known = Node {
        id: Id([1; 20]),
        addr: v4(other.local_addr().unwrap()),
    };
    let dht = Dht::new(rpc, Table::new(vec![known]), Vec::new());
    let mut buf = [0u8; 2048];
    let (_, asked) = tokio::join!(
        dht::get_peers(&dht, Id([0; 20]), None, 1, false),
        tokio::time::timeout(Duration::from_secs(10), other.recv_from(&mut buf)),
    );
    assert_eq!(asked.expect("asked").unwrap().1.ip(), source());

    let (budget, counters) = (Arc::new(Budget::new(0)), Arc::new(Counters::default()));
    let at = peer.local_addr().unwrap();
    let from = tokio::spawn(async move { peer.accept().await.unwrap().1.ip() });
    // The peer hangs up at once: only where it was asked from matters.
    let _ = wire::fetch(&adapter(), at, Id([0; 20]), Want::Whole, &budget, &counters).await;
    assert_eq!(from.await.unwrap(), source());
}

#[tokio::test]
async fn nothing_leaves_while_the_adapter_is_down() {
    let stop = CancellationToken::new();
    assert!(node(&down(), &stop).await.is_err(), "no socket at all");
    let peer = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let (budget, counters) = (Arc::new(Budget::new(0)), Arc::new(Counters::default()));
    let at = peer.local_addr().unwrap();
    let r = wire::fetch(&down(), at, Id([0; 20]), Want::Whole, &budget, &counters).await;
    assert!(matches!(r, Err(WireError::Connect)), "{r:?}");
    let came = tokio::time::timeout(Duration::from_millis(300), peer.accept()).await;
    assert!(came.is_err(), "a peer was connected to");
}

/// The DHT stopped (the adapter changed): a torrent being asked for ends at once, with every
/// connection to its peers, instead of going on by the old way.
#[tokio::test]
async fn a_torrent_asked_for_ends_with_its_dht() {
    let silent = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let at = v4(silent.local_addr().unwrap());
    let stop = CancellationToken::new();
    let rpc = node(&Route::Any, &stop).await.unwrap();
    let dht = Dht::new(rpc, Table::new(Vec::new()), Vec::new());
    let (budget, counters) = (Arc::new(Budget::new(0)), Arc::new(Counters::default()));
    let asking = fetch::metadata_from(
        &dht,
        Id([0; 20]),
        None,
        Some(at),
        0,
        Want::Whole,
        &budget,
        &counters,
        None,
    );
    let stopping = async {
        // Connected, and never answered.
        let held = silent.accept().await.unwrap();
        stop.cancel();
        held
    };
    let (got, _held) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(asking, stopping)
    })
    .await
    .expect("it ended with its DHT");
    assert!(got.got.is_none());
}
