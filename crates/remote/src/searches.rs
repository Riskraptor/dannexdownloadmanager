//! A paired device's torrent searches, one at a time and the newest first. A phone searches as
//! its person types: each answer the app gives costs an index search, and they share the
//! index's one reader, so searches asked side by side only wait for one another. Here each
//! device has a lane: the app answers one of its searches at a time, the one asked last waits
//! for it, and an older one still waiting is answered `superseded` at once, never reaching the
//! app. A phone's number for its search (`n`, rising) puts a search that arrived late behind
//! the newer one it asked since, whatever order the network gave them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};

/// A lane unused this long forgets the phone's last number (an app started again counts anew).
const FORGET: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Lanes {
    lanes: Mutex<HashMap<String, Arc<Lane>>>,
}

struct Lane {
    /// One search at a time with the app.
    busy: Arc<Semaphore>,
    /// Told whenever a newer search comes.
    newer: Notify,
    order: Mutex<Order>,
}

#[derive(Default)]
struct Order {
    /// The newest search's ticket (each search takes the next as it comes).
    latest: u64,
    tickets: u64,
    /// The highest number a phone gave, and when a search last came.
    numbered: u64,
    at: Option<Instant>,
}

/// A search's turn: its place with the app, held until the app answered (or gave up).
pub(crate) enum Turn {
    Go(OwnedSemaphorePermit),
    /// A newer search of the same device came first.
    Superseded,
}

impl Lanes {
    fn lane(&self, device: &str) -> Arc<Lane> {
        self.lanes
            .lock()
            .unwrap()
            .entry(device.to_owned())
            .or_insert_with(|| {
                Arc::new(Lane {
                    busy: Arc::new(Semaphore::new(1)),
                    newer: Notify::new(),
                    order: Mutex::default(),
                })
            })
            .clone()
    }

    /// Wait for `device`'s search (its number `n`, when the phone gave one) to be the one the
    /// app answers next.
    pub(crate) async fn turn(&self, device: &str, n: Option<u64>) -> Turn {
        let lane = self.lane(device);
        let mine = {
            let mut o = lane.order.lock().unwrap();
            let now = Instant::now();
            if o.at.is_some_and(|t| now.duration_since(t) > FORGET) {
                o.numbered = 0;
            }
            o.at = Some(now);
            // Arrived after a newer one the same phone asked.
            if let Some(n) = n {
                if n < o.numbered {
                    return Turn::Superseded;
                }
                o.numbered = n;
            }
            o.tickets += 1;
            o.latest = o.tickets;
            o.tickets
        };
        lane.newer.notify_waiters();
        let still_newest = || lane.order.lock().unwrap().latest == mine;
        loop {
            let newer = lane.newer.notified();
            tokio::pin!(newer);
            newer.as_mut().enable();
            if !still_newest() {
                return Turn::Superseded;
            }
            tokio::select! {
                p = lane.busy.clone().acquire_owned() => {
                    let Ok(p) = p else { return Turn::Superseded };
                    return if still_newest() { Turn::Go(p) } else { Turn::Superseded };
                }
                _ = &mut newer => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(t: &Turn) -> bool {
        matches!(t, Turn::Go(_))
    }

    #[tokio::test]
    async fn one_at_a_time_and_the_newest_waits() {
        let lanes = Arc::new(Lanes::default());
        let first = lanes.turn("phone", None).await;
        assert!(go(&first), "nothing before it");
        // Two more while the first is with the app: the second gives way to the third.
        let l = lanes.clone();
        let second = tokio::spawn(async move { go(&l.turn("phone", None).await) });
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        let l = lanes.clone();
        let third = tokio::spawn(async move { l.turn("phone", None).await });
        assert!(!second.await.unwrap(), "superseded by the third");
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!third.is_finished(), "waits for the first");
        drop(first);
        assert!(go(&third.await.unwrap()));
        // Another device has its own lane.
        assert!(go(&lanes.turn("tablet", None).await));
    }

    #[tokio::test]
    async fn a_late_older_search_never_displaces_a_newer_one() {
        let lanes = Arc::new(Lanes::default());
        let held = lanes.turn("phone", Some(10)).await;
        assert!(go(&held));
        let l = lanes.clone();
        let newer = tokio::spawn(async move { go(&l.turn("phone", Some(12)).await) });
        tokio::time::sleep(Duration::from_millis(20)).await;
        // Number 11 came after 12: answered superseded, and 12 keeps its place.
        assert!(!go(&lanes.turn("phone", Some(11)).await));
        drop(held);
        assert!(newer.await.unwrap());
        // A phone that gives no number takes its turn as it comes.
        assert!(go(&lanes.turn("phone", None).await));
    }

    #[tokio::test]
    async fn a_search_dropped_while_waiting_frees_its_place() {
        let lanes = Arc::new(Lanes::default());
        let held = lanes.turn("phone", None).await;
        let l = lanes.clone();
        let waiting = tokio::spawn(async move { l.turn("phone", None).await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        // The phone gave up on it (its connection closed): the request's task is dropped.
        waiting.abort();
        let _ = waiting.await;
        drop(held);
        assert!(go(&lanes.turn("phone", None).await));
    }
}
