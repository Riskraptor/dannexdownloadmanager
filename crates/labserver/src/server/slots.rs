//! A client's `max_conns` slots: held by a response while it is sent, or by a test.

use super::*;

/// A `max_conns` slot held by a test ([`LabServer::hold_slot`]), given back when dropped.
pub struct SlotHold {
    pub(super) _slot: ActiveSlot,
}

/// What holds a slot: how far its response has been sent ([`Held`]).
#[derive(Default)]
pub(super) struct SlotUse {
    from: AtomicU64,
    pub(super) sent_to: AtomicU64,
}

impl SlotUse {
    pub(super) fn held(&self) -> Held {
        Held {
            from: self.from.load(Ordering::SeqCst),
            sent_to: self.sent_to.load(Ordering::SeqCst),
        }
    }
}

/// Releases a client's concurrent-response slot (for `max_conns`) when dropped.
pub(super) struct ActiveSlot {
    shared: Arc<Shared>,
    ip: IpAddr,
    pub(super) used: Arc<SlotUse>,
}

impl ActiveSlot {
    /// Take one of `ip`'s slots, however many it has.
    pub(super) fn take(shared: &Arc<Shared>, ip: IpAddr) -> Self {
        let mut active = shared.active.lock().unwrap();
        Self::take_locked(shared, active.entry(ip).or_default(), ip)
    }

    pub(super) fn take_locked(
        shared: &Arc<Shared>,
        slots: &mut Vec<Arc<SlotUse>>,
        ip: IpAddr,
    ) -> Self {
        let used = Arc::new(SlotUse::default());
        slots.push(used.clone());
        ActiveSlot {
            shared: shared.clone(),
            ip,
            used,
        }
    }

    /// The response holding the slot begins at file offset `at`.
    pub(super) fn begins(&self, at: u64) {
        self.used.from.store(at, Ordering::SeqCst);
        self.used.sent_to.store(at, Ordering::SeqCst);
    }
}

impl Drop for ActiveSlot {
    fn drop(&mut self) {
        let mut active = self.shared.active.lock().unwrap();
        if let Some(slots) = active.get_mut(&self.ip) {
            slots.retain(|u| !Arc::ptr_eq(u, &self.used));
        }
    }
}
