//! A torrent's metadata from one of its peers (BEP 9 over BEP 10's extension protocol, on
//! TCP): the BitTorrent handshake, the extension handshake, then the info dictionary 16 KiB at
//! a time. Within the search's budget, with a limit on every length a peer sends, and within a
//! time for the whole exchange.
//!
//! Two ways: the whole dictionary, checked against the info hash; or only its start, as far
//! as the name and the file list go (a dictionary's keys are sorted, and `files`, `length` and
//! `name` come before `pieces`, the piece hashes that make most of it). The start costs one
//! piece for most torrents instead of several, and can't be checked against the hash: the
//! index says so, and adding the torrent gets the whole of it from the swarm, checked.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use mdm_engine::Route;
use mdm_engine::net::tcp_connect;
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::bencode::{self, Out, Value};
use crate::budget::Budget;
use crate::id::Id;
use crate::info::{self, Prefix, Torrent};
use crate::stats::Counters;

/// libtorrent's limit on a torrent's metadata; anything bigger is refused.
pub const MAX_METADATA: usize = 4 << 20;

/// A metadata piece (BEP 9).
const PIECE: usize = 16 * 1024;

/// The longest message read: a metadata piece and its header. A longer one (a big bitfield) is
/// skipped up to [`MAX_SKIP`]; past that the peer is left.
const MAX_MESSAGE: usize = PIECE + 1024;
const MAX_SKIP: usize = 512 * 1024;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// The whole exchange, a slow peer's whole metadata included.
pub const EXCHANGE_TIMEOUT: Duration = Duration::from_secs(25);

/// The id our `ut_metadata` messages come to (the extension handshake's `m`).
const OUR_UT_METADATA: u8 = 3;

/// What TCP costs beyond the payload, roughly: headers and acknowledgements.
fn wire_cost(payload: usize) -> u64 {
    payload as u64 + 40 + payload as u64 / 30
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// The whole dictionary, checked against the info hash.
    Whole,
    /// As far as the name and files go.
    Names,
}

#[derive(Debug)]
pub struct Got {
    pub torrent: Torrent,
    /// Read whole and checked against the info hash.
    pub verified: bool,
    /// The whole dictionary's size, as the peer gave it.
    pub metadata_size: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("no connection")]
    Connect,
    #[error("timed out")]
    Timeout,
    #[error("not a BitTorrent peer, or another torrent")]
    Handshake,
    #[error("the peer doesn't give metadata")]
    NoMetadata,
    #[error("the peer refused")]
    Rejected,
    #[error("bad metadata")]
    Bad,
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Our peer id: Azureus-style, "DD" for DDM and its version, the rest random.
fn peer_id() -> [u8; 20] {
    let mut id: [u8; 20] = rand::random();
    id[..8].copy_from_slice(b"-DD2100-");
    id
}

pub async fn fetch(
    route: &Route,
    peer: SocketAddr,
    hash: Id,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
) -> Result<Got, WireError> {
    fetch_in_turn(route, peer, hash, want, budget, counters, None).await
}

/// [`fetch`], several peers of one torrent asked at once: they connect and shake hands
/// together, but only the one holding `turn` receives the metadata; the next one takes over
/// if it fails (without it, each peer that answered sent the whole dictionary: in the
/// measurements, 55 KB received per torrent for 30 KB of metadata).
pub async fn fetch_in_turn(
    route: &Route,
    peer: SocketAddr,
    hash: Id,
    want: Want,
    budget: &Arc<Budget>,
    counters: &Arc<Counters>,
    turn: Option<Arc<tokio::sync::Semaphore>>,
) -> Result<Got, WireError> {
    Counters::add(&counters.peers_tried, 1);
    // The SYN, its answer and the ACK.
    budget.take(180).await;
    Counters::add(&counters.tcp_out, 120);
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, tcp_connect(route, peer))
        .await
        .map_err(|_| WireError::Connect)?
        .map_err(|_| WireError::Connect)?;
    Counters::add(&counters.tcp_in, 60);
    Counters::add(&counters.peers_connected, 1);
    let _ = stream.set_nodelay(true);
    let mut conn = Conn {
        stream,
        budget,
        counters,
        turn,
    };
    let r = tokio::time::timeout(EXCHANGE_TIMEOUT, conn.exchange(hash, want))
        .await
        .map_err(|_| WireError::Timeout)
        .and_then(|r| r);
    if let Err(e) = &r {
        let c = match e {
            WireError::Handshake => &counters.peer_handshake_failed,
            WireError::NoMetadata => &counters.peer_no_metadata,
            WireError::Timeout => &counters.peer_timeout,
            _ => &counters.peer_other,
        };
        Counters::add(c, 1);
    }
    r
}

struct Conn<'a> {
    stream: TcpStream,
    budget: &'a Arc<Budget>,
    counters: &'a Arc<Counters>,
    turn: Option<Arc<tokio::sync::Semaphore>>,
}

impl Conn<'_> {
    async fn send(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        let cost = wire_cost(bytes.len());
        self.budget.take(cost).await;
        Counters::add(&self.counters.tcp_out, cost);
        self.stream.write_all(bytes).await?;
        Ok(())
    }

    /// Reads exactly `buf.len()` bytes, paying for them as they come (waiting first while the
    /// budget is in debt, so a fast peer is slowed by TCP itself).
    async fn read(&mut self, buf: &mut [u8]) -> Result<(), WireError> {
        let mut at = 0;
        while at < buf.len() {
            self.budget.take(0).await;
            let n = self.stream.read(&mut buf[at..]).await?;
            if n == 0 {
                return Err(WireError::Io(std::io::ErrorKind::UnexpectedEof.into()));
            }
            let cost = wire_cost(n);
            self.budget.charge(cost);
            Counters::add(&self.counters.tcp_in, cost);
            at += n;
        }
        Ok(())
    }

    /// The next message: its id and payload (None for a keep-alive). Long ones are skipped.
    async fn message(&mut self) -> Result<Option<(u8, Vec<u8>)>, WireError> {
        let mut len = [0u8; 4];
        self.read(&mut len).await?;
        let len = u32::from_be_bytes(len) as usize;
        if len == 0 {
            return Ok(None);
        }
        if len > MAX_MESSAGE {
            if len > MAX_SKIP {
                return Err(WireError::Bad);
            }
            let mut skip = vec![0u8; len];
            self.read(&mut skip).await?;
            return Ok(None);
        }
        let mut body = vec![0u8; len];
        self.read(&mut body).await?;
        let id = body[0];
        body.remove(0);
        Ok(Some((id, body)))
    }

    async fn exchange(&mut self, hash: Id, want: Want) -> Result<Got, WireError> {
        // The handshake, with the extension protocol's bit (BEP 10).
        let mut hs = Vec::with_capacity(68);
        hs.push(19u8);
        hs.extend(b"BitTorrent protocol");
        hs.extend([0, 0, 0, 0, 0, 0x10, 0, 0]);
        hs.extend(hash.0);
        hs.extend(peer_id());
        self.send(&hs).await?;
        let mut theirs = [0u8; 68];
        self.read(&mut theirs).await?;
        if theirs[0] != 19
            || &theirs[1..20] != b"BitTorrent protocol"
            || theirs[28..48] != hash.0
            || theirs[25] & 0x10 == 0
        {
            return Err(WireError::Handshake);
        }
        let ours = Out::dict([(
            "m",
            Out::dict([("ut_metadata", Out::Int(OUR_UT_METADATA.into()))]),
        )])
        .encode();
        self.send(&extended(0, &ours)).await?;
        // Their extension handshake: their id for ut_metadata and the dictionary's size.
        let (their_id, size) = loop {
            let Some((20, body)) = self.message().await? else {
                continue;
            };
            if body.first() != Some(&0) {
                continue;
            }
            let v = bencode::decode(&body[1..]).map_err(|_| WireError::NoMetadata)?;
            let id = v
                .get(b"m")
                .and_then(|m| m.get(b"ut_metadata"))
                .and_then(Value::int)
                .filter(|i| (1..=255).contains(i))
                .ok_or(WireError::NoMetadata)? as u8;
            let size = v
                .get(b"metadata_size")
                .and_then(Value::int)
                .filter(|s| *s > 0 && *s as usize <= MAX_METADATA)
                .ok_or(WireError::NoMetadata)? as usize;
            break (id, size);
        };
        // One peer of a torrent at a time receives its metadata (`fetch_in_turn`): the turn is
        // given back when this one fails, and kept once it got it (no other peer starts).
        let mut turn = match self.turn.clone() {
            Some(t) => Some(t.acquire_owned().await.map_err(|_| WireError::Rejected)?),
            None => None,
        };
        let mut done = |got: Got| {
            if let Some(t) = turn.take() {
                t.forget();
            }
            Ok(got)
        };
        let pieces = size.div_ceil(PIECE);
        let mut data = vec![0u8; size];
        let mut have = 0usize;
        // Asked one piece at a time when only the start is wanted (the next only if the
        // names go on), all of them at once for the whole.
        let mut asked = 0usize;
        let ask_ahead = match want {
            Want::Whole => pieces,
            Want::Names => 1,
        };
        loop {
            while asked < pieces && asked < have + ask_ahead {
                let req = Out::dict([("msg_type", Out::Int(0)), ("piece", Out::Int(asked as i64))])
                    .encode();
                self.send(&extended(their_id, &req)).await?;
                asked += 1;
            }
            let Some((20, body)) = self.message().await? else {
                continue;
            };
            if body.first() != Some(&OUR_UT_METADATA) {
                continue;
            }
            let (head, used) = bencode::decode_prefix(&body[1..]).map_err(|_| WireError::Bad)?;
            match head.get(b"msg_type").and_then(Value::int) {
                Some(1) => {}
                Some(2) => return Err(WireError::Rejected),
                _ => continue,
            }
            let piece = head
                .get(b"piece")
                .and_then(Value::int)
                .filter(|p| *p >= 0 && (*p as usize) < pieces)
                .ok_or(WireError::Bad)? as usize;
            // In order: each piece asked after the one before came.
            if piece != have {
                continue;
            }
            let bytes = &body[1 + used..];
            let expect = PIECE.min(size - piece * PIECE);
            if bytes.len() != expect {
                return Err(WireError::Bad);
            }
            data[piece * PIECE..piece * PIECE + expect].copy_from_slice(bytes);
            have += 1;
            Counters::add(&self.counters.metadata_bytes, expect as u64);
            let got = &data[..(have * PIECE).min(size)];
            if have == pieces {
                if Sha1::digest(got).as_slice() != hash.0 {
                    return Err(WireError::Bad);
                }
                let torrent = info::parse(got).ok_or(WireError::Bad)?;
                return done(Got {
                    torrent,
                    verified: true,
                    metadata_size: size,
                });
            }
            if want == Want::Names {
                match info::parse_prefix(got) {
                    Prefix::Done(torrent) => {
                        return done(Got {
                            torrent,
                            verified: false,
                            metadata_size: size,
                        });
                    }
                    Prefix::More => {}
                    Prefix::Bad => return Err(WireError::Bad),
                }
            }
        }
    }
}

/// An extension message (BEP 10): id 20, the extension's id, its payload.
fn extended(ext: u8, payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() + 2) as u32;
    let mut m = Vec::with_capacity(payload.len() + 6);
    m.extend(len.to_be_bytes());
    m.push(20);
    m.push(ext);
    m.extend(payload);
    m
}
