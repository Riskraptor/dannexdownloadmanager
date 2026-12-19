//! A torrent's peers looked up past nodes that never answer, on loopback: three silent nodes
//! closest to the hash, and one farther that knows a peer. The lookup asks the farther one
//! once the silent ones are slow, not after their whole timeout.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_engine::Route;
use mdm_search::bencode::{self, Out, Value};
use mdm_search::dht::{self, Dht, Rpc, Table};
use mdm_search::krpc::Node;
use mdm_search::{Budget, Counters, Id};
use tokio_util::sync::CancellationToken;

fn v4(a: SocketAddr) -> SocketAddrV4 {
    match a {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!(),
    }
}

fn id(first: u8) -> Id {
    let mut b = [0u8; 20];
    b[0] = first;
    Id(b)
}

/// A node on loopback that answers `get_peers` with `peer` and names no other node; `asked`
/// gets when it was first asked.
async fn knowing(me: Id, peer: SocketAddrV4, asked: Arc<Mutex<Option<Instant>>>) -> SocketAddrV4 {
    let sock = tokio::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = v4(sock.local_addr().unwrap());
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf).await else {
                continue;
            };
            let Ok(q) = bencode::decode(&buf[..n]) else {
                continue;
            };
            if q.get(b"y").and_then(Value::bytes) != Some(&b"q"[..]) {
                continue;
            }
            asked.lock().unwrap().get_or_insert_with(Instant::now);
            let tid = q.get(b"t").and_then(Value::bytes).unwrap_or_default();
            let mut value = peer.ip().octets().to_vec();
            value.extend(peer.port().to_be_bytes());
            let reply = Out::dict([
                (
                    "r",
                    Out::dict([
                        ("id", Out::bytes(me.0)),
                        ("token", Out::bytes("tk")),
                        ("values", Out::List(vec![Out::Bytes(value)])),
                    ]),
                ),
                ("t", Out::Bytes(tid.to_vec())),
                ("y", Out::bytes("r")),
            ]);
            let _ = sock.send_to(&reply.encode(), from).await;
        }
    });
    addr
}

#[tokio::test]
async fn a_lookup_asks_past_silent_nodes_without_waiting_them_out() {
    let hash = Id([0u8; 20]);
    let peer = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 7), 6881);
    // Bound and kept, never read: questions to them go unanswered.
    let silent: Vec<std::net::UdpSocket> = (0..3)
        .map(|_| std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap())
        .collect();
    let mut nodes: Vec<Node> = silent
        .iter()
        .enumerate()
        .map(|(i, s)| Node {
            id: id(1 + i as u8),
            addr: v4(s.local_addr().unwrap()),
        })
        .collect();
    let asked = Arc::new(Mutex::new(None));
    nodes.push(Node {
        id: id(0x80),
        addr: knowing(id(0x80), peer, asked.clone()).await,
    });

    let stop = CancellationToken::new();
    let rpc = Rpc::bind(
        SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        &Route::Any,
        Arc::new(Counters::default()),
        Arc::new(Budget::new(0)),
        true,
        stop.clone(),
    )
    .await
    .unwrap();
    let dht = Dht::new(rpc, Table::new(nodes), Vec::new());
    let t = Instant::now();
    let found = dht::get_peers(&dht, hash, None, 16, false).await;
    assert_eq!(found.peers, vec![peer]);
    assert_eq!(found.queries, 4);
    // Before: the fourth node was asked only when a silent one's whole timeout (3 s) ran out.
    // Now once they are slow, about a second in.
    let after = asked.lock().unwrap().expect("asked") - t;
    assert!(
        after < dht::rpc::QUERY_TIMEOUT - Duration::from_millis(1000),
        "{after:?}"
    );
    stop.cancel();
    drop(silent);
}
