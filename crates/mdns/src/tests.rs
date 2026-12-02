//! The responder and browser end to end, on 127.0.0.1 only (`Transport::Unicast`): a query
//! finds the service with its records, a browser finds it and sees it go, a moved address and a
//! taken name.

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use super::*;
use crate::message::{Data, Message, Name, Question, TYPE_PTR};

const TY: &str = "_ddm._tcp.local.";

fn free_udp() -> SocketAddr {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

fn service(instance: &str, host: &str) -> Service {
    Service {
        ty: TY.into(),
        instance: instance.into(),
        host: host.into(),
        port: 8463,
        txt: vec![
            ("ca".into(), "ab".repeat(32)),
            ("id".into(), host.into()),
            ("v".into(), "2.1.0".into()),
            ("name".into(), instance.into()),
        ],
        addrs: Vec::new(),
    }
}

fn start(bind: SocketAddr, peers: Vec<SocketAddr>) -> Mdns {
    Mdns::start(
        &tokio::runtime::Handle::current(),
        Transport::Unicast { bind, peers },
    )
    .unwrap()
}

/// Waits (5 s at most) until `ok` says so.
async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < end, "{what}: not in time");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// An mDNS query (as a phone's sends it) to DDM on 127.0.0.1 finds `_ddm._tcp` with its port,
/// TXT records and address; nothing is answered before its name was probed for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_query_on_loopback_finds_the_service() {
    let a = start("127.0.0.1:0".parse().unwrap(), Vec::new());
    a.set_addresses(vec!["127.0.0.1".parse().unwrap()]);
    a.advertise(Some(service("LIVING-ROOM-PC", "ddm-0123abcd")));
    let to = a.local_addr().unwrap();
    let phone = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let query = Message::query(vec![Question {
        name: Name::parse(TY),
        qtype: TYPE_PTR,
        unicast: false,
    }])
    .to_bytes();
    let mut buf = vec![0u8; 9000];
    let end = Instant::now() + Duration::from_secs(5);
    let answer = loop {
        assert!(Instant::now() < end, "no answer");
        phone.send_to(&query, to).await.unwrap();
        if let Ok(Ok((n, _))) =
            tokio::time::timeout(Duration::from_millis(200), phone.recv_from(&mut buf)).await
        {
            break Message::parse(&buf[..n]).unwrap();
        }
    };
    assert!(answer.response);
    let instance = Name::parse("LIVING-ROOM-PC._ddm._tcp.local");
    assert_eq!(answer.answers[0].data, Data::Ptr(instance.clone()));
    let mut port = None;
    let mut txt = Vec::new();
    let mut addr = None;
    for r in answer.records() {
        match &r.data {
            Data::Srv {
                port: p, target, ..
            } => {
                port = Some(*p);
                assert_eq!(*target, Name::parse("ddm-0123abcd.local"));
            }
            Data::Txt(t) => txt = message::txt_pairs(t),
            Data::A(v) => addr = Some(IpAddr::V4(*v)),
            _ => {}
        }
    }
    assert_eq!(port, Some(8463));
    assert_eq!(addr, Some("127.0.0.1".parse().unwrap()));
    let get = |k: &str| txt.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    assert_eq!(get("ca"), Some("ab".repeat(32)));
    assert_eq!(get("id"), Some("ddm-0123abcd".into()));
    assert_eq!(get("v"), Some("2.1.0".into()));
    assert_eq!(get("name"), Some("LIVING-ROOM-PC".into()));
    a.stop();
}

/// A browser finds the service with its records, its address moving is followed, and it goes
/// away when the service says goodbye.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_browser_finds_it_follows_it_and_sees_it_go() {
    let (ua, ub) = (free_udp(), free_udp());
    let a = start(ua, vec![ub]);
    let b = start(ub, vec![ua]);
    b.browse(TY);
    a.set_addresses(vec!["127.0.0.1".parse().unwrap()]);
    a.advertise(Some(service("WORK-PC", "ddm-a")));
    until("found", || b.found(TY).len() == 1).await;
    let f = &b.found(TY)[0];
    assert_eq!((f.instance.as_str(), f.port), ("WORK-PC", 8463));
    assert_eq!(f.get("id"), Some("ddm-a"));
    assert_eq!(f.addrs, vec!["127.0.0.1".parse::<IpAddr>().unwrap()]);
    // The address changed (DHCP, another network): the old one is said goodbye to.
    a.set_addresses(vec!["127.0.0.2".parse().unwrap()]);
    until("moved", || {
        b.found(TY)
            .first()
            .is_some_and(|f| f.addrs == vec!["127.0.0.2".parse::<IpAddr>().unwrap()])
    })
    .await;
    // Its TXT changed (a new version): announced again.
    let mut newer = service("WORK-PC", "ddm-a");
    newer.txt[2].1 = "2.2.0".into();
    a.advertise(Some(newer));
    until("its TXT", || {
        b.found(TY)
            .first()
            .is_some_and(|f| f.get("v") == Some("2.2.0"))
    })
    .await;
    // Off: a goodbye, gone at once (not two minutes later).
    a.stop();
    until("gone", || b.found(TY).is_empty()).await;
    b.stop();
}

/// Two computers with the same name: the one whose host sorts last takes "(2)", and both are
/// found.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_taken_name_is_renamed() {
    let (ua, ub, uc) = (free_udp(), free_udp(), free_udp());
    let a = start(ua, vec![ub, uc]);
    let b = start(ub, vec![ua, uc]);
    let c = start(uc, vec![ua, ub]);
    c.browse(TY);
    for (m, host) in [(&a, "ddm-a"), (&b, "ddm-b")] {
        m.set_addresses(vec!["127.0.0.1".parse().unwrap()]);
        m.advertise(Some(service("PC", host)));
    }
    until("both found", || c.found(TY).len() == 2).await;
    let names: Vec<String> = c.found(TY).into_iter().map(|f| f.instance).collect();
    assert_eq!(names, vec!["PC".to_owned(), "PC (2)".to_owned()]);
    assert_eq!(a.instance().as_deref(), Some("PC"));
    assert_eq!(b.instance().as_deref(), Some("PC (2)"));
    // Asked again under its first name, it keeps the one it took.
    b.advertise(Some(service("PC", "ddm-b")));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(b.instance().as_deref(), Some("PC (2)"));
    for m in [a, b, c] {
        m.stop();
    }
}
