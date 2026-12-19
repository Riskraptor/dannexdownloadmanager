//! The stream's file written as its pieces come: those whole from the first one on go into it in
//! order, [`BATCH`] by [`BATCH`], and their own files away. So a long stream is there as its last
//! piece comes instead of being copied once more then, and never takes its size twice on the disk.
//! It waits in the pieces' folder, with how long each piece in it is: a stop, or a crash in the
//! middle of a batch, goes on from what the disk surely has.

use super::*;
use std::collections::BTreeSet;
use std::io::{Seek, SeekFrom};

/// How much goes into the file at once: each time it is flushed to the disk.
pub const BATCH: u64 = 32 << 20;

/// The file, and what is known of it, in the pieces' folder.
const FILE: &str = "joined";
const STATE: &str = "joined.json";

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Joined {
    /// How long each piece in it is, in order (one left out of the video: 0).
    lengths: Vec<u64>,
}

impl Joined {
    /// What an earlier run joined in `dir`, of a list of `n` pieces. Nothing when its file is
    /// shorter than it says (cut off by something else): it is begun again.
    pub(super) fn in_folder(dir: &Path, n: usize) -> Joined {
        let read = || {
            let text = std::fs::read(dir.join(STATE)).ok()?;
            let it: Joined = serde_json::from_slice(&text).ok()?;
            let there = std::fs::metadata(dir.join(FILE)).ok()?.len();
            (it.lengths.len() <= n && it.size()? <= there).then_some(it)
        };
        read().unwrap_or_default()
    }

    pub(super) fn lengths(&self) -> &[u64] {
        &self.lengths
    }

    fn size(&self) -> Option<u64> {
        self.lengths
            .iter()
            .try_fold(0u64, |sum, l| sum.checked_add(*l))
    }

    /// The pieces of `dir` up to `to` (not itself) put behind those in the file, but for those
    /// `left_out`; their own files go once the disk has them in it. On an error nothing is lost:
    /// the file is as long as it was the next time.
    pub(super) fn add(
        &mut self,
        dir: &Path,
        to: usize,
        left_out: &BTreeSet<usize>,
    ) -> std::io::Result<()> {
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(FILE))?;
        // What a batch cut short left behind the end goes.
        let end = self.size().unwrap_or(0);
        out.set_len(end)?;
        out.seek(SeekFrom::Start(end))?;
        let from = self.lengths.len();
        let mut lengths = self.lengths.clone();
        for i in from..to {
            lengths.push(match left_out.contains(&i) {
                true => 0,
                false => std::io::copy(&mut std::fs::File::open(piece_file(dir, i))?, &mut out)?,
            });
        }
        out.sync_data()?;
        let new = Joined { lengths };
        craft_atomic::atomic_write(&dir.join(STATE), &serde_json::to_vec(&new)?)?;
        *self = new;
        for i in from..to {
            let _ = std::fs::remove_file(piece_file(dir, i));
        }
        Ok(())
    }

    /// The rest of `dir`'s `n` pieces, but those `left_out`, put into the file, the file put in
    /// place as `path` and the folder removed. Its size.
    pub(super) fn finish(
        mut self,
        dir: &Path,
        n: usize,
        left_out: &BTreeSet<usize>,
        path: &Path,
        batch: u64,
    ) -> std::io::Result<u64> {
        while self.lengths.len() < n {
            let (mut to, mut size) = (self.lengths.len(), 0);
            while to < n && size < batch {
                size += std::fs::metadata(piece_file(dir, to)).map_or(0, |m| m.len());
                to += 1;
            }
            self.add(dir, to, left_out)?;
        }
        // A rename, or a checked copy from a temporary folder on another drive.
        mdm_engine::naming::place_file(&dir.join(FILE), path, &|| false, &|_, _| {})?;
        let _ = std::fs::remove_dir_all(dir);
        mdm_engine::naming::tidy_folder_of(dir);
        Ok(self.size().unwrap_or(0))
    }
}

/// A piece came whole: once those from the file's end on make a batch, they go into it, while the
/// other connections go on. One at a time; a failure (no room left) is the end's to say.
pub(super) async fn go_on(run: &Run) {
    let Ok(mut joined) = run.joined.try_lock() else {
        return;
    };
    let to = {
        let have = run.have.lock().unwrap();
        let (mut to, mut size) = (joined.lengths.len(), 0);
        // (A piece left out, at the end: an earlier run may be given it after all.)
        while let Some(Some(len)) = have.get(to) {
            size += len;
            to += 1;
        }
        if size < run.batch {
            return;
        }
        to
    };
    let (mut it, dir) = (std::mem::take(&mut *joined), run.dir.clone());
    let added = tokio::task::spawn_blocking(move || {
        let _ = it.add(&dir, to, &BTreeSet::new());
        it
    });
    *joined = match added.await {
        Ok(it) => it,
        Err(_) => Joined::in_folder(&run.dir, to),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(dir: &Path, of: std::ops::Range<usize>) {
        for i in of {
            std::fs::write(piece_file(dir, i), [b'a' + i as u8; 3]).unwrap();
        }
    }

    const NONE: BTreeSet<usize> = BTreeSet::new();

    /// A stop after some pieces, then the rest: the file is what all of them make, each piece on
    /// the disk once.
    #[test]
    fn the_file_grows_with_its_pieces() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("v.ddm.pieces");
        std::fs::create_dir(&dir).unwrap();
        pieces(&dir, 0..4);
        let mut j = Joined::in_folder(&dir, 6);
        j.add(&dir, 2, &NONE).unwrap();
        assert!(!piece_file(&dir, 0).exists() && !piece_file(&dir, 1).exists());
        assert!(piece_file(&dir, 2).exists());
        let j = Joined::in_folder(&dir, 6);
        assert_eq!(j.lengths(), [3, 3]);
        pieces(&dir, 4..5);
        // The last one isn't on its server.
        let path = t.path().join("v.ts");
        assert_eq!(j.finish(&dir, 6, &[5].into(), &path, 4).unwrap(), 15);
        assert_eq!(std::fs::read(&path).unwrap(), b"aaabbbcccdddeee");
        assert!(!dir.exists());
    }

    /// Cut off in the middle of a batch: what the file has too much goes, its pieces are there.
    #[test]
    fn a_batch_cut_short_is_put_in_again() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        pieces(dir, 0..3);
        let mut j = Joined::default();
        j.add(dir, 1, &NONE).unwrap();
        let mut half = std::fs::read(dir.join(FILE)).unwrap();
        half.extend_from_slice(b"bb");
        std::fs::write(dir.join(FILE), half).unwrap();
        let mut j = Joined::in_folder(dir, 3);
        j.add(dir, 3, &NONE).unwrap();
        assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), b"aaabbbccc");
        // One missing: nothing is lost of what is there.
        assert!(j.add(dir, 4, &NONE).is_err());
        assert_eq!(Joined::in_folder(dir, 4).lengths(), [3, 3, 3]);
    }

    /// The file shorter than was said of it, or a list of fewer pieces: begun again.
    #[test]
    fn a_file_that_lost_its_end_is_begun_again() {
        let t = tempfile::tempdir().unwrap();
        pieces(t.path(), 0..2);
        Joined::default().add(t.path(), 2, &NONE).unwrap();
        assert_eq!(Joined::in_folder(t.path(), 2).lengths().len(), 2);
        assert!(Joined::in_folder(t.path(), 1).lengths().is_empty());
        std::fs::write(t.path().join(FILE), b"aaab").unwrap();
        assert!(Joined::in_folder(t.path(), 2).lengths().is_empty());
    }
}
