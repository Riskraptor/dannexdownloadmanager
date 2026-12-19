//! One response body streamed in chunks, under the faults' pace and failures, logged when it is
//! dropped.

use super::*;

const CHUNK: u64 = 64 * 1024;

/// Streams one response body; logs the request when dropped. The outcome is decided there,
/// because hyper stops polling once Content-Length bytes are out and never sees end-of-stream.
pub(super) struct Transfer {
    pub(super) shared: Arc<Shared>,
    pub(super) entry: Option<LogEntry>,
    pub(super) seed: u64,
    pub(super) pos: u64,
    pub(super) end: u64,
    pub(super) rate: Option<u64>,
    /// Its client's line (`clients`), shared with the client's other responses.
    pub(super) line: Option<Arc<Line>>,
    pub(super) drop_at: Option<u64>,
    /// The file offset this response stops at (`stall_at`), and whether `set_faults` can lift it.
    pub(super) stall_at: Option<u64>,
    pub(super) stall_lifts: bool,
    /// Body bytes after which this response goes silent for good (`stall_every`).
    pub(super) silent_at: Option<u64>,
    /// The file offset whose byte goes out damaged (`corrupt_at`).
    pub(super) corrupt_at: Option<u64>,
    /// The server's bytes in all after which it dies (`die_after`).
    pub(super) die_after: Option<u64>,
    /// The signed link's bytes served so far over all its requests, and its `budget`: once spent
    /// the link has expired, and this response is cut.
    pub(super) budget: Option<(Arc<AtomicU64>, u64)>,
    pub(super) started: Instant,
    pub(super) sent: u64,
    pub(super) dropped: bool,
    /// Given back before the request is logged, so `settled` means every slot is free.
    pub(super) slot: Option<ActiveSlot>,
}

impl Transfer {
    pub(super) fn into_stream(
        self,
    ) -> impl futures::Stream<Item = io::Result<Bytes>> + Send + 'static {
        futures::stream::unfold(self, |mut t| async move {
            if t.pos >= t.end {
                return None;
            }
            let died = t
                .die_after
                .is_some_and(|d| t.shared.sent_total.load(Ordering::SeqCst) >= d);
            let expired = t
                .budget
                .as_ref()
                .is_some_and(|(served, limit)| served.load(Ordering::SeqCst) >= *limit);
            if died || expired || t.drop_at.is_some_and(|d| t.sent >= d) {
                // hyper discards unflushed output when a body errors; returning Pending once
                // lets it flush, so the client really receives the bytes sent before the drop.
                tokio::task::yield_now().await;
                t.dropped = true;
                return Some((Err(io::Error::other("fault: drop_after")), t));
            }
            if let Some(line) = t.line.clone() {
                let shared = t.shared.clone();
                let changed = shared.faults_changed.notified();
                if let Some(dead) = line.dead() {
                    // Silent: breaks once its client is set again.
                    match dead {
                        Dead::Silent => changed.await,
                        Dead::Cut => tokio::task::yield_now().await,
                    }
                    t.dropped = true;
                    return Some((Err(io::Error::other("fault: gone")), t));
                }
            }
            if let Some(at) = t.stall_at.filter(|at| t.pos >= *at) {
                if t.stall_lifts {
                    t.shared.unstalled(at).await;
                } else {
                    std::future::pending::<()>().await;
                }
                t.stall_at = None;
            }
            if t.silent_at.is_some_and(|s| t.sent >= s) {
                // Flushed what was sent; then nothing, the connection open, until the client
                // drops it.
                std::future::pending::<()>().await;
            }
            let mut n = CHUNK.min(t.end - t.pos);
            if let Some(s) = t.silent_at {
                n = n.min(s - t.sent);
            }
            if let Some(at) = t.stall_at {
                n = n.min(at - t.pos);
            }
            if let Some(r) = t.rate.filter(|r| *r > 0) {
                n = n.min((r / 20).max(1024));
                let due = Duration::from_secs_f64((t.sent + n) as f64 / r as f64);
                tokio::time::sleep_until((t.started + due).into()).await;
            }
            if let Some(d) = t.drop_at {
                n = n.min(d - t.sent);
            }
            if let Some(line) = t.line.clone() {
                n = line.chunk(n);
                line.carry(n).await;
            }
            // The link's budget, over all its requests: what is left of it, at most; taken
            // before it is sent, so two requests never spend the same bytes.
            if let Some((served, limit)) = &t.budget {
                let before = served.fetch_add(n, Ordering::SeqCst);
                if before >= *limit {
                    served.fetch_sub(n, Ordering::SeqCst);
                    tokio::task::yield_now().await;
                    t.dropped = true;
                    return Some((Err(io::Error::other("fault: budget spent")), t));
                }
                let left = limit - before;
                if left < n {
                    served.fetch_sub(n - left, Ordering::SeqCst);
                    n = left;
                }
            }
            let mut buf = vec![0u8; n as usize];
            content::fill(t.seed, t.pos, &mut buf);
            if let Some(at) = t.corrupt_at.filter(|at| (t.pos..t.pos + n).contains(at)) {
                buf[(at - t.pos) as usize] ^= 0xff;
            }
            t.pos += n;
            t.sent += n;
            t.shared.sent_total.fetch_add(n, Ordering::SeqCst);
            if let Some(slot) = &t.slot {
                slot.used.sent_to.store(t.pos, Ordering::SeqCst);
            }
            Some((Ok(Bytes::from(buf)), t))
        })
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.slot.take();
        if let Some(mut entry) = self.entry.take() {
            entry.bytes_sent = self.sent;
            let outcome = if self.dropped {
                "dropped"
            } else if self.sent == entry.body_len {
                "complete"
            } else {
                "aborted"
            };
            let status = entry.status;
            self.shared.record(entry, status, outcome);
        }
    }
}
