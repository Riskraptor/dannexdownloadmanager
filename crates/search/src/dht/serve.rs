//! Answering other nodes, as any BitTorrent client's DHT node does (BEP 5): `ping`,
//! `find_node` (the closest nodes known), `get_peers` (peers announced here, else the closest
//! nodes, and a token), `announce_peer` (kept half an hour, in memory) and `sample_infohashes`
//! (BEP 51: a few of the torrents announced here). A node that answers is kept in other nodes'
//! routing tables, so the DHT's own traffic comes to it: the torrents nodes ask for and announce
//! are heard as they pass ([`Heard`]), at no cost but the answers.
//!
//! Polite: one node id, its own; answers within the search's share of the connection and at
//! most [`MAX_ANSWERS_PER_SEC`]; tokens tied to the asker's address (an announce must come from
//! where the token went); nothing kept on the disk.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddrV4;
use std::sync::Mutex;
use std::time::Duration;

use sha1::{Digest, Sha1};
use tokio::time::Instant;

use crate::id::Id;
use crate::krpc::{self, Answer, Ask, Asked, Node};

use super::table::Table;

/// Answers sent per second at most, whatever the share: a node in many routing tables is asked
/// a few dozen times a second.
pub const MAX_ANSWERS_PER_SEC: u32 = 60;

/// How long an announced peer is kept (BEP 5 suggests 30 minutes), and how many.
const PEER_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_TORRENTS: usize = 4_000;
const PEERS_PER_TORRENT: usize = 16;

/// How often the token's secret changes; a token of the one before still counts.
const SECRET_EVERY: Duration = Duration::from_secs(5 * 60);

/// Torrents heard of, waiting for the crawler.
const MAX_HEARD: usize = 2_000;

/// A torrent another node asked for or announced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard {
    pub hash: Id,
    /// The announcer: a peer that has (or downloads) it.
    pub peer: Option<SocketAddrV4>,
}

struct Secrets {
    now: [u8; 16],
    before: [u8; 16],
    at: Instant,
}

/// What happened to a query: answered (its bytes), refused (an error's bytes), or dropped.
pub type Packet = Option<Vec<u8>>;

pub struct Server {
    me: Id,
    secrets: Mutex<Secrets>,
    peers: Mutex<HashMap<Id, Vec<(SocketAddrV4, Instant)>>>,
    heard: Mutex<VecDeque<Heard>>,
    /// This second's answers.
    second: Mutex<(Instant, u32)>,
}

fn token_of(secret: &[u8; 16], ip: &std::net::Ipv4Addr) -> Vec<u8> {
    let mut h = Sha1::new();
    h.update(secret);
    h.update(ip.octets());
    h.finalize()[..8].to_vec()
}

impl Server {
    pub fn new(me: Id) -> Server {
        Server {
            me,
            secrets: Mutex::new(Secrets {
                now: rand::random(),
                before: rand::random(),
                at: Instant::now(),
            }),
            peers: Mutex::new(HashMap::new()),
            heard: Mutex::new(VecDeque::new()),
            second: Mutex::new((Instant::now(), 0)),
        }
    }

    /// Whether one more answer fits in this second.
    pub fn room(&self) -> bool {
        let mut s = self.second.lock().unwrap();
        let now = Instant::now();
        if now.duration_since(s.0) >= Duration::from_secs(1) {
            *s = (now, 0);
        }
        if s.1 >= MAX_ANSWERS_PER_SEC {
            return false;
        }
        s.1 += 1;
        true
    }

    fn token(&self, ip: &std::net::Ipv4Addr) -> Vec<u8> {
        let mut s = self.secrets.lock().unwrap();
        if s.at.elapsed() >= SECRET_EVERY {
            s.before = s.now;
            s.now = rand::random();
            s.at = Instant::now();
        }
        token_of(&s.now, ip)
    }

    fn token_ok(&self, ip: &std::net::Ipv4Addr, token: &[u8]) -> bool {
        let s = self.secrets.lock().unwrap();
        token == token_of(&s.now, ip) || token == token_of(&s.before, ip)
    }

    fn hear(&self, h: Heard) {
        let mut q = self.heard.lock().unwrap();
        if q.len() >= MAX_HEARD {
            q.pop_front();
        }
        q.push_back(h);
    }

    /// The torrents heard since the last call.
    pub fn take_heard(&self) -> Vec<Heard> {
        self.heard.lock().unwrap().drain(..).collect()
    }

    /// Peers announced here for `hash`, fresh ones only.
    fn peers_of(&self, hash: &Id) -> Vec<SocketAddrV4> {
        let mut all = self.peers.lock().unwrap();
        let Some(list) = all.get_mut(hash) else {
            return Vec::new();
        };
        list.retain(|(_, at)| at.elapsed() < PEER_TTL);
        let out = list.iter().map(|(a, _)| *a).collect();
        if list.is_empty() {
            all.remove(hash);
        }
        out
    }

    fn keep_peer(&self, hash: Id, peer: SocketAddrV4) {
        let mut all = self.peers.lock().unwrap();
        if !all.contains_key(&hash) && all.len() >= MAX_TORRENTS {
            // Room: the expired go, else the torrent with the oldest announce.
            all.retain(|_, l| l.iter().any(|(_, at)| at.elapsed() < PEER_TTL));
            if all.len() >= MAX_TORRENTS
                && let Some(oldest) = all
                    .iter()
                    .min_by_key(|(_, l)| l.iter().map(|(_, at)| *at).max())
                    .map(|(h, _)| *h)
            {
                all.remove(&oldest);
            }
        }
        let list = all.entry(hash).or_default();
        list.retain(|(a, _)| *a != peer);
        if list.len() >= PEERS_PER_TORRENT {
            list.remove(0);
        }
        list.push((peer, Instant::now()));
    }

    /// A few of the torrents announced here (BEP 51), and how many.
    fn samples(&self) -> (Vec<Id>, u64) {
        let all = self.peers.lock().unwrap();
        let n = all.len() as u64;
        let mut keys: Vec<Id> = all.keys().copied().collect();
        drop(all);
        // At most 20 (what fits in a packet with the nodes), a different few each time.
        let take = keys.len().min(20);
        for i in 0..take {
            let j = i + (rand::random::<u32>() as usize) % (keys.len() - i);
            keys.swap(i, j);
        }
        keys.truncate(take);
        (keys, n)
    }

    /// The answer to `asked`, from `from`; the table learns the asker (it is there and answers).
    pub fn answer(&self, asked: &Asked, from: SocketAddrV4, table: &Mutex<Table>) -> Packet {
        let closest =
            |target: &Id| -> Vec<Node> { table.lock().unwrap().closest_answered(target, 8) };
        if !asked.read_only {
            table.lock().unwrap().heard_from(Node {
                id: asked.id,
                addr: from,
            });
        }
        let answer = match &asked.ask {
            Ask::Ping => Answer::default(),
            Ask::FindNode(target) => Answer {
                nodes: closest(target),
                ..Answer::default()
            },
            Ask::GetPeers(hash) => {
                self.hear(Heard {
                    hash: *hash,
                    peer: None,
                });
                let values = self.peers_of(hash);
                Answer {
                    nodes: if values.is_empty() {
                        closest(hash)
                    } else {
                        Vec::new()
                    },
                    token: Some(self.token(from.ip())),
                    values,
                    samples: None,
                }
            }
            Ask::AnnouncePeer {
                info_hash,
                port,
                implied_port,
                token,
            } => {
                if !self.token_ok(from.ip(), token) {
                    return Some(krpc::encode_error(
                        &asked.tid,
                        krpc::PROTOCOL_ERROR,
                        "bad token",
                    ));
                }
                let port = if *implied_port { from.port() } else { *port };
                let peer = SocketAddrV4::new(*from.ip(), port);
                if port != 0 {
                    self.keep_peer(*info_hash, peer);
                }
                self.hear(Heard {
                    hash: *info_hash,
                    peer: (port != 0).then_some(peer),
                });
                Answer::default()
            }
            Ask::SampleInfohashes(target) => {
                let (samples, num) = self.samples();
                Answer {
                    nodes: closest(target),
                    samples: Some((samples, num, 6 * 3600)),
                    ..Answer::default()
                }
            }
            Ask::Unknown => {
                return Some(krpc::encode_error(
                    &asked.tid,
                    krpc::METHOD_UNKNOWN,
                    "Method Unknown",
                ));
            }
        };
        Some(krpc::encode_reply(&asked.tid, &self.me, &answer, &from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::krpc::{Incoming, decode};

    fn asked(ask: Ask) -> Asked {
        Asked {
            tid: b"tt".to_vec(),
            id: Id([1; 20]),
            ask,
            read_only: false,
        }
    }

    fn reply(p: Packet) -> crate::krpc::Reply {
        match decode(&p.unwrap(), false) {
            Some(Incoming::Reply { reply, .. }) => reply,
            other => panic!("not a reply: {other:?}"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn announces_need_the_askers_token_and_are_heard() {
        let s = Server::new(Id([2; 20]));
        let table = Mutex::new(Table::default());
        let from: SocketAddrV4 = "8.8.8.8:5000".parse().unwrap();
        let hash = Id([3; 20]);
        let r = reply(s.answer(&asked(Ask::GetPeers(hash)), from, &table));
        let token = r_token(&s, &from);
        assert!(r.peers.is_empty());
        // The asker became a node of the table.
        assert_eq!(table.lock().unwrap().len(), 1);
        // A wrong token, or the right one from elsewhere: refused.
        let bad = s.answer(
            &asked(Ask::AnnouncePeer {
                info_hash: hash,
                port: 6881,
                implied_port: false,
                token: b"nope".to_vec(),
            }),
            from,
            &table,
        );
        assert!(matches!(
            decode(&bad.unwrap(), false),
            Some(Incoming::Error { code: 203, .. })
        ));
        let elsewhere: SocketAddrV4 = "9.9.9.9:5000".parse().unwrap();
        let announce = asked(Ask::AnnouncePeer {
            info_hash: hash,
            port: 6881,
            implied_port: false,
            token: token.clone(),
        });
        assert!(matches!(
            decode(&s.answer(&announce, elsewhere, &table).unwrap(), false),
            Some(Incoming::Error { .. })
        ));
        reply(s.answer(&announce, from, &table));
        let peer: SocketAddrV4 = "8.8.8.8:6881".parse().unwrap();
        // The next asker gets the peer announced; the crawler heard both.
        let r = reply(s.answer(&asked(Ask::GetPeers(hash)), elsewhere, &table));
        assert_eq!(r.peers, vec![peer]);
        let heard = s.take_heard();
        assert_eq!(heard.iter().filter(|h| h.hash == hash).count(), 3);
        assert!(heard.contains(&Heard {
            hash,
            peer: Some(peer)
        }));
        // Half an hour later the peer is gone, and the token of two secrets ago no longer counts.
        tokio::time::advance(PEER_TTL + Duration::from_secs(1)).await;
        let r = reply(s.answer(&asked(Ask::GetPeers(hash)), elsewhere, &table));
        assert!(r.peers.is_empty());
        tokio::time::advance(SECRET_EVERY).await;
        let _ = s.token(from.ip());
        assert!(!s.token_ok(from.ip(), &token));
        // BEP 51: a sample of what was announced.
        reply(s.answer(&announce_with(&s, &from, hash), from, &table));
        let r = reply(s.answer(&asked(Ask::SampleInfohashes(hash)), from, &table));
        assert_eq!(r.samples, vec![hash]);
    }

    fn r_token(s: &Server, from: &SocketAddrV4) -> Vec<u8> {
        s.token(from.ip())
    }

    fn announce_with(s: &Server, from: &SocketAddrV4, hash: Id) -> Asked {
        asked(Ask::AnnouncePeer {
            info_hash: hash,
            port: 0,
            implied_port: true,
            token: s.token(from.ip()),
        })
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_so_many_answers_a_second() {
        let s = Server::new(Id([2; 20]));
        let n = (0..1000).filter(|_| s.room()).count();
        assert_eq!(n, MAX_ANSWERS_PER_SEC as usize);
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(s.room());
    }

    #[test]
    fn unknown_methods_are_refused_politely() {
        let s = Server::new(Id([2; 20]));
        let table = Mutex::new(Table::default());
        let p = s.answer(&asked(Ask::Unknown), "8.8.8.8:1".parse().unwrap(), &table);
        assert!(matches!(
            decode(&p.unwrap(), false),
            Some(Incoming::Error { code: 204, .. })
        ));
    }
}
