//! The wrong secrets each address sent lately: one that tries many different ones waits before
//! any of its secrets is looked at again. A program that keeps sending its old secret (AriaNg
//! asks several times a second) tries one only, and is never made to wait.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The different wrong secrets an address may send within [`WINDOW`].
pub(super) const MOST: usize = 10;

/// How long they count, from the first.
pub(super) const WINDOW: Duration = Duration::from_secs(60);

/// The addresses remembered (a local network's; the oldest makes room).
const ADDRESSES: usize = 512;

/// What one address sent: since when, and its wrong secrets (hashed, never kept).
struct Wrong {
    since: Instant,
    secrets: HashSet<u64>,
}

/// Every address's wrong secrets.
#[derive(Default)]
pub struct Tries {
    wrong: Mutex<HashMap<IpAddr, Wrong>>,
    hasher: RandomState,
}

impl Tries {
    /// Whether the `token` that `from` sent at `now` is the `secret`. None sent is no try; after
    /// [`MOST`] wrong ones even the right one waits (being let in would tell it is the one).
    pub fn right(&self, from: IpAddr, token: Option<&str>, secret: &str, now: Instant) -> bool {
        let Some(token) = token else { return false };
        let mut wrong = self.wrong.lock().unwrap_or_else(|e| e.into_inner());
        wrong.retain(|_, w| now.saturating_duration_since(w.since) < WINDOW);
        if wrong.get(&from).is_some_and(|w| w.secrets.len() >= MOST) {
            return false;
        }
        if same(token, secret) {
            return true;
        }
        if wrong.len() >= ADDRESSES
            && !wrong.contains_key(&from)
            && let Some(oldest) = wrong.iter().min_by_key(|(_, w)| w.since).map(|(a, _)| *a)
        {
            wrong.remove(&oldest);
        }
        let w = wrong.entry(from).or_insert_with(|| Wrong {
            since: now,
            secrets: HashSet::new(),
        });
        if w.secrets.insert(self.hasher.hash_one(token)) && w.secrets.len() == MOST {
            tracing::warn!("aria2 endpoint: {from} tried {MOST} wrong secrets: it waits a minute");
        }
        false
    }
}

/// The same secret, compared in a time that doesn't tell how much of it matched.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    #[test]
    fn an_address_guessing_waits_a_minute() {
        let t = Tries::default();
        let now = Instant::now();
        assert!(t.right(HERE, Some("s3cret"), "s3cret", now));
        for n in 0..MOST {
            assert!(!t.right(HERE, Some(&format!("guess {n}")), "s3cret", now));
        }
        assert!(
            !t.right(HERE, Some("s3cret"), "s3cret", now),
            "the right one waits too: it isn't told"
        );
        let other = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20));
        assert!(t.right(other, Some("s3cret"), "s3cret", now));
        assert!(t.right(HERE, Some("s3cret"), "s3cret", now + WINDOW));
    }

    /// A program with the secret of before, asking again and again: let in at once with the new
    /// one.
    #[test]
    fn an_old_secret_sent_again_is_one_try() {
        let t = Tries::default();
        let now = Instant::now();
        for _ in 0..1000 {
            assert!(!t.right(HERE, Some("old"), "s3cret", now));
            assert!(!t.right(HERE, None, "s3cret", now));
        }
        assert!(t.right(HERE, Some("s3cret"), "s3cret", now));
    }
}
