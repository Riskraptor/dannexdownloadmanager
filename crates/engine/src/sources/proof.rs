//! When another server's bytes may go into the file (pure rules, tested without a network).
//!
//! Its copy must be proven the same file as the main address's, and stay so:
//!
//! - **By hash.** A whole-file hash or piece hashes from an authority (the user, the main server's
//!   own answers, a Metalink or a published hash file from the project's own server, over https
//!   unless the main address itself is plain http) check every byte at the end; a piece or a
//!   file that fails is fetched again from the main server, the server that sent it left out.
//! - **By samples.** Without a hash: the same size, the same bytes as the main server at random
//!   places (two samples, asked of both), a server at least as safe as the main address (https
//!   when it is), and at the end the main server asked again for random windows of what each
//!   other server sent (`spot_windows`); any difference leaves that server out and its parts
//!   come again from the main server.
//!
//! A source that only serves bytes (another computer's DDM, a list nobody vouches for) says it
//! needs a hash (`Candidate::needs_hash`): it is used only by hash.

use rand::Rng;

/// What proves other servers' copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Basis {
    /// A whole-file hash or piece hashes.
    Hash,
    /// Samples compared with the main server, and spot checks at the end.
    Samples,
}

/// What a candidate's probe found (`probe`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Checked {
    /// The file's size as its answer gave it (`Content-Range`'s total); None: not said.
    pub(crate) total: Option<u64>,
    /// It answered with the range asked (206, the right start).
    pub(crate) ranged: bool,
    /// It sent a web page.
    pub(crate) web_page: bool,
    /// Its samples equal the main server's: None when they couldn't be compared (the main
    /// server didn't answer them).
    pub(crate) same_bytes: Option<bool>,
    /// Over https (where its redirects ended).
    pub(crate) https: bool,
}

/// Why a candidate isn't used, for the log; Ok: it may serve the file.
pub(crate) fn verdict(
    basis: Basis,
    size: u64,
    main_https: bool,
    needs_hash: bool,
    c: &Checked,
) -> Result<(), &'static str> {
    if !c.ranged {
        return Err("it doesn't send parts of the file");
    }
    if c.web_page {
        return Err("it sent a web page");
    }
    if c.total != Some(size) {
        return Err("its file has another size");
    }
    if c.same_bytes == Some(false) {
        return Err("it has another file (its bytes differ)");
    }
    match basis {
        Basis::Hash => Ok(()),
        Basis::Samples if needs_hash => Err("only with the file's hash"),
        Basis::Samples if main_https && !c.https => Err("not over https, as the main address is"),
        Basis::Samples if c.same_bytes.is_none() => Err("its bytes couldn't be compared"),
        Basis::Samples => Ok(()),
    }
}

/// Where `n` samples of `len` bytes are taken in a file of `size` bytes: random places, spread
/// over the file (one in each `n`th of it), so that a copy that differs anywhere much is caught
/// and the server can't know which bytes are looked at before it is asked.
pub(crate) fn sample_offsets(size: u64, len: u64, n: usize, rng: &mut impl Rng) -> Vec<u64> {
    if size == 0 || n == 0 {
        return Vec::new();
    }
    let len = len.min(size);
    let span = size - len;
    (0..n as u64)
        .map(|i| {
            let from = span * i / n as u64;
            let to = span * (i + 1) / n as u64;
            if to > from {
                rng.random_range(from..=to)
            } else {
                from
            }
        })
        .collect()
}

/// How many windows the end's spot check asks for `bytes` that another server sent: one per
/// `SPOT_EVERY`, at least 2, at most `SPOT_MOST`.
pub(crate) fn spot_count(bytes: u64) -> usize {
    (bytes / SPOT_EVERY).clamp(2, SPOT_MOST as u64) as usize
}

pub(crate) const SPOT_EVERY: u64 = 8 << 20;
pub(crate) const SPOT_MOST: usize = 8;

/// `n` windows of at most `len` bytes at random places inside `ranges` (what a server sent,
/// `[from, to)` each), each window inside one range.
pub(crate) fn spot_windows(
    ranges: &[(u64, u64)],
    n: usize,
    len: u64,
    rng: &mut impl Rng,
) -> Vec<(u64, u64)> {
    let total: u64 = ranges.iter().map(|(a, b)| b - a).sum();
    if total == 0 || n == 0 || len == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for _ in 0..n {
        // A byte chosen evenly over all the ranges, then the window around it in its range.
        let mut at = rng.random_range(0..total);
        for &(a, b) in ranges {
            let l = b - a;
            if at < l {
                let w = len.min(l);
                let start = (a + at).min(b - w);
                out.push((start, start + w));
                break;
            }
            at -= l;
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Ranges `[from, to)` merged where they touch or overlap, in order.
pub(crate) fn merged(mut ranges: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    ranges.retain(|(a, b)| b > a);
    ranges.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (a, b) in ranges {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn ok() -> Checked {
        Checked {
            total: Some(1000),
            ranged: true,
            web_page: false,
            same_bytes: Some(true),
            https: true,
        }
    }

    #[test]
    fn a_copy_must_be_the_same_file() {
        assert!(verdict(Basis::Samples, 1000, true, false, &ok()).is_ok());
        let other_size = Checked {
            total: Some(999),
            ..ok()
        };
        assert!(verdict(Basis::Hash, 1000, true, false, &other_size).is_err());
        let lying = Checked {
            same_bytes: Some(false),
            ..ok()
        };
        assert!(verdict(Basis::Samples, 1000, true, false, &lying).is_err());
        assert!(
            verdict(Basis::Hash, 1000, true, false, &lying).is_err(),
            "even with a hash"
        );
        let page = Checked {
            web_page: true,
            ..ok()
        };
        assert!(verdict(Basis::Hash, 1000, true, false, &page).is_err());
        let whole = Checked {
            ranged: false,
            ..ok()
        };
        assert!(verdict(Basis::Hash, 1000, true, false, &whole).is_err());
    }

    #[test]
    fn without_a_hash_only_as_safe_and_compared() {
        let plain = Checked {
            https: false,
            ..ok()
        };
        assert!(verdict(Basis::Samples, 1000, true, false, &plain).is_err());
        assert!(verdict(Basis::Samples, 1000, false, false, &plain).is_ok());
        assert!(verdict(Basis::Hash, 1000, true, false, &plain).is_ok());
        let unknown = Checked {
            same_bytes: None,
            ..ok()
        };
        assert!(verdict(Basis::Samples, 1000, true, false, &unknown).is_err());
        assert!(verdict(Basis::Hash, 1000, true, false, &unknown).is_ok());
        // A peer: by hash only.
        assert!(verdict(Basis::Samples, 1000, true, true, &ok()).is_err());
        assert!(verdict(Basis::Hash, 1000, true, true, &ok()).is_ok());
    }

    #[test]
    fn samples_are_spread_and_inside_the_file() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        for size in [1u64, 100, 32 << 10, 1 << 30] {
            let offs = sample_offsets(size, 32 << 10, 2, &mut rng);
            assert_eq!(offs.len(), 2);
            for o in &offs {
                assert!(o + (32u64 << 10).min(size) <= size);
            }
            if size > 1 << 20 {
                assert!(offs[0] <= size / 2 && offs[1] >= (size - (32 << 10)) / 2);
            }
        }
        assert!(sample_offsets(0, 10, 2, &mut rng).is_empty());
    }

    #[test]
    fn spot_windows_fall_inside_what_was_sent() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let ranges = [(0, 10), (1000, 5000), (9000, 9100)];
        let w = spot_windows(&ranges, 50, 64, &mut rng);
        assert!(!w.is_empty());
        for (a, b) in &w {
            assert!(
                ranges.iter().any(|(x, y)| x <= a && b <= y),
                "{a}..{b} outside"
            );
            assert!(b - a <= 64);
        }
        assert_eq!(spot_count(0), 2);
        assert_eq!(spot_count(40 << 20), 5);
        assert_eq!(spot_count(1 << 40), SPOT_MOST);
        assert_eq!(
            merged(vec![(5, 9), (0, 3), (3, 4), (8, 12), (20, 20)]),
            vec![(0, 4), (5, 12)]
        );
    }
}
