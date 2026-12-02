//! The remote control says where it is (mDNS, `_ddm._tcp`) on 127.0.0.1 only: a query finds it
//! with the records DDM's phone app matches it by, a new identity is said again, other DDMs are
//! heard, and a goodbye is said when it stops.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use mdm_mdns::Transport;
use mdm_mdns::message::{Data, Message, Name, Question, TYPE_PTR};
use mdm_remote::advert::SERVICE;

mod common;
use common::start;

fn free_udp() -> SocketAddr {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

fn on_loopback(peers: Vec<SocketAddr>) -> Transport {
    Transport::Unicast {
        bind: "127.0.0.1:0".parse().unwrap(),
        peers,
    }
}

/// Asks `to` for `_ddm._tcp` as a phone's query would, until it answers (5 s at most): its TXT
/// pairs, SRV port and address.
async fn ask(to: SocketAddr) -> (Vec<(String, String)>, u16, Vec<std::net::IpAddr>) {
    let s = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let q = Message::query(vec![Question {
        name: Name::parse(SERVICE),
        qtype: TYPE_PTR,
        unicast: false,
    }])
    .to_bytes();
    let mut buf = vec![0u8; 9000];
    let end = Instant::now() + Duration::from_secs(5);
    let m = loop {
        assert!(Instant::now() < end, "no answer");
        s.send_to(&q, to).await.unwrap();
        if let Ok(Ok((n, _))) =
            tokio::time::timeout(Duration::from_millis(200), s.recv_from(&mut buf)).await
        {
            break Message::parse(&buf[..n]).unwrap();
        }
    };
    let (mut txt, mut port, mut addrs) = (Vec::new(), 0, Vec::new());
    for r in m.records() {
        match &r.data {
            Data::Txt(t) => txt = mdm_mdns::message::txt_pairs(t),
            Data::Srv { port: p, .. } => port = *p,
            Data::A(v) => addrs.push((*v).into()),
            _ => {}
        }
    }
    (txt, port, addrs)
}

fn get(txt: &[(String, String)], k: &str) -> String {
    txt.iter()
        .find(|(x, _)| x == k)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

#[test]
fn its_records_are_found_and_said_again_when_they_change() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, _seen, _dir) = start(&rt);
    remote.set_mdns(on_loopback(Vec::new()));
    let at = remote.mdns_addr().expect("mDNS on 127.0.0.1");
    let port: u16 = base
        .trim_end_matches('/')
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let pin = mdm_remote::authority_pin(&remote.authority().unwrap());
    rt.block_on(async {
        let (txt, p, addrs) = ask(at).await;
        assert_eq!(p, port, "the listener's port");
        assert_eq!(
            addrs,
            vec!["127.0.0.1".parse::<std::net::IpAddr>().unwrap()]
        );
        assert_eq!(get(&txt, "ca"), pin, "the pairing QR code's pin");
        assert_eq!(
            get(&txt, "id"),
            pin[..32],
            "no identity yet: the pin's first half"
        );
        assert_eq!(get(&txt, "v"), env!("CARGO_PKG_VERSION"));
        assert_eq!(
            (get(&txt, "api"), get(&txt, "lan")),
            ("1".into(), "0".into())
        );
        assert!(!get(&txt, "name").is_empty());
        // LAN Boost names it: said again.
        remote.set_identity(&"ab".repeat(16), "TEST-PC");
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let (txt, _, _) = ask(at).await;
            if get(&txt, "id") == "ab".repeat(16) {
                assert_eq!(get(&txt, "name"), "TEST-PC");
                break;
            }
            assert!(Instant::now() < end, "not said again");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(remote.id().as_deref(), Some("ab".repeat(16).as_str()));
    });
    remote.stop();
    assert!(remote.mdns_addr().is_none(), "off: nothing said");
}

/// A pairing's answer names this DDM as its records do (`computer`).
#[test]
fn a_pairing_names_the_computer() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (remote, base, _seen, _dir) = start(&rt);
    remote.set_identity(&"cd".repeat(16), "TEST-PC");
    rt.block_on(async {
        let c = common::client();
        let code = remote.start_pairing();
        tokio::time::sleep(mdm_remote::pairing::PACE).await;
        let r = c
            .post(format!("{base}api/pair"))
            .json(&serde_json::json!({ "code": code, "name": "Phone" }))
            .send()
            .await
            .unwrap();
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["computer"], "cd".repeat(16));
        assert!(
            body["id"].as_str().is_some_and(|i| i.len() == 8),
            "the device's own id"
        );
    });
}

/// Another DDM is heard (looking), and a goodbye takes it away when it stops.
#[test]
fn other_ddms_are_heard_and_their_goodbye_too() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (a, _, _sa, _da) = start(&rt);
    let (b, _, _sb, _db) = start(&rt);
    let (ua, ub) = (free_udp(), free_udp());
    a.set_identity(&"aa".repeat(16), "WORK-PC");
    b.set_identity(&"bb".repeat(16), "LIVING-ROOM-PC");
    a.set_mdns(Transport::Unicast {
        bind: ua,
        peers: vec![ub],
    });
    b.set_mdns(Transport::Unicast {
        bind: ub,
        peers: vec![ua],
    });
    b.set_looking(true);
    let end = Instant::now() + Duration::from_secs(5);
    let found = loop {
        let n = b.nearby();
        if let Some(f) = n.into_iter().find(|n| n.id == "aa".repeat(16)) {
            break f;
        }
        assert!(Instant::now() < end, "B never heard A");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(found.name, "WORK-PC");
    assert_eq!(found.ca, mdm_remote::authority_pin(&a.authority().unwrap()));
    assert!(found.api && !found.lan);
    let a_port = match a.status() {
        mdm_remote::Status::Listening(l) => l[0].port(),
        s => panic!("{s:?}"),
    };
    assert_eq!(
        found.addrs,
        vec![SocketAddr::from(([127, 0, 0, 1], a_port))]
    );
    assert!(
        b.nearby().iter().all(|n| n.id != "bb".repeat(16)),
        "not itself"
    );
    a.stop();
    let end = Instant::now() + Duration::from_secs(5);
    while b.nearby().iter().any(|n| n.id == "aa".repeat(16)) {
        assert!(Instant::now() < end, "A's goodbye wasn't heard");
        std::thread::sleep(Duration::from_millis(50));
    }
}
