//! The DHT's messages (KRPC, BEP 5): the queries the crawler sends (read-only, BEP 43, unless it
//! answers too) and the answers it reads: nodes, peers, a node's sample of the torrents it tracks
//! (BEP 51), a swarm's size (BEP 33), and the address the node saw us at (BEP 42). And, while it
//! answers as any BitTorrent client's node does, the queries other nodes send it and its answers.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use crate::bencode::{self, Out, Value};
use crate::id::Id;

/// A query to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    Ping,
    FindNode(Id),
    /// Peers of a torrent; `scrape`: with BEP 33's estimate of its seeds and peers.
    GetPeers {
        info_hash: Id,
        scrape: bool,
    },
    /// A sample of the torrents the node tracks (BEP 51), and nodes near `target`.
    SampleInfohashes(Id),
}

impl Query {
    pub fn method(&self) -> &'static str {
        match self {
            Query::Ping => "ping",
            Query::FindNode(_) => "find_node",
            Query::GetPeers { .. } => "get_peers",
            Query::SampleInfohashes(_) => "sample_infohashes",
        }
    }
}

/// A query's bytes. `read_only` (BEP 43, `ro`): a node that answers no queries says so, and
/// nodes don't put it in their routing tables nor send it traffic.
pub fn encode_query(tid: [u8; 2], me: &Id, q: &Query, read_only: bool) -> Vec<u8> {
    let mut args = vec![("id", Out::bytes(me.0))];
    match q {
        Query::Ping => {}
        Query::FindNode(t) | Query::SampleInfohashes(t) => args.push(("target", Out::bytes(t.0))),
        Query::GetPeers { info_hash, scrape } => {
            args.push(("info_hash", Out::bytes(info_hash.0)));
            if *scrape {
                args.push(("scrape", Out::Int(1)));
            }
        }
    }
    let args = Out::Dict(
        args.into_iter()
            .map(|(k, v)| (k.as_bytes().to_vec(), v))
            .collect(),
    );
    let mut msg = vec![
        ("a", args),
        ("q", Out::bytes(q.method())),
        ("t", Out::bytes(tid)),
        ("y", Out::bytes("q")),
    ];
    if read_only {
        msg.push(("ro", Out::Int(1)));
    }
    dict_of(msg).encode()
}

fn dict_of(pairs: Vec<(&str, Out)>) -> Out {
    Out::Dict(
        pairs
            .into_iter()
            .map(|(k, v)| (k.as_bytes().to_vec(), v))
            .collect(),
    )
}

/// Another node's query, as a node that answers reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub tid: Vec<u8>,
    /// The asking node's id.
    pub id: Id,
    pub ask: Ask,
    /// It says it answers no queries (BEP 43): not a node to keep.
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Ping,
    FindNode(Id),
    /// Someone wants this torrent's peers.
    GetPeers(Id),
    /// Someone has (or downloads) this torrent and listens on `port` (or on the port the query
    /// came from, `implied_port`); `token` is the one our `get_peers` answer gave it.
    AnnouncePeer {
        info_hash: Id,
        port: u16,
        implied_port: bool,
        token: Vec<u8>,
    },
    SampleInfohashes(Id),
    /// A method this node doesn't know (answered with error 204).
    Unknown,
}

/// What an answer to another node's query carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub nodes: Vec<Node>,
    /// `get_peers`: the token for a later `announce_peer`, and the peers known.
    pub token: Option<Vec<u8>>,
    pub values: Vec<SocketAddrV4>,
    /// `sample_infohashes` (BEP 51): a few of the torrents known, how many in all, the seconds
    /// before asking again.
    pub samples: Option<(Vec<Id>, u64, u64)>,
}

/// An answer's bytes, with the address the query came from (BEP 42's `ip`).
pub fn encode_reply(tid: &[u8], me: &Id, a: &Answer, to: &SocketAddrV4) -> Vec<u8> {
    let mut r = vec![("id", Out::bytes(me.0))];
    if !a.nodes.is_empty() {
        let mut compact = Vec::with_capacity(a.nodes.len() * 26);
        for n in &a.nodes {
            compact.extend(n.id.0);
            compact.extend(compact_v4_bytes(&n.addr));
        }
        r.push(("nodes", Out::Bytes(compact)));
    }
    if let Some(t) = &a.token {
        r.push(("token", Out::bytes(t)));
    }
    if !a.values.is_empty() {
        let values = a
            .values
            .iter()
            .map(|v| Out::Bytes(compact_v4_bytes(v).to_vec()))
            .collect();
        r.push(("values", Out::List(values)));
    }
    if let Some((samples, num, interval)) = &a.samples {
        r.push(("interval", Out::Int(*interval as i64)));
        r.push(("num", Out::Int(*num as i64)));
        let bytes = samples.iter().flat_map(|h| h.0).collect();
        r.push(("samples", Out::Bytes(bytes)));
    }
    Out::dict([
        ("ip", Out::bytes(compact_v4_bytes(to))),
        ("r", dict_of(r)),
        ("t", Out::bytes(tid)),
        ("y", Out::bytes("r")),
    ])
    .encode()
}

/// An error answer's bytes (BEP 5: 201 generic, 203 protocol, 204 method unknown).
pub fn encode_error(tid: &[u8], code: i64, why: &str) -> Vec<u8> {
    Out::dict([
        ("e", Out::List(vec![Out::Int(code), Out::bytes(why)])),
        ("t", Out::bytes(tid)),
        ("y", Out::bytes("e")),
    ])
    .encode()
}

/// BEP 5's error for a bad query (a wrong token).
pub const PROTOCOL_ERROR: i64 = 203;

fn asked_of(msg: &Value, tid: Vec<u8>) -> Option<Asked> {
    let a = msg.get(b"a")?;
    let id = Id::from_slice(a.get(b"id").and_then(Value::bytes)?)?;
    let id20 = |k: &[u8]| a.get(k).and_then(Value::bytes).and_then(Id::from_slice);
    let ask = match msg.get(b"q").and_then(Value::bytes)? {
        b"ping" => Ask::Ping,
        b"find_node" => Ask::FindNode(id20(b"target")?),
        b"get_peers" => Ask::GetPeers(id20(b"info_hash")?),
        b"announce_peer" => Ask::AnnouncePeer {
            info_hash: id20(b"info_hash")?,
            port: a
                .get(b"port")
                .and_then(Value::int)
                .and_then(|p| u16::try_from(p).ok())
                .unwrap_or(0),
            implied_port: a.get(b"implied_port").and_then(Value::int) == Some(1),
            token: a.get(b"token").and_then(Value::bytes)?.to_vec(),
        },
        b"sample_infohashes" => Ask::SampleInfohashes(id20(b"target")?),
        _ => Ask::Unknown,
    };
    Some(Asked {
        tid,
        id,
        ask,
        read_only: msg.get(b"ro").and_then(Value::int) == Some(1),
    })
}

/// A node: its id and where it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node {
    pub id: Id,
    pub addr: SocketAddrV4,
}

/// What an answer may carry (each field only when the node sent it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub id: Id,
    pub nodes: Vec<Node>,
    pub peers: Vec<SocketAddrV4>,
    /// BEP 51: info hashes the node tracks, at most a few dozen.
    pub samples: Vec<Id>,
    /// BEP 51: how many it tracks in all.
    pub num: Option<u64>,
    /// BEP 51: seconds before it should be asked for samples again.
    pub interval: Option<u64>,
    /// BEP 33: Bloom filters of the seeds' and the peers' addresses it knows.
    pub seeds_bloom: Option<Box<[u8; 256]>>,
    pub peers_bloom: Option<Box<[u8; 256]>>,
    /// BEP 42: the address the node saw the query come from.
    pub seen_as: Option<SocketAddrV4>,
}

/// A message received.
#[derive(Debug, PartialEq, Eq)]
pub enum Incoming {
    Reply {
        tid: Vec<u8>,
        reply: Reply,
    },
    Error {
        tid: Vec<u8>,
        code: i64,
    },
    /// Another node's query (a read-only node answers none, BEP 43).
    Query(Asked),
}

/// BEP 51's error for a node that doesn't know `sample_infohashes` (also BEP 5's "method
/// unknown").
pub const METHOD_UNKNOWN: i64 = 204;

/// Whether an address can be a node or a peer on the internet: not this computer, the local
/// network, a multicast group or nothing. `local`: tests on this computer allow loopback and
/// private addresses.
pub fn routable(a: &SocketAddrV4, local: bool) -> bool {
    let ip = a.ip();
    if a.port() == 0 || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
        return false;
    }
    local
        || !(ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_documentation()
            || ip.octets()[0] == 0
            || ip.octets()[0] >= 240
            // 100.64/10, carrier-grade NAT.
            || (ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64))
}

pub fn decode(bytes: &[u8], local: bool) -> Option<Incoming> {
    let msg = bencode::decode(bytes).ok()?;
    let tid = msg.get(b"t").and_then(Value::bytes)?.to_vec();
    match msg.get(b"y").and_then(Value::bytes)? {
        b"r" => {
            let r = msg.get(b"r")?;
            let id = Id::from_slice(r.get(b"id").and_then(Value::bytes)?)?;
            let mut reply = Reply {
                id,
                ..Reply::default()
            };
            if let Some(n) = r.get(b"nodes").and_then(Value::bytes) {
                reply.nodes = n
                    .as_chunks::<26>()
                    .0
                    .iter()
                    .filter_map(|c| {
                        let node = Node {
                            id: Id::from_slice(&c[..20])?,
                            addr: compact_v4(&c[20..])?,
                        };
                        routable(&node.addr, local).then_some(node)
                    })
                    .collect();
            }
            if let Some(vals) = r.get(b"values").and_then(Value::list) {
                reply.peers = vals
                    .iter()
                    .filter_map(|v| compact_v4(v.bytes()?))
                    .filter(|a| routable(a, local))
                    .collect();
            }
            if let Some(s) = r.get(b"samples").and_then(Value::bytes) {
                reply.samples = s.as_chunks::<20>().0.iter().map(|c| Id(*c)).collect();
            }
            reply.num = r.get(b"num").and_then(Value::int).map(|n| n.max(0) as u64);
            reply.interval = r
                .get(b"interval")
                .and_then(Value::int)
                .map(|n| n.max(0) as u64);
            let bloom = |k: &[u8]| {
                r.get(k)
                    .and_then(Value::bytes)
                    .and_then(|b| <[u8; 256]>::try_from(b).ok())
                    .map(Box::new)
            };
            reply.seeds_bloom = bloom(b"BFsd");
            reply.peers_bloom = bloom(b"BFpe");
            reply.seen_as = msg.get(b"ip").and_then(Value::bytes).and_then(compact_v4);
            Some(Incoming::Reply { tid, reply })
        }
        b"e" => {
            let code = msg
                .get(b"e")
                .and_then(Value::list)
                .and_then(|l| l.first())
                .and_then(Value::int)
                .unwrap_or(0);
            Some(Incoming::Error { tid, code })
        }
        b"q" => asked_of(&msg, tid).map(Incoming::Query),
        _ => None,
    }
}

/// A 6-byte compact IPv4 address and port.
pub fn compact_v4(b: &[u8]) -> Option<SocketAddrV4> {
    let b: [u8; 6] = b.try_into().ok()?;
    Some(SocketAddrV4::new(
        Ipv4Addr::new(b[0], b[1], b[2], b[3]),
        u16::from_be_bytes([b[4], b[5]]),
    ))
}

pub fn compact_v4_bytes(a: &SocketAddrV4) -> [u8; 6] {
    let o = a.ip().octets();
    let p = a.port().to_be_bytes();
    [o[0], o[1], o[2], o[3], p[0], p[1]]
}

/// A Bloom filter's estimate of how many addresses went into it (BEP 33): 256 bytes, two bits
/// per address.
pub fn bloom_count(bloom: &[u8; 256]) -> u32 {
    let m = 2048.0_f64;
    let zeros = bloom.iter().map(|b| b.count_zeros()).sum::<u32>() as f64;
    if zeros == 0.0 {
        // Full: more than it can tell; its most.
        return 6000;
    }
    let n = (zeros / m).ln() / (2.0 * (1.0 - 1.0 / m).ln());
    n.round().max(0.0) as u32
}

pub fn v4(a: SocketAddr) -> Option<SocketAddrV4> {
    match a {
        SocketAddr::V4(a) => Some(a),
        SocketAddr::V6(a) => a
            .ip()
            .to_ipv4_mapped()
            .map(|ip| SocketAddrV4::new(ip, a.port())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node_bytes(id: u8, addr: [u8; 6]) -> Vec<u8> {
        [vec![id; 20], addr.to_vec()].concat()
    }

    #[test]
    fn a_query_is_read_only_and_sorted() {
        let q = encode_query(
            *b"xy",
            &Id([1; 20]),
            &Query::GetPeers {
                info_hash: Id([2; 20]),
                scrape: true,
            },
            true,
        );
        let v = bencode::decode(&q).unwrap();
        assert_eq!(v.get(b"ro").and_then(Value::int), Some(1));
        assert_eq!(v.get(b"q").and_then(Value::bytes), Some(&b"get_peers"[..]));
        let a = v.get(b"a").unwrap();
        assert_eq!(a.get(b"scrape").and_then(Value::int), Some(1));
        assert_eq!(
            a.get(b"info_hash").and_then(Value::bytes),
            Some(&[2u8; 20][..])
        );
        assert!(q.starts_with(b"d1:ad2:id20:"));
        // A node that answers says nothing of the kind.
        let q = encode_query(*b"xy", &Id([1; 20]), &Query::Ping, false);
        assert_eq!(bencode::decode(&q).unwrap().get(b"ro"), None);
    }

    #[test]
    fn queries_are_read_and_answered() {
        let q = encode_query(*b"zz", &Id([1; 20]), &Query::FindNode(Id([7; 20])), false);
        let Some(Incoming::Query(asked)) = decode(&q, false) else {
            panic!("a query")
        };
        assert_eq!(asked.ask, Ask::FindNode(Id([7; 20])));
        assert_eq!((asked.id, asked.read_only), (Id([1; 20]), false));
        let announce = Out::dict([
            (
                "a",
                Out::dict([
                    ("id", Out::bytes([3u8; 20])),
                    ("implied_port", Out::Int(1)),
                    ("info_hash", Out::bytes([4u8; 20])),
                    ("port", Out::Int(6881)),
                    ("token", Out::bytes("tok")),
                ]),
            ),
            ("q", Out::bytes("announce_peer")),
            ("t", Out::bytes("aa")),
            ("y", Out::bytes("q")),
        ])
        .encode();
        let Some(Incoming::Query(a)) = decode(&announce, false) else {
            panic!("an announce")
        };
        assert_eq!(
            a.ask,
            Ask::AnnouncePeer {
                info_hash: Id([4; 20]),
                port: 6881,
                implied_port: true,
                token: b"tok".to_vec()
            }
        );
        // The answer reads back as the reply it is.
        let to: SocketAddrV4 = "1.2.3.4:5".parse().unwrap();
        let answer = Answer {
            nodes: vec![Node {
                id: Id([9; 20]),
                addr: "8.8.8.8:6881".parse().unwrap(),
            }],
            token: Some(b"tk".to_vec()),
            values: vec!["9.9.9.9:1000".parse().unwrap()],
            samples: Some((vec![Id([5; 20])], 1, 21600)),
        };
        let bytes = encode_reply(b"aa", &Id([2; 20]), &answer, &to);
        let Some(Incoming::Reply { tid, reply }) = decode(&bytes, false) else {
            panic!("a reply")
        };
        assert_eq!(tid, b"aa");
        assert_eq!(reply.nodes, answer.nodes);
        assert_eq!(reply.peers, answer.values);
        assert_eq!(reply.samples, vec![Id([5; 20])]);
        assert_eq!(reply.seen_as, Some(to));
        let e = encode_error(b"aa", PROTOCOL_ERROR, "bad token");
        assert_eq!(
            decode(&e, false),
            Some(Incoming::Error {
                tid: b"aa".to_vec(),
                code: PROTOCOL_ERROR
            })
        );
    }

    #[test]
    fn a_sample_reply_is_read_whole() {
        let mut nodes = node_bytes(9, [8, 8, 8, 8, 0x1a, 0xe1]);
        nodes.extend(node_bytes(7, [192, 168, 1, 2, 0, 80]));
        nodes.extend([1, 2, 3]); // a cut node, left out
        let reply = Out::dict([
            (
                "r",
                Out::dict([
                    ("id", Out::bytes([5u8; 20])),
                    ("interval", Out::Int(21600)),
                    ("nodes", Out::Bytes(nodes)),
                    ("num", Out::Int(312)),
                    ("samples", Out::Bytes([[3u8; 20], [4u8; 20]].concat())),
                    ("BFsd", Out::Bytes(vec![0u8; 256])),
                ]),
            ),
            ("ip", Out::bytes([1, 2, 3, 4, 0, 99])),
            ("t", Out::bytes("ab")),
            ("y", Out::bytes("r")),
        ])
        .encode();
        let Some(Incoming::Reply { tid, reply }) = decode(&reply, false) else {
            panic!("a reply")
        };
        assert_eq!(tid, b"ab");
        assert_eq!(reply.id, Id([5; 20]));
        assert_eq!(reply.nodes.len(), 1, "the private address is left out");
        assert_eq!(reply.nodes[0].addr, "8.8.8.8:6881".parse().unwrap());
        assert_eq!(reply.samples, vec![Id([3; 20]), Id([4; 20])]);
        assert_eq!((reply.num, reply.interval), (Some(312), Some(21600)));
        assert_eq!(reply.seen_as, Some("1.2.3.4:99".parse().unwrap()));
        assert_eq!(reply.seeds_bloom.as_deref().map(bloom_count), Some(0));
    }

    #[test]
    fn errors_and_queries_are_told_apart() {
        let e = b"d1:eli204e14:Method Unknowne1:t2:aa1:y1:ee";
        assert_eq!(
            decode(e, false),
            Some(Incoming::Error {
                tid: b"aa".to_vec(),
                code: METHOD_UNKNOWN
            })
        );
        let q = encode_query(*b"zz", &Id([1; 20]), &Query::Ping, true);
        assert!(matches!(
            decode(&q, false),
            Some(Incoming::Query(Asked {
                ask: Ask::Ping,
                read_only: true,
                ..
            }))
        ));
        assert_eq!(decode(b"junk", false), None);
    }

    #[test]
    fn bloom_counts_estimate_the_swarm() {
        // BEP 33's own example: 1000 addresses... approximated by setting bits as it would.
        let mut bloom = [0u8; 256];
        let mut set = 0;
        for i in 0..2048usize {
            // Every other bit set: half the filter full.
            if i % 2 == 0 {
                bloom[i / 8] |= 1 << (i % 8);
                set += 1;
            }
        }
        assert_eq!(set, 1024);
        let n = bloom_count(&bloom);
        // -ln(0.5) / (2 * 1/2048) ≈ 710.
        assert!((700..=720).contains(&n), "{n}");
        assert_eq!(bloom_count(&[0xff; 256]), 6000);
    }

    #[test]
    fn addresses_on_the_internet_only() {
        let ok: SocketAddrV4 = "93.184.216.34:6881".parse().unwrap();
        assert!(routable(&ok, false));
        for bad in [
            "127.0.0.1:1",
            "10.0.0.1:1",
            "192.168.0.1:1",
            "100.64.0.1:1",
            "0.1.2.3:1",
            "93.184.216.34:0",
            "224.0.0.1:1",
            "255.255.255.255:1",
        ] {
            assert!(!routable(&bad.parse().unwrap(), false), "{bad}");
        }
        assert!(routable(&"127.0.0.1:1".parse().unwrap(), true));
    }
}
