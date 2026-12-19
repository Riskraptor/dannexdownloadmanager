//! How many connections a download may open, changed while it runs (`Download::set_connections`).
//! More: they are opened beside those there, and share what is left. Fewer: those that bring the
//! least write what they hold and end, and the others take over what they had left. Nothing that
//! came is asked for again, and the download never stops for it.

use std::sync::atomic::AtomicU32;

use super::*;

/// The number a running download has of its own, and the connections told to end for it.
pub(super) struct Number {
    /// What the person chose while it ran; 0: what its options say.
    chosen: AtomicU32,
    /// The most the service its link is from takes (`Options::unlocker`), whatever is chosen.
    most: AtomicU32,
    /// Chosen anew.
    pub(super) changed: tokio::sync::Notify,
    leaving: Mutex<HashSet<WorkerId>>,
}

impl Default for Number {
    fn default() -> Self {
        Number {
            chosen: AtomicU32::new(0),
            most: AtomicU32::new(u32::MAX),
            changed: Default::default(),
            leaving: Default::default(),
        }
    }
}

impl Number {
    pub(super) fn choose(&self, n: u32) {
        let n = n.clamp(1, MAX_CONNECTIONS_UNLOCKED);
        self.chosen.store(n, Ordering::Relaxed);
        self.changed.notify_one();
    }

    pub(super) fn at_most(&self, n: u32) {
        self.most.store(n.max(1), Ordering::Relaxed);
    }

    /// The connections a download with `opts` may open now.
    pub(super) fn of(&self, opts: &Options) -> u32 {
        let n = match self.chosen.load(Ordering::Relaxed) {
            0 => opts.connections(),
            n => n,
        };
        n.min(self.most.load(Ordering::Relaxed))
    }

    /// A round of connections starts (a repair's is a new one): none was told to end yet.
    pub(super) fn begin(&self) {
        self.leaving.lock().unwrap().clear();
    }

    /// These end as soon as they have written what they hold.
    pub(super) fn leave(&self, ids: impl IntoIterator<Item = WorkerId>) {
        self.leaving.lock().unwrap().extend(ids);
    }

    /// How many were told to end and haven't yet.
    pub(super) fn leaving(&self) -> u32 {
        self.leaving.lock().unwrap().len() as u32
    }

    /// Connection `id` has ended.
    pub(super) fn ended(&self, id: WorkerId) {
        self.leaving.lock().unwrap().remove(&id);
    }
}

impl Ctx {
    /// The connections the download may open now, on each of its networks: its options', or what
    /// was chosen for it since.
    pub(super) fn connections(&self) -> u32 {
        self.shared.asked.of(&self.opts)
    }

    /// Whether connection `id` was told to end (fewer are wanted).
    pub(super) fn leaves(&self, id: WorkerId) -> bool {
        self.shared.asked.leaving.lock().unwrap().contains(&id)
    }

    /// Tells `n` connections to end. The first one stays while only its answer is known to bring
    /// the file (a server that hasn't shown it sends parts).
    pub(super) fn let_go(&self, n: u32) {
        let ranges = self.ranges.load(Ordering::SeqCst) == RANGES_YES;
        let gone = self.shared.asked.leaving.lock().unwrap().clone();
        let there: Vec<Busy> = {
            let v = self.shared.view.lock().unwrap();
            let over = |s: &ConnStatus| {
                use ConnStatus::*;
                matches!(s, Finished | Failed(_) | Retired { .. })
            };
            let running = v.connections.iter().filter(|c| !over(&c.status));
            running
                .filter(|c| !gone.contains(&c.id) && (ranges || c.id != 0))
                .map(|c| Busy {
                    id: c.id,
                    receives: matches!(c.status, ConnStatus::Receiving),
                    speed: c.speed,
                })
                .collect()
        };
        self.shared.asked.leave(least(there, n as usize));
    }
}

/// A connection as [`least`] weighs it.
#[derive(Clone, Copy, Debug)]
struct Busy {
    id: WorkerId,
    receives: bool,
    speed: u64,
}

/// The `n` connections of `there` that bring the least: those that receive nothing first, then
/// the slowest; the latest opened of equals.
fn least(mut there: Vec<Busy>, n: usize) -> Vec<WorkerId> {
    there.sort_by_key(|c| (c.receives, c.speed, std::cmp::Reverse(c.id)));
    there.iter().take(n).map(|c| c.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connections_that_bring_the_least_go() {
        let busy = |id, receives, speed| Busy {
            id,
            receives,
            speed,
        };
        let there = vec![
            busy(0, true, 900),
            busy(1, true, 100),
            busy(2, false, 0),
            busy(3, true, 900),
            busy(4, true, 0),
        ];
        assert_eq!(least(there.clone(), 0), Vec::<WorkerId>::new());
        assert_eq!(least(there.clone(), 2), [2, 4]);
        assert_eq!(least(there.clone(), 4), [2, 4, 1, 3]);
        assert_eq!(least(there, 9).len(), 5);
    }

    #[test]
    fn the_number_chosen_stays_within_what_the_link_takes() {
        let opts = Options {
            max_connections: 8,
            ..Options::default()
        };
        let n = Number::default();
        assert_eq!(n.of(&opts), 8);
        n.choose(500);
        assert_eq!(n.of(&opts), MAX_CONNECTIONS_UNLOCKED);
        n.at_most(4);
        assert_eq!(n.of(&opts), 4);
        n.choose(0);
        assert_eq!(n.of(&opts), 1, "never none");
    }
}
