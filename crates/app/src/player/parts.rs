//! Which parts of a torrent's file are on the disk, from the torrent's pieces: the seek bar's
//! lower layer (what plays at once when the person goes there).

/// The most parts said: closer ones are joined first (a file come in a thousand scattered pieces
/// draws as well with the widest gaps alone).
const MOST: usize = 60;

/// The parts of a file (its first byte at `offset` of the torrent, `size` long) whose pieces are
/// all there, each from and to 0..1 of it, in order.
pub(super) fn there(pieces: &[bool], piece: u64, offset: u64, size: u64) -> Vec<(f64, f64)> {
    if size == 0 || piece == 0 {
        return Vec::new();
    }
    let first = (offset / piece) as usize;
    let last = ((offset + size - 1) / piece) as usize;
    let mut out: Vec<(u64, u64)> = Vec::new();
    for at in first..=last.min(pieces.len().saturating_sub(1)) {
        if !pieces.get(at).copied().unwrap_or(false) {
            continue;
        }
        // The piece's bytes inside the file.
        let from = (at as u64 * piece).max(offset) - offset;
        let to = ((at as u64 + 1) * piece).min(offset + size) - offset;
        match out.last_mut() {
            Some(l) if l.1 == from => l.1 = to,
            _ => out.push((from, to)),
        }
    }
    of(out, size)
}

/// The parts `out` (`[from, to)` in bytes, in order) of a file of `size` bytes, each from and to
/// 0..1 of it.
pub(super) fn of(mut out: Vec<(u64, u64)>, size: u64) -> Vec<(f64, f64)> {
    if size == 0 {
        return Vec::new();
    }
    while out.len() > MOST {
        // The narrowest gap goes: what it hides is the smallest.
        let Some(at) = (1..out.len()).min_by_key(|&i| out[i].0 - out[i - 1].1) else {
            break;
        };
        out[at - 1].1 = out[at].1;
        out.remove(at);
    }
    out.into_iter()
        .map(|(a, b)| (a as f64 / size as f64, b as f64 / size as f64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_parts_from_the_torrents_pieces() {
        // Pieces of 10; the file is bytes 15..55: half of piece 1 to half of piece 5.
        let p = [true, true, false, true, true, true, true];
        assert_eq!(there(&p, 10, 15, 40), [(0.0, 0.125), (0.375, 1.0)]);
        assert_eq!(there(&[false; 7], 10, 15, 40), []);
        assert_eq!(there(&[true; 7], 10, 15, 40), [(0.0, 1.0)]);
        // Not read yet, an empty file.
        assert_eq!(there(&[], 10, 15, 40), []);
        assert_eq!(there(&p, 10, 15, 0), []);
        assert_eq!(there(&p, 0, 15, 40), []);
    }

    #[test]
    fn many_scattered_pieces_are_said_in_few_parts() {
        let p: Vec<bool> = (0..2000).map(|i| i % 2 == 0 || i > 1500).collect();
        let parts = there(&p, 1, 0, 2000);
        assert_eq!(parts.len(), MOST);
        assert!(parts.windows(2).all(|w| w[0].1 < w[1].0), "{parts:?}");
        assert_eq!(parts.last().unwrap().1, 1.0);
    }
}
