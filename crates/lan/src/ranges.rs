//! The parts of a file a DDM holds, as it tells them: `0-1048575,2097152-3145727` (each range's
//! first and last byte, as HTTP writes them), in order; and the one range a request asks for.

/// The most ranges told at once: a download's written parts, merged, are few (one per
/// connection's segment); more is a peer gone wrong.
pub const MOST: usize = 4096;

/// `ranges` (`[from, to)`) as told.
pub fn format(ranges: &[(u64, u64)]) -> String {
    ranges
        .iter()
        .filter(|(a, b)| b > a)
        .take(MOST)
        .map(|(a, b)| format!("{a}-{}", b - 1))
        .collect::<Vec<_>>()
        .join(",")
}

/// Ranges as told, for a file of `size` bytes, as `[from, to)`: in order, merged. None when
/// anything is wrong (out of the file, backwards, too many): a peer that says that is not used.
pub fn parse(text: &str, size: u64) -> Option<Vec<(u64, u64)>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Vec::new());
    }
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (k, part) in text.split(',').enumerate() {
        if k >= MOST {
            return None;
        }
        let (a, b) = part.trim().split_once('-')?;
        let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
        if b < a || b >= size {
            return None;
        }
        out.push((a, b + 1));
    }
    out.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(out.len());
    for (a, b) in out {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    Some(merged)
}

/// Whether `ranges` hold all of `[from, to)`.
pub fn covers(ranges: &[(u64, u64)], from: u64, to: u64) -> bool {
    ranges.iter().any(|&(a, b)| a <= from && to <= b)
}

/// The bytes `ranges` hold.
pub fn total(ranges: &[(u64, u64)]) -> u64 {
    ranges.iter().map(|(a, b)| b - a).sum()
}

/// A request's `Range` header (`bytes=a-b`, `bytes=a-`, one range only) for a file of `size`
/// bytes, as `[from, to)`. None: no range (the whole file), Some(Err): one that can't be served.
pub fn requested(header: Option<&str>, size: u64) -> Option<Result<(u64, u64), ()>> {
    let h = header?.trim();
    let Some(spec) = h.strip_prefix("bytes=") else {
        return Some(Err(()));
    };
    if spec.contains(',') {
        return Some(Err(()));
    }
    let Some((a, b)) = spec.split_once('-') else {
        return Some(Err(()));
    };
    let range = match (a.trim().parse::<u64>(), b.trim()) {
        (Ok(a), "") => (a < size).then_some((a, size)),
        // The last byte asked for may be any number (`bytes=0-18446744073709551615`): no
        // arithmetic on it may overflow.
        (Ok(a), b) => b
            .parse::<u64>()
            .ok()
            .filter(|b| *b >= a && a < size)
            .map(|b| (a, b.saturating_add(1).min(size))),
        // A suffix (`bytes=-500`): the last bytes.
        (Err(_), b) if a.trim().is_empty() => b
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .map(|n| (size.saturating_sub(n), size)),
        _ => None,
    };
    Some(range.ok_or(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn told_and_read_back() {
        let r = vec![(0, 1 << 20), (2 << 20, 3 << 20)];
        let text = format(&r);
        assert_eq!(text, "0-1048575,2097152-3145727");
        assert_eq!(parse(&text, 4 << 20), Some(r));
        assert_eq!(parse("", 10), Some(Vec::new()));
        // Out of order and touching: merged.
        assert_eq!(parse("10-19,0-9,30-39", 100), Some(vec![(0, 20), (30, 40)]));
    }

    #[test]
    fn a_wrong_answer_is_refused() {
        assert_eq!(parse("0-100", 100), None, "past the end");
        assert_eq!(parse("9-1", 100), None, "backwards");
        assert_eq!(parse("a-b", 100), None);
        let many = (0..MOST + 1)
            .map(|i| format!("{}-{}", i * 2, i * 2))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(parse(&many, 1 << 30), None, "too many");
    }

    #[test]
    fn what_a_request_asks_for() {
        assert_eq!(requested(None, 100), None);
        assert_eq!(requested(Some("bytes=0-9"), 100), Some(Ok((0, 10))));
        assert_eq!(requested(Some("bytes=90-"), 100), Some(Ok((90, 100))));
        assert_eq!(requested(Some("bytes=90-200"), 100), Some(Ok((90, 100))));
        assert_eq!(requested(Some("bytes=-10"), 100), Some(Ok((90, 100))));
        assert_eq!(requested(Some("bytes=100-"), 100), Some(Err(())));
        assert_eq!(requested(Some("bytes=0-1,5-6"), 100), Some(Err(())));
        assert_eq!(requested(Some("items=0-1"), 100), Some(Err(())));
        // The largest numbers: no overflow (a panic in a debug build, a huge length in a
        // release one).
        assert_eq!(
            requested(Some("bytes=0-18446744073709551615"), 100),
            Some(Ok((0, 100)))
        );
        assert_eq!(
            requested(Some("bytes=18446744073709551615-"), 100),
            Some(Err(()))
        );
        assert_eq!(
            requested(Some("bytes=-18446744073709551615"), 100),
            Some(Ok((0, 100)))
        );
        assert!(covers(&[(0, 10), (20, 30)], 20, 30));
        assert!(!covers(&[(0, 10), (20, 30)], 5, 25));
        assert_eq!(total(&[(0, 10), (20, 30)]), 20);
    }
}
