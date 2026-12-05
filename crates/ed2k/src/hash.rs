//! eD2k's hash: the file in 9,728,000-byte parts, each hashed with MD4; a file of one part's hash
//! is that part's, a longer file's is the MD4 of its parts' hashes one after another.
//!
//! A file whose size is a whole number of parts has, as most clients count it, one more part
//! hash: that of an empty part after the last (the "red" hash). A few clients left it out (the
//! "blue" hash); both are taken when checking a file.

use std::io::Read;
use std::path::Path;

use md4::{Digest, Md4};

use crate::PART_SIZE;

/// An MD4 hash: a file's, a part's, a user's.
pub type Md4Hash = [u8; 16];

/// MD4 of `data`.
pub fn md4(data: &[u8]) -> Md4Hash {
    Md4::digest(data).into()
}

/// MD4 of nothing: the extra part hash of a file whose size is a whole number of parts.
pub fn empty() -> Md4Hash {
    md4(&[])
}

/// How many parts a file of `size` has (at least one).
pub fn part_count(size: u64) -> usize {
    size.div_ceil(PART_SIZE).max(1) as usize
}

/// Where part `i` of a file of `size` starts and ends (exclusive).
pub fn part_range(size: u64, i: usize) -> (u64, u64) {
    let start = i as u64 * PART_SIZE;
    (start, (start + PART_SIZE).min(size))
}

/// The hash of a file whose parts' hashes are `hashes`: one part's own hash, else MD4 of them all.
pub fn root_of(hashes: &[Md4Hash]) -> Md4Hash {
    match hashes {
        [one] => *one,
        many => {
            let mut h = Md4::new();
            for part in many {
                h.update(part);
            }
            h.finalize().into()
        }
    }
}

/// The parts' hashes of a file of `size` and hash `root`, from a peer's hash set (or a link's
/// `p=`): `part_count(size)` hashes when they make `root` (with or without the extra empty part's
/// hash), None when they don't.
pub fn check_hashset(root: &Md4Hash, size: u64, hashes: &[Md4Hash]) -> Option<Vec<Md4Hash>> {
    let n = part_count(size);
    if n == 1 {
        // One part: its hash is the file's; nobody sends a set for it.
        return (hashes.is_empty() || hashes == [*root]).then(|| vec![*root]);
    }
    let whole = size.is_multiple_of(PART_SIZE);
    let mut candidates: Vec<Vec<Md4Hash>> = vec![hashes.to_vec()];
    if whole && hashes.len() == n {
        let mut with_empty = hashes.to_vec();
        with_empty.push(empty());
        candidates.push(with_empty);
    }
    if whole && hashes.len() == n + 1 {
        candidates.push(hashes[..n].to_vec());
    }
    candidates
        .into_iter()
        .find(|c| c.len() >= n && root_of(c) == *root)
        .map(|c| c[..n].to_vec())
}

/// A file's hashes as read: its root hash as most clients make it, the other one when its size
/// is a whole number of parts, and each part's hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHash {
    pub root: Md4Hash,
    /// For a size that is a whole number of parts, the hash made without the extra empty part
    /// (clients differ on it; both name the file).
    pub other: Option<Md4Hash>,
    /// One per part (`part_count`), the extra empty one left out.
    pub parts: Vec<Md4Hash>,
}

impl FileHash {
    /// Whether the file is the one `hash` names.
    pub fn matches(&self, hash: &Md4Hash) -> bool {
        self.root == *hash || self.other.as_ref() == Some(hash)
    }
}

/// Hashes bytes as they come.
pub struct Hasher {
    part: Md4,
    in_part: u64,
    /// Every finished part's hash.
    hashes: Vec<Md4Hash>,
}

impl Default for Hasher {
    fn default() -> Self {
        Hasher {
            part: Md4::new(),
            in_part: 0,
            hashes: Vec::new(),
        }
    }
}

impl Hasher {
    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let room = (PART_SIZE - self.in_part) as usize;
            let take = room.min(data.len());
            self.part.update(&data[..take]);
            self.in_part += take as u64;
            data = &data[take..];
            if self.in_part == PART_SIZE {
                let done = std::mem::replace(&mut self.part, Md4::new());
                self.hashes.push(done.finalize().into());
                self.in_part = 0;
            }
        }
    }

    pub fn finish(mut self) -> FileHash {
        // The last part's hash: what is left, or nothing (the extra empty part of a size that is
        // a whole number of parts).
        let whole = self.in_part == 0 && !self.hashes.is_empty();
        self.hashes.push(self.part.finalize().into());
        let root = root_of(&self.hashes);
        let parts = if whole {
            self.hashes[..self.hashes.len() - 1].to_vec()
        } else {
            self.hashes.clone()
        };
        let other = whole.then(|| root_of(&parts));
        FileHash { root, other, parts }
    }
}

/// The hashes of the file at `path`, read in large blocks; `stop` ends it early (None).
pub fn hash_file(path: &Path, stop: &dyn Fn() -> bool) -> std::io::Result<Option<FileHash>> {
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut h = Hasher::default();
    loop {
        if stop() {
            return Ok(None);
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(Some(h.finish()))
}

/// The MD4 of `len` bytes of `file` from `start`.
pub fn hash_range(file: &std::fs::File, start: u64, len: u64) -> std::io::Result<Md4Hash> {
    use std::io::{Seek, SeekFrom};
    let mut f = file;
    f.seek(SeekFrom::Start(start))?;
    let mut left = len;
    let mut buf = vec![0u8; (1 << 20).min(len.max(1) as usize)];
    let mut h = Md4::new();
    while left > 0 {
        let want = (buf.len() as u64).min(left) as usize;
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the part file is shorter than the part",
            ));
        }
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(h.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(h: &Md4Hash) -> String {
        hex::encode(h)
    }

    #[test]
    fn md4_known_answers() {
        // RFC 1320's test suite.
        assert_eq!(hex(&md4(b"")), "31d6cfe0d16ae931b73c59d7e0c089c0");
        assert_eq!(hex(&md4(b"abc")), "a448017aaf21d8525fc10ae87aa6729d");
        assert_eq!(
            hex(&md4(b"message digest")),
            "d9130a8164549fe818874806e1c7014b"
        );
    }

    #[test]
    fn a_small_file_is_its_own_part() {
        let data = b"hello eD2k";
        let mut h = Hasher::default();
        h.update(&data[..3]);
        h.update(&data[3..]);
        let f = h.finish();
        assert_eq!(f.root, md4(data));
        assert_eq!(f.parts, vec![md4(data)]);
        assert_eq!(f.other, None);
        assert_eq!(part_count(data.len() as u64), 1);
    }

    fn data(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 % 251) as u8).collect()
    }

    #[test]
    fn several_parts_hash_their_hashes() {
        let len = PART_SIZE as usize * 2 + 1000;
        let d = data(len);
        let mut h = Hasher::default();
        for chunk in d.chunks(777_777) {
            h.update(chunk);
        }
        let f = h.finish();
        let p0 = md4(&d[..PART_SIZE as usize]);
        let p1 = md4(&d[PART_SIZE as usize..2 * PART_SIZE as usize]);
        let p2 = md4(&d[2 * PART_SIZE as usize..]);
        assert_eq!(f.parts, vec![p0, p1, p2]);
        let mut cat = Vec::new();
        for p in [p0, p1, p2] {
            cat.extend_from_slice(&p);
        }
        assert_eq!(f.root, md4(&cat));
        assert_eq!(f.other, None);
        assert_eq!(part_count(len as u64), 3);
        assert_eq!(part_range(len as u64, 2), (2 * PART_SIZE, len as u64));
        // A peer's set makes the root; a wrong one doesn't.
        assert_eq!(
            check_hashset(&f.root, len as u64, &f.parts),
            Some(f.parts.clone())
        );
        assert_eq!(check_hashset(&f.root, len as u64, &[p0, p2, p1]), None);
        assert_eq!(check_hashset(&f.root, len as u64, &[p0, p1]), None);
    }

    #[test]
    fn exactly_one_part_has_the_extra_empty_hash() {
        let d = data(PART_SIZE as usize);
        let mut h = Hasher::default();
        h.update(&d);
        let f = h.finish();
        let p0 = md4(&d);
        let mut cat = p0.to_vec();
        cat.extend_from_slice(&empty());
        assert_eq!(f.root, md4(&cat), "the red hash");
        assert_eq!(f.other, Some(p0), "the blue hash");
        assert_eq!(f.parts, vec![p0]);
        assert!(f.matches(&p0) && f.matches(&md4(&cat)));
        assert_eq!(part_count(PART_SIZE), 1);
    }

    #[test]
    fn whole_parts_sets_with_or_without_the_empty_hash() {
        let len = PART_SIZE as usize * 2;
        let d = data(len);
        let mut h = Hasher::default();
        h.update(&d);
        let f = h.finish();
        let red = f.root;
        let blue = f.other.unwrap();
        let with_empty = [f.parts[0], f.parts[1], empty()];
        for set in [&f.parts[..], &with_empty[..]] {
            assert_eq!(check_hashset(&red, len as u64, set), Some(f.parts.clone()));
            assert_eq!(check_hashset(&blue, len as u64, set), Some(f.parts.clone()));
        }
    }

    #[test]
    fn hashing_a_file_and_a_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        let d = data(PART_SIZE as usize + 5000);
        std::fs::write(&path, &d).unwrap();
        let f = hash_file(&path, &|| false).unwrap().unwrap();
        let mut h = Hasher::default();
        h.update(&d);
        assert_eq!(f, h.finish());
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(
            hash_range(&file, PART_SIZE, 5000).unwrap(),
            md4(&d[PART_SIZE as usize..])
        );
        assert!(hash_file(&path, &|| true).unwrap().is_none());
    }
}
