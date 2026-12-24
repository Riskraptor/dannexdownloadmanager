//! A piece the server doesn't have any more (404, 410) though it still has the others: asked for
//! once more a little later, then left out, the video kept without its few seconds rather than
//! lost whole. The first piece is never left out (nothing would play without it), nor is an init
//! section, nor more than a few: so many gone are a stream that isn't there any more.

use super::fetch::ask;
use super::*;
use std::collections::BTreeSet;

/// The most left out one after another.
const IN_A_ROW: usize = 3;
/// How often a piece waits for the server to say whether it still has the others.
const ASKED: u8 = 10;
/// How far from a missing piece one that came is looked for, to ask the server about.
const NEAR: usize = 200;

/// The most left out of `n` pieces: one in a hundred, and of a short stream one in ten, up to
/// three.
fn most(n: usize) -> usize {
    (n / 100).max(n.div_ceil(10).min(IN_A_ROW))
}

/// The pieces the server doesn't have: how often each was found so, and those left out.
#[derive(Default)]
pub(super) struct Gone {
    found: HashMap<usize, u8>,
    asked: HashMap<usize, u8>,
    out: BTreeSet<usize>,
}

impl Gone {
    pub(super) fn left_out(&self) -> BTreeSet<usize> {
        self.out.clone()
    }

    /// Whether piece `i` of `pieces` may be left out, beside those that are.
    fn may(&self, i: usize, pieces: &[Piece]) -> bool {
        let before = (0..i).rev().take_while(|k| self.out.contains(k)).count();
        let after = (i + 1..pieces.len())
            .take_while(|k| self.out.contains(k))
            .count();
        before + after < IN_A_ROW && self.out.len() < most(pieces.len())
    }

    /// How long what is missing of `pieces` is, in milliseconds. None: its list doesn't say.
    pub(super) fn long(&self, pieces: &[Piece]) -> Option<u64> {
        let ms = |i: &usize| pieces.get(*i).and_then(|p| p.ms);
        self.out.iter().map(|i| ms(i).map(u64::from)).sum()
    }

    /// What is missing of `pieces`, for the log: how long in all, and where. None: nothing.
    pub(super) fn said(&self, pieces: &[Piece]) -> Option<String> {
        let first = *self.out.first()?;
        let long = self.long(pieces);
        let what = match long {
            Some(ms) if ms > 0 => format!("{:.0} s of the video are missing", {
                (ms as f64 / 1000.0).max(1.0)
            }),
            _ => "a little of the video is missing".to_owned(),
        };
        // Where each gap starts: its time, when every piece before it says its own.
        let mut gaps = Vec::new();
        for i in &self.out {
            if i.checked_sub(1).is_some_and(|b| self.out.contains(&b)) {
                continue;
            }
            let before: u64 = pieces[..*i]
                .iter()
                .filter_map(|p| p.ms)
                .map(u64::from)
                .sum();
            gaps.push(match long {
                Some(_) => crate::playlist::clock(before as f64 / 1000.0),
                None => format!("piece {}", i + 1),
            });
        }
        let more = gaps.len().saturating_sub(5);
        gaps.truncate(5);
        let mut at = gaps.join(", ");
        if more > 0 {
            at += &format!(" and {more} more");
        }
        let n = pieces.len();
        Some(match self.out.len() {
            1 => format!(
                "{what}, at {at}: its server doesn't have piece {} of {n} any more",
                first + 1
            ),
            k => format!("{what}, at {at}: its server doesn't have {k} of its {n} pieces any more"),
        })
    }
}

/// The server said piece `i` isn't there (`e`). Ok(true): it has the others still, so the piece is
/// to be asked for once more, or is left out now. Ok(false): the others aren't there either (their
/// addresses died), or the stream is nothing without this one. Err: too many are missing.
pub(super) async fn gone(run: &Run, i: usize, e: &str) -> Result<bool, PieceError> {
    let other = {
        let pieces = run.pieces.lock().unwrap();
        let have = run.have.lock().unwrap();
        // An init section says no length, where the others do.
        let init = pieces[i].ms.is_none() && pieces.iter().any(|p| p.ms.is_some());
        if i == 0 || init {
            return Ok(false);
        }
        (i.saturating_sub(NEAR)..i)
            .rev()
            .chain(i + 1..pieces.len().min(i + NEAR))
            .find(|&k| have[k].is_some_and(|len| len > 0))
            .map(|k| pieces[k].clone())
    };
    // None came yet: the first one says whether the stream is there at all, this one waits.
    let Some(other) = other else {
        return Ok(later(run, i));
    };
    // One byte of it.
    let start = other.range.map_or(0, |(start, _)| start);
    match ask(run, &other.url, Some((start, 1)), "the piece").await {
        Ok(_) => {}
        Err(PieceError::Stopped) => return Err(PieceError::Stopped),
        Err(PieceError::Network(_) | PieceError::Server(..)) => {
            return Ok(later(run, i));
        }
        Err(_) => return Ok(false),
    }
    let n = run.pieces.lock().unwrap().len();
    {
        let mut q = run.queue.lock().unwrap();
        let found = q.gone.found.entry(i).or_default();
        *found += 1;
        if *found < 2 {
            // A server may not have it yet, or not this once.
            drop(q);
            run.again(i, backoff(run, 2));
            return Ok(true);
        }
        let pieces = run.pieces.lock().unwrap();
        if !q.gone.may(i, &pieces) {
            return Err(PieceError::Final(format!(
                "piece {}: {e}, and too many others are missing too",
                i + 1
            )));
        }
        q.gone.out.insert(i);
    }
    run.shared.each.lock().unwrap()[i] = (0, Some(0));
    run.shared.whole.fetch_add(1, Ordering::Relaxed);
    run.shared.note(format!(
        "Piece {} of {n}: {e}; the server still has the others: going on without it",
        i + 1
    ));
    Ok(true)
}

/// Nothing learnt of the others: piece `i` asked for again later, and they after it, a few times.
/// True while it is.
fn later(run: &Run, i: usize) -> bool {
    let asked = {
        let mut q = run.queue.lock().unwrap();
        let n = q.gone.asked.entry(i).or_default();
        *n += 1;
        *n
    };
    if asked > ASKED {
        return false;
    }
    run.again(i, backoff(run, u32::from(asked)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(n: usize, ms: Option<u32>) -> Vec<Piece> {
        (0..n)
            .map(|i| Piece {
                url: Url::parse(&format!("https://cdn.example/{i}.ts")).unwrap(),
                range: None,
                key: None,
                ms,
            })
            .collect()
    }

    fn out(of: &[usize]) -> Gone {
        Gone {
            out: of.iter().copied().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_few_pieces_may_be_left_out_and_no_more() {
        let short = pieces(40, Some(6000));
        assert!(out(&[]).may(5, &short));
        assert!(out(&[4, 6]).may(5, &short));
        assert!(!out(&[3, 4, 6]).may(5, &short), "four in a row");
        assert!(!out(&[10, 20, 30]).may(5, &short), "more than three of 40");
        // A stream of a few pieces isn't kept as a hole with a few seconds around it.
        let clip = pieces(5, Some(6000));
        assert!(out(&[]).may(3, &clip));
        assert!(!out(&[1]).may(3, &clip), "two of five");
        let long = pieces(1000, Some(6000));
        assert!(out(&[10, 20, 30]).may(5, &long));
        let ten: Vec<usize> = (1..=10).map(|i| i * 50).collect();
        assert!(!out(&ten).may(5, &long), "more than one in a hundred");
    }

    #[test]
    fn what_is_missing_is_said_with_its_time() {
        let p = pieces(40, Some(6000));
        assert_eq!(out(&[]).said(&p), None);
        assert_eq!(out(&[11, 12, 20]).long(&p), Some(18_000));
        assert_eq!(out(&[11]).long(&pieces(40, None)), None);
        assert_eq!(
            out(&[11]).said(&p).unwrap(),
            "6 s of the video are missing, at 1:06: its server doesn't have piece 12 of 40 any more"
        );
        assert_eq!(
            out(&[11, 12, 20]).said(&p).unwrap(),
            "18 s of the video are missing, at 1:06, 2:00: its server doesn't have 3 of its 40 pieces any more"
        );
        // A list that says no times (DASH's).
        assert_eq!(
            out(&[11]).said(&pieces(40, None)).unwrap(),
            "a little of the video is missing, at piece 12: its server doesn't have piece 12 of 40 any more"
        );
    }
}
