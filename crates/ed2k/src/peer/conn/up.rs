//! The upload role: a client asks DDM about a file it is downloading (DDM shares only the parts it
//! has checked, and only while an upload limit is set), gets a slot within the upload slots or a
//! place in the queue, and the blocks it asks for are sent within the upload limit, until it has
//! had a part's worth and goes back to the queue.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::{Conn, Out};
use crate::client::Inner;
use crate::download::Dl;
use crate::peer::msg::{Msg, status_of};
use crate::view::PeerState;
use crate::{Md4Hash, PART_SIZE};

/// Bytes per data packet.
const CHUNK: u64 = 10 * 1024;
/// Bytes sent in one slot before the client goes back to the queue (others get their turn).
const SESSION: u64 = PART_SIZE;

#[derive(Default)]
pub(super) struct Up {
    /// The file it asked about last.
    dl: Option<Arc<Dl>>,
    slot: Option<Arc<Slot>>,
    /// It holds a place in the queue (counted in `Inner::waiting`).
    queued: bool,
}

/// An upload slot: the blocks asked for, sent by their own task.
struct Slot {
    dl: Arc<Dl>,
    blocks: Mutex<VecDeque<(u64, u64)>>,
    wake: Notify,
    /// Ended (by the client, the connection, or the slot's share sent).
    stop: CancellationToken,
}

impl Slot {
    fn active(&self) -> bool {
        !self.stop.is_cancelled()
    }
}

/// One of the client's upload slots, given back when dropped.
struct Taken(Arc<Inner>);

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.slots.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Conn {
    /// DDM is sending blocks to this client.
    pub(super) fn uploading(&self) -> bool {
        self.up
            .as_ref()
            .and_then(|u| u.slot.as_ref())
            .is_some_and(|s| s.active())
    }

    /// DDM is sending this client blocks of `dl`.
    pub(super) fn uploads(&self, dl: &Arc<Dl>) -> bool {
        self.up
            .as_ref()
            .and_then(|u| u.slot.as_ref())
            .is_some_and(|s| s.active() && Arc::ptr_eq(&s.dl, dl))
    }

    /// The download of `hash`, while DDM shares it.
    fn shared(&self, hash: &Md4Hash) -> Option<Arc<Dl>> {
        if !self.inner.sharing() {
            return None;
        }
        self.inner.download(hash).filter(|d| !d.done())
    }

    fn asked_about(&mut self, dl: Arc<Dl>) {
        self.up.get_or_insert_with(Up::default).dl = Some(dl);
    }

    pub(super) async fn on_up(&mut self, m: Msg) {
        self.keep = true;
        let out = self.out.clone();
        match m {
            Msg::RequestFileName(h) => match self.shared(&h) {
                Some(dl) => {
                    out.send(Msg::FileName {
                        hash: h,
                        name: dl.name(),
                    })
                    .await;
                    self.asked_about(dl);
                }
                None => {
                    out.send(Msg::NoFile(h)).await;
                }
            },
            Msg::SetReqFileId(h) => match self.shared(&h) {
                Some(dl) => {
                    let parts = status_of(dl.size(), &dl.verified());
                    out.send(Msg::FileStatus { hash: h, parts }).await;
                    self.asked_about(dl);
                }
                None => {
                    out.send(Msg::NoFile(h)).await;
                }
            },
            Msg::HashSetRequest(h) => {
                if let Some(hashes) = self.shared(&h).and_then(|d| d.hashset()) {
                    out.send(Msg::HashSet { hash: h, hashes }).await;
                }
            }
            Msg::StartUpload(h) => self.slot_asked(h).await,
            Msg::RequestParts { hash, blocks } => {
                let slot = self
                    .up
                    .as_ref()
                    .and_then(|u| u.slot.clone())
                    .filter(|s| s.active() && s.dl.hash() == hash);
                if let Some(slot) = slot {
                    let size = slot.dl.size();
                    let mut q = slot.blocks.lock().unwrap();
                    for b in blocks {
                        if b.1 <= size && !q.contains(&b) {
                            q.push_back(b);
                        }
                    }
                    drop(q);
                    slot.wake.notify_one();
                }
            }
            Msg::EndOfDownload | Msg::CancelTransfer => self.end_slot(),
            _ => {}
        }
    }

    /// The client asks for a slot: given when one is free, else its place in the queue.
    async fn slot_asked(&mut self, h: Option<Md4Hash>) {
        let out = self.out.clone();
        let (id, addr) = (self.id, self.peer_addr());
        let asked = h.or_else(|| self.up.as_ref()?.dl.as_ref().map(|d| d.hash()));
        let Some(hash) = asked else {
            return;
        };
        // Only a file with checked parts is shared.
        let Some(dl) = self.shared(&hash).filter(|d| d.shares_any()) else {
            out.send(Msg::NoFile(hash)).await;
            return;
        };
        let downloading_it = self.down.as_ref().is_some_and(|d| Arc::ptr_eq(&d.dl, &dl));
        let inner = self.inner.clone();
        let up = self.up.get_or_insert_with(Up::default);
        up.dl = Some(dl.clone());
        if up
            .slot
            .as_ref()
            .is_some_and(|s| s.active() && Arc::ptr_eq(&s.dl, &dl))
        {
            out.send(Msg::AcceptUpload).await;
            return;
        }
        if let Some(old) = up.slot.take() {
            old.stop.cancel();
        }
        if inner.slots.fetch_add(1, Ordering::Relaxed) < inner.max_slots() {
            let taken = Taken(inner.clone());
            if up.queued {
                up.queued = false;
                inner.waiting.fetch_sub(1, Ordering::Relaxed);
            }
            let slot = Arc::new(Slot {
                dl: dl.clone(),
                blocks: Mutex::new(VecDeque::new()),
                wake: Notify::new(),
                stop: CancellationToken::new(),
            });
            up.slot = Some(slot.clone());
            if !downloading_it {
                dl.show_peer(id, addr, PeerState::Uploading);
            }
            out.send(Msg::AcceptUpload).await;
            tokio::spawn(send_blocks(taken, id, out, slot));
        } else {
            inner.slots.fetch_sub(1, Ordering::Relaxed);
            if !up.queued {
                up.queued = true;
                inner.waiting.fetch_add(1, Ordering::Relaxed);
            }
            let rank = inner.waiting.load(Ordering::Relaxed).max(1) as u32;
            out.send(Msg::QueueRank(rank)).await;
        }
    }

    /// The slot ended by the client.
    fn end_slot(&mut self) {
        if let Some(s) = self.up.as_mut().and_then(|u| u.slot.as_ref()) {
            s.stop.cancel();
        }
        self.check_up();
    }

    /// A slot that ended (its share sent, the client done) taken off; its peer gone from the
    /// view unless DDM downloads the same file from it.
    pub(super) fn check_up(&mut self) {
        let id = self.id;
        let ended = self
            .up
            .as_mut()
            .and_then(|u| u.slot.take_if(|s| !s.active()));
        if let Some(s) = ended
            && !self
                .down
                .as_ref()
                .is_some_and(|d| Arc::ptr_eq(&d.dl, &s.dl))
        {
            s.dl.peer_end(id);
        }
    }

    /// The connection ended: the slot and the place in the queue given back.
    pub(super) fn end_up(&mut self) {
        if let Some(s) = self.up.as_ref().and_then(|u| u.slot.as_ref()) {
            s.stop.cancel();
        }
        self.check_up();
        if let Some(up) = self.up.take()
            && up.queued
        {
            self.inner.waiting.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Sends the blocks a slot's client asks for, within the upload limit, until it has had its
/// share or the slot ends.
async fn send_blocks(taken: Taken, id: u64, out: Out, slot: Arc<Slot>) {
    let upload = taken.0.upload.clone();
    let dl = slot.dl.clone();
    let hash = dl.hash();
    let mut sent = 0u64;
    'blocks: while sent < SESSION && slot.active() && !dl.stopping() {
        let next = slot.blocks.lock().unwrap().pop_front();
        let Some((start, end)) = next else {
            tokio::select! {
                () = slot.wake.notified() => {}
                () = slot.stop.cancelled() => {}
                () = dl.stop.cancelled() => {}
            }
            continue;
        };
        let mut at = start;
        while at < end {
            let n = (end - at).min(CHUNK);
            tokio::select! {
                () = upload.acquire(n) => {}
                () = slot.stop.cancelled() => break 'blocks,
            }
            // Only checked parts are sent: a block outside them is left (the client asks
            // another client for it).
            let Some(data) = dl.read_verified(at, at + n) else {
                upload.refund(n);
                continue 'blocks;
            };
            let msg = Msg::SendingPart {
                hash,
                start: at,
                data,
            };
            if !out.send(msg).await {
                break 'blocks;
            }
            dl.uploaded(id, n);
            at += n;
            sent += n;
        }
    }
    if sent >= SESSION && slot.active() {
        out.send(Msg::OutOfParts).await;
    }
    slot.stop.cancel();
    drop(taken);
}
