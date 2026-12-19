//! A video that came as fragments (fMP4: an HLS or DASH stream's own pieces, one after another)
//! keeps no list of its pictures, so players can't move about in it, or show how long it is. It
//! is written once more as an ordinary MP4, its index at its start, nothing encoded again: what
//! yt-dlp does for transport streams and YouTube's sound only, and DDM's own join for a picture
//! and its sound.

use super::*;

/// The most of an MP4's parts looked at: the first fragment comes within the first few.
const LOOKED_AT: usize = 64;

/// Whether `file` is an MP4 made of fragments (`moof` among its parts).
pub(crate) fn fragmented(file: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(file) else {
        return false;
    };
    let mut at = 0u64;
    for _ in 0..LOOKED_AT {
        let mut head = [0u8; 16];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut head[..8]).is_err() {
            return false;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            // To the file's end.
            0 => return &head[4..8] == b"moof",
            1 => {
                if f.read_exact(&mut head[8..]).is_err() {
                    return false;
                }
                u64::from_be_bytes(head[8..].try_into().unwrap_or_default())
            }
            n => u64::from(n),
        };
        if &head[4..8] == b"moof" {
            return true;
        }
        // Not an MP4's part: nothing is that short.
        if size < 8 {
            return false;
        }
        let Some(next) = at.checked_add(size) else {
            return false;
        };
        at = next;
    }
    false
}

/// `file` given its index, when it is made of fragments and `ffmpeg` is there. Anything that
/// goes wrong (no room for a second copy, a `stop`) leaves it as it came: it plays all the same.
pub(crate) fn with_index(file: &Path, ffmpeg: Option<&Path>, stop: &AtomicBool) {
    let Some(ffmpeg) = ffmpeg.filter(|_| fragmented(file)) else {
        return;
    };
    let t = Instant::now();
    let mut cmd = ffmpeg_on(ffmpeg);
    cmd.arg("-i")
        .arg(file)
        // Every picture, sound and subtitle of it (timed data has no place in an MP4).
        .args(["-map", "0", "-dn", "-ignore_unknown", "-c", "copy"])
        .args(["-movflags", "+faststart", "-f", "mp4"]);
    match rewritten(file, cmd, stop) {
        Ok(()) => tracing::info!("video: given its index in {} ms", t.elapsed().as_millis()),
        Err(why) => tracing::warn!("video: kept without an index: {why}"),
    }
}

/// `file` written once more by `cmd` (ffmpeg, all but the name it writes to), the copy taking its
/// place once it is whole. Why not, else: `file` is then as it was.
pub(super) fn rewritten(
    file: &Path,
    mut cmd: std::process::Command,
    stop: &AtomicBool,
) -> Result<(), String> {
    let temp = temp_of(file);
    cmd.arg(&temp);
    let made = match proc::output_until(cmd, "ffmpeg", Duration::from_secs(3600), Some(stop)) {
        Ok(_) if holds_all(&temp, file) => std::fs::rename(&temp, file)
            .map_err(|e| format!("it couldn't take the file's place: {e}")),
        Ok(_) => Err("it came out shorter".to_owned()),
        Err(e) => Err(e.to_string()),
    };
    if made.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    made
}

/// Whether `made` can hold all of `file`: copied as it is, only the fragments' own words go, a
/// few bytes in a hundred. (How long a file of fragments is, nothing says before it is whole.)
fn holds_all(made: &Path, file: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let (made, file) = (len(made), len(file));
    made > 0 && made >= file / 5 * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &[u8; 4], body: usize) -> Vec<u8> {
        let mut v = u32::try_from(8 + body).unwrap().to_be_bytes().to_vec();
        v.extend(kind);
        v.resize(8 + body, 0);
        v
    }

    #[test]
    fn fragments_are_told_from_an_ordinary_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = |parts: &[Vec<u8>]| {
            let f = dir.path().join("v.mp4");
            std::fs::write(&f, parts.concat()).unwrap();
            fragmented(&f)
        };
        let (ftyp, moov, mdat) = (part(b"ftyp", 16), part(b"moov", 90), part(b"mdat", 300));
        let moof = part(b"moof", 40);
        assert!(!file(&[ftyp.clone(), moov.clone(), mdat.clone()]));
        assert!(!file(&[ftyp.clone(), mdat.clone(), moov.clone()]));
        assert!(file(&[ftyp, moov, part(b"sidx", 20), moof, mdat.clone()]));
        // A large part says its size in 64 bits.
        let mut large = vec![0, 0, 0, 1];
        large.extend(b"mdat");
        large.extend(24u64.to_be_bytes());
        large.extend([0; 8]);
        assert!(file(&[large, part(b"moof", 8)]));
        // Anything else: never, and never for ever.
        assert!(!file(&[vec![0x47; 400]]));
        assert!(!file(&[vec![]]));
        assert!(!file(&[vec![0, 0, 0, 2, b'f', b'r', b'e', b'e']]));
        let mut huge = vec![0, 0, 0, 1];
        huge.extend(b"mdat");
        huge.extend(u64::MAX.to_be_bytes());
        assert!(!file(&[part(b"ftyp", 8), huge]));
        assert!(!fragmented(&dir.path().join("none.mp4")));
    }

    #[test]
    fn a_copy_much_smaller_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let of = |name: &str, len: usize| {
            let f = dir.path().join(name);
            std::fs::write(&f, vec![1; len]).unwrap();
            f
        };
        let file = of("v.mp4", 10_000);
        assert!(holds_all(&of("a", 9_600), &file));
        assert!(!holds_all(&of("b", 5_000), &file));
        assert!(!holds_all(&of("c", 0), &of("d", 0)));
        assert!(!holds_all(&dir.path().join("none"), &file));
    }

    /// Without the program that does it, or with one that fails, the file stays as it came.
    #[test]
    fn a_file_that_cant_be_written_again_stays() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("v.mp4");
        let bytes = [part(b"ftyp", 16), part(b"moof", 40), part(b"mdat", 9)].concat();
        std::fs::write(&f, &bytes).unwrap();
        let stop = AtomicBool::new(false);
        with_index(&f, None, &stop);
        with_index(&f, Some(&dir.path().join("no-such-program")), &stop);
        assert_eq!(std::fs::read(&f).unwrap(), bytes);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
