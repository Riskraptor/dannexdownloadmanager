//! The download role: DDM asks a client for a file and the parts it has, its hash set when DDM
//! lacks it, and a slot; it waits in the client's queue (its rank shown), then asks for blocks,
//! three at a time, and writes them as they come (zlib-packed ones put together first).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Conn, Out};
use crate::download::{Dl, Key};
use crate::peer::msg::Msg;
use crate::view::PeerState;
use crate::wire::inflate;
use crate::{BLOCK_SIZE, hash};

/// Blocks asked of one client at a time.
const ASKED: usize = 3;
/// The most a packed block's stream may be (a block is at most 180 KB, and packing doesn't make
/// it much larger): anything more is a broken client.
const PACKED_MAX: usize = 2 * BLOCK_SIZE as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    /// The file and its parts asked about.
    Asking,
    /// A slot asked for, no answer yet.
    Waiting,
    /// In the client's queue, at this place.
    Queued(u32),
    Downloading,
}

/// How the source is left when the role ends.
#[derive(Clone, Copy, Debug)]
enum Leave {
    /// It doesn't have the file, or sends what isn't in it: never asked again.
    Bad,
    /// Asked again after this.
    Later(Duration),
    /// It didn't answer: tried again later, later each time.
    Failed,
}

struct Block {
    start: u64,
    end: u64,
    got: u64,
}

pub(super) struct Down {
    pub dl: Arc<Dl>,
    key: Option<Key>,
    pub stage: Stage,
    /// The parts the client has, once it said.
    has: Option<Vec<bool>>,
    asked: Vec<Block>,
    /// Packed blocks being put together, by their start.
    packed: HashMap<u64, Vec<u8>>,
    /// When an answer must have come.
    deadline: Option<Instant>,
    last_data: Instant,
    queued_at: Option<Instant>,
    hashset_asked: bool,
    leave: Option<Leave>,
}

impl Conn {
    /// The download role for `dl`, with this client as its source `key`.
    pub(super) async fn start_down(&mut self, dl: Arc<Dl>, key: Option<Key>) {
        let t = self.inner.timings();
        let hash = dl.hash();
        dl.show_peer(self.id, self.peer_addr(), PeerState::Asking);
        if let Some(h) = &self.hello {
            let (name, user_hash) = (h.name.clone(), h.user_hash);
            dl.peer(self.id, |p| p.name = name);
            if let Some(k) = key {
                dl.source(&k, |s| {
                    s.user_hash = Some(user_hash);
                    s.fails = 0;
                });
            }
        }
        let mut d = Down {
            dl: dl.clone(),
            key,
            stage: Stage::Asking,
            has: None,
            asked: Vec::new(),
            packed: HashMap::new(),
            deadline: Some(Instant::now() + t.answer),
            last_data: Instant::now(),
            queued_at: None,
            hashset_asked: false,
            leave: None,
        };
        // A file past 4 GB only from clients that take the 64-bit messages.
        if dl.size() > u64::from(u32::MAX) && !self.out.large {
            d.leave = Some(Leave::Later(t.reask));
            self.down = Some(d);
            self.end_down().await;
            return;
        }
        self.down = Some(d);
        self.out.send(Msg::RequestFileName(hash)).await;
        self.out.send(Msg::SetReqFileId(hash)).await;
    }

    pub(super) async fn on_down(&mut self, m: Msg) {
        let (out, id, addr, t) = (self.out.clone(), self.id, self.addr, self.inner.timings());
        let Some(d) = self.down.as_mut() else {
            return;
        };
        let dl = d.dl.clone();
        let want = dl.hash();
        let now = Instant::now();
        match m {
            Msg::NoFile(h) if h == want => d.leave = Some(Leave::Bad),
            Msg::FileStatus { hash: h, parts } if h == want => {
                let count = hash::part_count(dl.size());
                let has = match parts {
                    None => vec![true; count],
                    Some(p) if p.len() == count => p,
                    Some(_) => {
                        tracing::debug!("ed2k: {addr}: a part list that isn't the file's");
                        d.leave = Some(Leave::Bad);
                        Vec::new()
                    }
                };
                if d.leave.is_none() {
                    if let Some(k) = d.key {
                        let has = has.clone();
                        dl.source(&k, |s| s.has = Some(has));
                    }
                    d.has = Some(has);
                    match d.stage {
                        Stage::Asking => ask_slot(d, &out, id, count, &t).await,
                        Stage::Downloading => fill(d, &out, id, t.reask).await,
                        _ => {}
                    }
                }
            }
            Msg::HashSet { hash: h, hashes } if h == want => {
                if !dl.take_hashset(&hashes) {
                    tracing::debug!("ed2k: {addr}: a hash set that doesn't make the file's hash");
                }
            }
            Msg::QueueRank(rank) if d.stage != Stage::Downloading => {
                d.stage = Stage::Queued(rank);
                d.deadline = None;
                d.queued_at.get_or_insert(now);
                dl.peer(id, |p| p.state = PeerState::Queued(rank));
                if let Some(k) = d.key {
                    dl.source(&k, |s| s.rank = Some(rank));
                }
            }
            Msg::AcceptUpload if d.stage != Stage::Downloading => {
                d.stage = Stage::Downloading;
                d.deadline = None;
                d.queued_at = None;
                d.last_data = now;
                dl.peer(id, |p| p.state = PeerState::Downloading);
                if let Some(k) = d.key {
                    dl.source(&k, |s| s.rank = None);
                }
                fill(d, &out, id, t.reask).await;
            }
            // The client ended the transfer (it sent its share): back in its queue.
            Msg::OutOfParts | Msg::CancelTransfer if d.stage == Stage::Downloading => {
                dl.release(id);
                d.asked.clear();
                d.packed.clear();
                d.stage = Stage::Waiting;
                d.deadline = Some(now + t.answer);
                dl.peer(id, |p| p.state = PeerState::Asking);
                out.send(Msg::StartUpload(Some(want))).await;
            }
            Msg::SendingPart {
                hash: h,
                start,
                data,
            } if h == want => {
                d.last_data = now;
                take(&dl, data.len()).await;
                written(d, &out, id, addr, start, &data, t.reask).await;
            }
            Msg::CompressedPart {
                hash: h,
                start,
                packed,
                data,
            } if h == want => {
                d.last_data = now;
                take(&dl, data.len()).await;
                let total = packed as usize;
                let buf = d.packed.entry(start).or_default();
                buf.extend_from_slice(&data);
                if total > PACKED_MAX || buf.len() > total {
                    tracing::debug!("ed2k: {addr}: a packed block longer than it said");
                    d.leave = Some(Leave::Bad);
                } else if buf.len() == total {
                    let buf = d.packed.remove(&start).unwrap_or_default();
                    match inflate(&buf, PACKED_MAX) {
                        Ok(plain) if !plain.is_empty() => {
                            written(d, &out, id, addr, start, &plain, t.reask).await;
                        }
                        _ => {
                            tracing::debug!("ed2k: {addr}: a packed block that doesn't unpack");
                            d.leave = Some(Leave::Bad);
                        }
                    }
                }
            }
            _ => {}
        }
        if self.down.as_ref().is_some_and(|d| d.leave.is_some()) {
            self.end_down().await;
        }
    }

    /// The role's waits: an answer that didn't come, a transfer that stalled, a queue waited in
    /// long enough, the download stopped.
    pub(super) async fn check_down(&mut self) {
        let (out, id, addr, t) = (self.out.clone(), self.id, self.addr, self.inner.timings());
        let Some(d) = self.down.as_mut() else {
            return;
        };
        let now = Instant::now();
        if d.dl.stopping() || d.dl.done() {
            d.leave = Some(Leave::Later(Duration::ZERO));
        } else if d.deadline.is_some_and(|at| now >= at) {
            d.leave = Some(match d.stage {
                Stage::Asking => Leave::Failed,
                _ => Leave::Later(t.reask),
            });
        } else if d.stage == Stage::Downloading {
            if !d.asked.is_empty() && now.duration_since(d.last_data) >= t.stalled {
                tracing::debug!("ed2k: {addr}: nothing came for a while");
                d.leave = Some(Leave::Later(t.retry_source));
            } else if d.asked.is_empty() {
                fill(d, &out, id, t.reask).await;
            }
        } else if matches!(d.stage, Stage::Queued(_))
            && d.queued_at
                .is_some_and(|at| now.duration_since(at) >= t.reask)
        {
            // Asked again on a new connection (the client knows DDM by its user hash).
            d.leave = Some(Leave::Later(Duration::ZERO));
        }
        if d.leave.is_some() {
            self.end_down().await;
        }
    }

    /// The role ended: its blocks free for others, its source left to be tried again (or
    /// never), its peer gone from the view (unless DDM uploads to it the same file).
    pub(super) async fn end_down(&mut self) {
        let Some(d) = self.down.take() else {
            return;
        };
        let t = self.inner.timings();
        let id = self.id;
        let dl = d.dl.clone();
        if d.stage == Stage::Downloading {
            self.out.send(Msg::CancelTransfer).await;
        }
        dl.release(id);
        let leave = d.leave.unwrap_or(match d.stage {
            Stage::Asking => Leave::Failed,
            Stage::Queued(_) => Leave::Later(t.reask),
            Stage::Waiting | Stage::Downloading => Leave::Later(t.retry_source),
        });
        let queued = matches!(d.stage, Stage::Queued(_));
        if let Some(k) = d.key {
            dl.source(&k, |s| {
                if !queued {
                    s.rank = None;
                }
                match leave {
                    Leave::Bad => {
                        s.bad = true;
                        s.busy = false;
                    }
                    Leave::Later(wait) => s.later(wait),
                    Leave::Failed => s.failed(t.retry_source),
                }
            });
        }
        if self.uploads(&dl) {
            dl.peer(id, |p| p.state = PeerState::Uploading);
        } else {
            dl.peer_end(id);
        }
        dl.wake.notify_one();
    }
}

/// The parts are known and some are wanted: the hash set asked for when DDM lacks it, and a
/// slot; else the client has nothing DDM needs.
async fn ask_slot(d: &mut Down, out: &Out, id: u64, count: usize, t: &crate::Timings) {
    let has = d.has.as_deref().unwrap_or_default();
    if !d.dl.wants_any(has) {
        d.dl.peer(id, |p| p.state = PeerState::NoNeededParts);
        d.leave = Some(Leave::Later(t.reask));
        return;
    }
    let want = d.dl.hash();
    if count > 1 && d.dl.hashset().is_none() && !d.hashset_asked {
        d.hashset_asked = true;
        out.send(Msg::HashSetRequest(want)).await;
    }
    out.send(Msg::StartUpload(Some(want))).await;
    d.stage = Stage::Waiting;
    d.deadline = Some(Instant::now() + t.answer);
}

/// `data` at `start` written; the blocks it completes off the list, more asked.
async fn written(
    d: &mut Down,
    out: &Out,
    id: u64,
    addr: std::net::SocketAddr,
    start: u64,
    data: &[u8],
    reask: Duration,
) {
    if let Err(e) = d.dl.write(id, start, data) {
        tracing::debug!("ed2k: {addr}: {e}");
        if e.kind() == std::io::ErrorKind::InvalidData {
            d.leave = Some(Leave::Bad);
        } else {
            // The disk's trouble, not the client's: the download says so.
            d.leave = Some(Leave::Later(Duration::ZERO));
            d.dl.event(format!("Writing the part file: {e}"));
        }
        return;
    }
    let end = start + data.len() as u64;
    for b in &mut d.asked {
        let (s, e) = (start.max(b.start), end.min(b.end));
        if s < e {
            b.got += e - s;
        }
    }
    d.asked.retain(|b| b.got < b.end - b.start);
    fill(d, out, id, reask).await;
}

/// Blocks asked until three are; when the client has nothing more DDM needs (and no part is
/// being checked, which may need downloading again), the role ends.
async fn fill(d: &mut Down, out: &Out, id: u64, reask: Duration) {
    if d.stage != Stage::Downloading {
        return;
    }
    let Some(has) = d.has.as_deref() else {
        return;
    };
    let mut new = Vec::new();
    while d.asked.len() < ASKED {
        match d.dl.pick(id, has) {
            Some((s, e)) if !d.asked.iter().any(|b| s < b.end && b.start < e) => {
                d.asked.push(Block {
                    start: s,
                    end: e,
                    got: 0,
                });
                new.push((s, e));
            }
            _ => break,
        }
    }
    if !new.is_empty() {
        out.send(Msg::RequestParts {
            hash: d.dl.hash(),
            blocks: new,
        })
        .await;
    } else if d.asked.is_empty() && !d.dl.checking() {
        d.dl.peer(id, |p| p.state = PeerState::NoNeededParts);
        d.leave = Some(Leave::Later(reask));
    }
}

/// `n` bytes taken from the download's speed limit and the shared one (reading waits meanwhile,
/// and TCP slows the client down).
async fn take(dl: &Dl, n: usize) {
    let n = n as u64;
    tokio::select! {
        () = async {
            dl.limit.acquire(n).await;
            if let Some(g) = &dl.global {
                g.acquire(n).await;
            }
        } => {}
        () = dl.stop.cancelled() => {}
    }
}
