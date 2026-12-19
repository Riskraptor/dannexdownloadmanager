//! Peers that lie or misbehave, played by a TCP listener on loopback: the metadata exchange
//! refuses another torrent's handshake, a peer without the extension protocol, a size over the
//! limit, metadata that isn't the torrent's (its whole checked against the hash), a message
//! longer than any it should send, a peer that goes silent; and takes a truthful one.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use mdm_engine::Route;
use mdm_search::bencode::{self, Out, Value};
use mdm_search::fetch;
use mdm_search::wire::{self, Want, WireError};
use mdm_search::{Budget, Counters, Id};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lie {
    Truthful,
    OtherTorrent,
    NoExtensions,
    TooBig,
    WrongMetadata,
    HugeMessage,
    Silent,
}

fn info_dict() -> Vec<u8> {
    Out::dict([
        ("length", Out::Int(1234)),
        ("name", Out::bytes("Elephants Dream (test copy).ogv")),
        ("piece length", Out::Int(16384)),
        ("pieces", Out::Bytes(vec![1u8; 20])),
    ])
    .encode()
}

fn ext_message(ext: u8, payload: &[u8]) -> Vec<u8> {
    let mut m = ((payload.len() + 2) as u32).to_be_bytes().to_vec();
    m.push(20);
    m.push(ext);
    m.extend(payload);
    m
}

/// A peer that serves `info` as `lie` says; returns its address.
async fn peer(lie: Lie, info: Vec<u8>, hash: Id) -> SocketAddr {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        let Ok((mut s, _)) = l.accept().await else {
            return;
        };
        let mut hs = [0u8; 68];
        if s.read_exact(&mut hs).await.is_err() {
            return;
        }
        if lie == Lie::Silent {
            // The clock stops only now, the connection made: stopped from the start, it ran past
            // the connect's time limit while macOS was still making it (Err(Connect)).
            tokio::time::pause();
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            return;
        }
        let mut mine = hs;
        if lie == Lie::OtherTorrent {
            mine[28..48].copy_from_slice(&[9u8; 20]);
        } else {
            mine[28..48].copy_from_slice(&hash.0);
        }
        if lie == Lie::NoExtensions {
            mine[25] = 0;
        }
        let _ = s.write_all(&mine).await;
        let size = if lie == Lie::TooBig {
            64 << 20
        } else {
            info.len() as i64
        };
        let theirs = Out::dict([
            ("m", Out::dict([("ut_metadata", Out::Int(7))])),
            ("metadata_size", Out::Int(size)),
        ])
        .encode();
        // A bitfield first, as real peers send, then the extension handshake.
        let _ = s.write_all(&[0, 0, 0, 2, 5, 0xff]).await;
        let _ = s.write_all(&ext_message(0, &theirs)).await;
        if lie == Lie::HugeMessage {
            let _ = s.write_all(&(100u32 << 20).to_be_bytes()).await;
            // Kept open: the length alone must be refused, not a closed connection.
            let mut sink = vec![0u8; 4096];
            while s.read(&mut sink).await.is_ok_and(|n| n > 0) {}
            return;
        }
        // Their requests: answered with the dictionary (or a forged one, the same size).
        let mut our_id = 0u8;
        loop {
            let mut len = [0u8; 4];
            if s.read_exact(&mut len).await.is_err() {
                return;
            }
            let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
            if s.read_exact(&mut body).await.is_err() {
                return;
            }
            if body.first() != Some(&20) {
                continue;
            }
            if body[1] == 0 {
                let v = bencode::decode(&body[2..]).unwrap();
                our_id = v
                    .get(b"m")
                    .and_then(|m| m.get(b"ut_metadata"))
                    .and_then(Value::int)
                    .unwrap() as u8;
                continue;
            }
            assert_eq!(body[1], 7, "requests come to the id we gave");
            let data = if lie == Lie::WrongMetadata {
                let mut forged = info.clone();
                let at = forged.windows(8).position(|w| w == b"Elephant").unwrap();
                forged[at..at + 8].copy_from_slice(b"Imposter");
                forged
            } else {
                info.clone()
            };
            let head = Out::dict([
                ("msg_type", Out::Int(1)),
                ("piece", Out::Int(0)),
                ("total_size", Out::Int(data.len() as i64)),
            ])
            .encode();
            let _ = s
                .write_all(&ext_message(our_id, &[head, data].concat()))
                .await;
        }
    });
    addr
}

async fn ask(lie: Lie, want: Want) -> Result<wire::Got, WireError> {
    let info = info_dict();
    let hash = Id(Sha1::digest(&info).into());
    let at = peer(lie, info, hash).await;
    let budget = Arc::new(Budget::new(0));
    let counters = Arc::new(Counters::default());
    wire::fetch(&Route::Any, at, hash, want, &budget, &counters).await
}

#[tokio::test]
async fn a_truthful_peer_gives_checked_metadata() {
    for want in [Want::Whole, Want::Names] {
        let got = ask(Lie::Truthful, want).await.unwrap();
        assert!(got.verified, "a single piece is the whole: checked");
        assert_eq!(got.torrent.name, "Elephants Dream (test copy).ogv");
        assert_eq!(got.torrent.size, 1234);
    }
}

#[tokio::test]
async fn lying_peers_are_refused() {
    assert!(matches!(
        ask(Lie::OtherTorrent, Want::Whole).await,
        Err(WireError::Handshake)
    ));
    assert!(matches!(
        ask(Lie::NoExtensions, Want::Whole).await,
        Err(WireError::Handshake)
    ));
    assert!(matches!(
        ask(Lie::TooBig, Want::Whole).await,
        Err(WireError::NoMetadata)
    ));
    assert!(matches!(
        ask(Lie::WrongMetadata, Want::Whole).await,
        Err(WireError::Bad)
    ));
    assert!(
        matches!(
            ask(Lie::WrongMetadata, Want::Names).await,
            Err(WireError::Bad)
        ),
        "a single piece is checked whole"
    );
    assert!(matches!(
        ask(Lie::HugeMessage, Want::Whole).await,
        Err(WireError::Bad)
    ));
}

/// Three peers that all have it, asked together: they connect together, one sends it.
#[tokio::test]
async fn peers_asked_together_send_the_metadata_once() {
    let info = info_dict();
    let hash = Id(Sha1::digest(&info).into());
    let mut peers = Vec::new();
    for _ in 0..3 {
        match peer(Lie::Truthful, info.clone(), hash).await {
            SocketAddr::V4(a) => peers.push(a),
            SocketAddr::V6(_) => unreachable!("loopback IPv4"),
        }
    }
    let budget = Arc::new(Budget::new(0));
    let counters = Arc::new(Counters::default());
    let got = fetch::from_peers(&Route::Any, &peers, hash, Want::Whole, &budget, &counters)
        .await
        .unwrap();
    assert!(got.verified);
    let s = counters.snapshot();
    assert_eq!(
        s.metadata_bytes,
        info.len() as u64,
        "one peer sent it: {s:?}"
    );
    // A peer that fails gives its turn to the next: a liar first, then the truth.
    let liar = match peer(Lie::WrongMetadata, info.clone(), hash).await {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!(),
    };
    let honest = match peer(Lie::Truthful, info.clone(), hash).await {
        SocketAddr::V4(a) => a,
        SocketAddr::V6(_) => unreachable!(),
    };
    let peers = [liar, honest];
    let got = fetch::from_peers(&Route::Any, &peers, hash, Want::Whole, &budget, &counters)
        .await
        .expect("the honest peer's");
    assert_eq!(got.torrent.name, "Elephants Dream (test copy).ogv");
}

// One thread: the peer stops the clock for the whole test once the connection is made.
#[tokio::test(flavor = "current_thread")]
async fn a_silent_peer_runs_out_of_time() {
    let r = ask(Lie::Silent, Want::Whole).await;
    assert!(matches!(r, Err(WireError::Timeout)), "{r:?}");
}

#[tokio::test]
async fn no_peer_there() {
    let gone = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = gone.local_addr().unwrap();
    drop(gone);
    let budget = Arc::new(Budget::new(0));
    let counters = Arc::new(Counters::default());
    let r = wire::fetch(
        &Route::Any,
        at,
        Id::random(),
        Want::Whole,
        &budget,
        &counters,
    )
    .await;
    assert!(matches!(r, Err(WireError::Connect)), "{r:?}");
    assert_eq!(counters.snapshot().peers_tried, 1);
}
