//! How each file coming from a phone is going, moment by moment, so the app never shows one that
//! looks stuck: waiting for the phone to start, receiving (how far, how fast, how long left, over
//! the local network or from anywhere, directly or through a relay), stalled (no bytes for a
//! while, and since when: the app says why that is likely and that it goes on by itself), being
//! checked, saved; or refused by its checksum (sent again). What is kept across restarts is
//! `crate::uploads`'; this is what this run saw (speed, the last byte, the path), and the
//! SHA-256 of what came in order, so a finished file is checked without reading it again.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sha2::Digest;

use crate::uploads::Upload;

/// No bytes for this long: stalled (the app says so, and why that is likely).
pub const STALL: Duration = Duration::from_secs(15);
/// The speed is measured over this long.
const WINDOW: Duration = Duration::from_secs(4);
/// One speed sample at most this often.
const SAMPLE: Duration = Duration::from_millis(100);

/// How the phone's requests reach the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The same network (Wi-Fi or cable): straight to the computer.
    Local,
    /// From anywhere, straight between the two (a hole punched through both routers).
    Direct,
    /// From anywhere, through a relay (it only passes encrypted data along).
    Relay,
}

impl Via {
    /// As `UploadStatus.via` says it.
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Local => "local",
            Via::Direct => "direct",
            Via::Relay => "relay",
        }
    }

    pub fn parse(s: &str) -> Option<Via> {
        match s {
            "local" => Some(Via::Local),
            "direct" => Some(Via::Direct),
            "relay" => Some(Via::Relay),
            _ => None,
        }
    }
}

/// Where a file from a phone is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The person at the computer is asked whether to take it (very large, or a nearly full
    /// drive); the phone waits.
    Asking,
    /// Started; its first bytes haven't come yet.
    Waiting,
    /// Its bytes are coming.
    Receiving,
    /// No bytes for this long (since its last one, or since it started). What came is kept:
    /// it goes on by itself when the phone sends again.
    Stalled(Duration),
    /// Every byte came: its checksum is being checked and it takes its name.
    Checking,
    /// In place, in the list.
    Saved,
    /// It came whole but its checksum isn't the phone's: what came was dropped, and the phone
    /// sends it again (shown until its bytes come again).
    Mismatch,
}

/// One file from a phone, as the app shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct UploadView {
    pub id: String,
    /// The device's id and its name as paired.
    pub device: String,
    pub device_name: String,
    pub name: String,
    /// The folder it is in (a folder sent as a folder).
    pub folder: Option<String>,
    /// The files sent with it (the phone's id for them), and how many.
    pub batch: Option<String>,
    pub batch_files: Option<u32>,
    pub size: u64,
    /// The bytes that came.
    pub have: u64,
    /// Bytes a second now (0 while nothing moves).
    pub rate: u64,
    /// Seconds left at that speed.
    pub left: Option<u64>,
    /// How its last bytes came (None: none this run).
    pub via: Option<Via>,
    pub stage: Stage,
    /// Where it goes (not there before it is saved).
    pub dest: PathBuf,
    /// When it was started or last moved, Unix seconds.
    pub at: u64,
    /// Once saved: its SHA-256, and whether it was checked against the phone's own.
    pub sha256: Option<String>,
    pub verified: bool,
}

/// What this run saw of one upload.
#[derive(Default)]
struct Live {
    started: Option<Instant>,
    /// When its last bytes came.
    last: Option<Instant>,
    /// (when, bytes counted by then): the speed's samples, the last [`WINDOW`] and one before.
    samples: VecDeque<(Instant, u64)>,
    counted: u64,
    via: Option<Via>,
    checking: bool,
    mismatch: bool,
    /// The SHA-256 of its first `hashed` bytes, as they came in order (None: read from the
    /// disk once whole: they came out of order, again, or before a restart).
    hasher: Option<sha2::Sha256>,
    hashed: u64,
    /// Bytes of the pieces coming now, not yet kept with the upload (a piece is kept once it
    /// ends): shown as come meanwhile, so a long piece moves the bar as it goes.
    pending: u64,
}

/// What this run saw of each upload (the remote control holds one).
#[derive(Default)]
pub struct Tracker {
    live: HashMap<String, Live>,
}

impl Tracker {
    /// Upload `id` was started or taken up again (`fresh`: nothing of it came before, so its
    /// SHA-256 is made as its bytes come).
    pub fn begin(&mut self, id: &str, fresh: bool, now: Instant) {
        let l = self.live.entry(id.to_owned()).or_default();
        l.started.get_or_insert(now);
        if fresh && l.hashed == 0 {
            l.hasher = Some(sha2::Sha256::new());
        }
    }

    /// Its requests came this way.
    pub fn via(&mut self, id: &str, via: Via) {
        self.live.entry(id.to_owned()).or_default().via = Some(via);
    }

    /// `bytes` of upload `id` came, written at `pos`.
    pub fn came(&mut self, id: &str, pos: u64, bytes: &[u8], now: Instant) {
        let l = self.live.entry(id.to_owned()).or_default();
        l.started.get_or_insert(now);
        l.last = Some(now);
        l.mismatch = false;
        l.counted += bytes.len() as u64;
        l.pending += bytes.len() as u64;
        if l.samples.back().is_none_or(|(t, _)| now - *t >= SAMPLE) {
            l.samples.push_back((now, l.counted));
        }
        while l.samples.len() > 1 && now - l.samples[1].0 >= WINDOW {
            l.samples.pop_front();
        }
        // In order: hashed as it comes. Bytes again below what was hashed may differ from the
        // first ones (the phone's file changed): read from the disk at the end instead.
        if pos == l.hashed {
            if let Some(h) = &mut l.hasher {
                h.update(bytes);
                l.hashed += bytes.len() as u64;
            }
        } else if pos < l.hashed {
            l.hasher = None;
            l.hashed = 0;
        }
    }

    /// `n` bytes of a piece of upload `id` are kept with it now (its piece ended).
    pub fn recorded(&mut self, id: &str, n: u64) {
        if let Some(l) = self.live.get_mut(id) {
            l.pending = l.pending.saturating_sub(n);
        }
    }

    /// It is being checked (or no longer).
    pub fn checking(&mut self, id: &str, on: bool) {
        self.live.entry(id.to_owned()).or_default().checking = on;
    }

    /// Its checksum differed: everything comes again.
    pub fn mismatch(&mut self, id: &str) {
        let l = self.live.entry(id.to_owned()).or_default();
        l.mismatch = true;
        l.checking = false;
        l.pending = 0;
        l.hasher = Some(sha2::Sha256::new());
        l.hashed = 0;
    }

    /// The SHA-256 of what came in order so far, and how far (the rest is read from the disk).
    pub fn take_hash(&mut self, id: &str) -> (sha2::Sha256, u64) {
        match self.live.get_mut(id) {
            Some(l) => match l.hasher.take() {
                Some(h) => (h, std::mem::take(&mut l.hashed)),
                None => (sha2::Sha256::new(), 0),
            },
            None => (sha2::Sha256::new(), 0),
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.live.remove(id);
    }

    /// Bytes a second of upload `id` now.
    fn rate(l: &Live, now: Instant) -> u64 {
        let Some(&(t0, b0)) = l.samples.front() else {
            return 0;
        };
        let dt = now.saturating_duration_since(t0);
        if dt < Duration::from_millis(300) || l.last.is_none_or(|t| now - t >= STALL) {
            return 0;
        }
        ((l.counted - b0) as f64 / dt.as_secs_f64()) as u64
    }

    /// How upload `u` is going now (`asking`: the person is asked whether to take it).
    pub fn view(&self, u: &Upload, asking: bool, now: Instant, unix_now: u64) -> UploadView {
        let l = self.live.get(&u.id);
        // What is kept, and what of the pieces coming now came already.
        let have = (u.have_bytes() + l.map_or(0, |l| l.pending)).min(u.size);
        // Quiet since its last byte, or its start; one from before a restart, since `at`.
        let quiet = match l.and_then(|l| l.last.or(l.started)) {
            Some(t) => now.saturating_duration_since(t),
            None => Duration::from_secs(unix_now.saturating_sub(u.at)),
        };
        let rate = if u.complete {
            0
        } else {
            l.map_or(0, |l| Tracker::rate(l, now))
        };
        let stage = stage(
            u.complete,
            l.is_some_and(|l| l.checking),
            l.is_some_and(|l| l.mismatch),
            asking,
            have,
            quiet,
        );
        UploadView {
            id: u.id.clone(),
            device: u.device.clone(),
            device_name: u.device_name.clone(),
            name: u.name.clone(),
            folder: u.folder.clone(),
            batch: u.batch.clone(),
            batch_files: u.batch_files,
            size: u.size,
            have: if u.complete { u.size } else { have },
            rate,
            left: (rate > 0 && !u.complete).then(|| u.size.saturating_sub(have) / rate),
            via: l.and_then(|l| l.via),
            stage,
            dest: u.dest.clone(),
            at: u.at,
            sha256: u.got.clone(),
            verified: u.complete && u.sha256.is_some() && u.sha256 == u.got,
        }
    }
}

/// Where an upload is, from what is known of it: whole, being checked, its checksum refused,
/// the person asked, the bytes that came, and how long nothing came.
pub fn stage(
    complete: bool,
    checking: bool,
    mismatch: bool,
    asking: bool,
    have: u64,
    quiet: Duration,
) -> Stage {
    if complete {
        Stage::Saved
    } else if checking {
        Stage::Checking
    } else if asking {
        Stage::Asking
    } else if quiet >= STALL {
        Stage::Stalled(quiet)
    } else if mismatch && have == 0 {
        Stage::Mismatch
    } else if have == 0 {
        Stage::Waiting
    } else {
        Stage::Receiving
    }
}

/// The SHA-256 of `path`'s bytes from `from` on, added to `h` (what came in order is hashed
/// already): lowercase hex. Read in 1 MiB blocks, so memory stays flat.
pub fn finish_hash(
    mut h: sha2::Sha256,
    path: &std::path::Path,
    from: u64,
) -> std::io::Result<String> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(path)?;
    f.seek(std::io::SeekFrom::Start(from))?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(size: u64, have: Vec<(u64, u64)>) -> Upload {
        Upload {
            id: "u".into(),
            device: "d".into(),
            device_name: "Pixel".into(),
            name: "clip.mp4".into(),
            size,
            have,
            at: 1_000,
            ..Default::default()
        }
    }

    /// Every stage, from what is known.
    #[test]
    fn each_moment_is_named() {
        let s = Duration::from_secs;
        assert_eq!(stage(false, false, false, false, 0, s(1)), Stage::Waiting);
        assert_eq!(
            stage(false, false, false, false, 10, s(1)),
            Stage::Receiving
        );
        assert_eq!(
            stage(false, false, false, false, 10, s(40)),
            Stage::Stalled(s(40))
        );
        assert_eq!(
            stage(false, false, false, false, 0, s(20)),
            Stage::Stalled(s(20)),
            "never started: stalled too"
        );
        assert_eq!(stage(false, false, false, true, 0, s(90)), Stage::Asking);
        assert_eq!(stage(false, true, false, false, 10, s(90)), Stage::Checking);
        assert_eq!(stage(false, false, true, false, 0, s(2)), Stage::Mismatch);
        assert_eq!(stage(false, false, true, false, 5, s(2)), Stage::Receiving);
        assert_eq!(stage(true, true, false, true, 10, s(900)), Stage::Saved);
    }

    /// Speed, time left and the path from the bytes as they come; stalled once they stop.
    #[test]
    fn speed_and_time_left_follow_the_bytes() {
        let mut t = Tracker::default();
        let start = Instant::now();
        t.begin("u", true, start);
        t.via("u", Via::Relay);
        let u = upload(10_000_000, vec![]);
        let v = t.view(&u, false, start, 1_000);
        assert_eq!((v.stage, v.rate, v.left), (Stage::Waiting, 0, None));
        // 1 MB a second for 2 s.
        let chunk = vec![0u8; 100_000];
        for k in 0..20u64 {
            t.came(
                "u",
                k * 100_000,
                &chunk,
                start + Duration::from_millis(100 * (k + 1)),
            );
        }
        let now = start + Duration::from_millis(2000);
        // The piece still coming: what came of it counts.
        let u = upload(10_000_000, vec![]);
        let v = t.view(&u, false, now, 1_002);
        assert_eq!(v.stage, Stage::Receiving);
        assert!((900_000..=1_100_000).contains(&v.rate), "{}", v.rate);
        assert!((7..=9).contains(&v.left.unwrap()), "{:?}", v.left);
        assert_eq!(v.via, Some(Via::Relay));
        assert_eq!(v.have, 2_000_000);
        // A piece still coming counts as it comes; once it ends it is kept with the upload.
        let mid = upload(10_000_000, vec![]);
        assert_eq!(t.view(&mid, false, now, 1_002).have, 2_000_000);
        t.recorded("u", 2_000_000);
        assert_eq!(
            t.view(&mid, false, now, 1_002).have,
            0,
            "kept elsewhere now"
        );
        // Nothing for 20 s: stalled, no speed.
        let later = now + Duration::from_secs(20);
        let v = t.view(&u, false, later, 1_022);
        assert!(
            matches!(v.stage, Stage::Stalled(d) if d >= STALL),
            "{:?}",
            v.stage
        );
        assert_eq!((v.rate, v.left), (0, None));
    }

    /// One from before a restart: how long since it last moved, from what was kept.
    #[test]
    fn one_from_before_a_restart_is_stalled_since_it_last_moved() {
        let t = Tracker::default();
        let u = upload(100, vec![(0, 50)]);
        let v = t.view(&u, false, Instant::now(), 1_300);
        assert_eq!(v.stage, Stage::Stalled(Duration::from_secs(300)));
        assert_eq!(v.via, None);
    }

    /// In order, the checksum is made as the bytes come; out of order or sent again below what
    /// was hashed, it is read from the disk at the end. Either way the same.
    #[test]
    fn the_checksum_is_made_as_bytes_come() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &data).unwrap();
        let want = hex::encode(sha2::Sha256::digest(&data));
        let now = Instant::now();
        // In order, the last part not hashed yet (read at the end).
        let mut t = Tracker::default();
        t.begin("a", true, now);
        t.came("a", 0, &data[..100_000], now);
        t.came("a", 100_000, &data[100_000..200_000], now);
        t.came("a", 250_000, &data[250_000..], now);
        let (h, from) = t.take_hash("a");
        assert_eq!(from, 200_000, "hashed in order as it came");
        assert_eq!(finish_hash(h, &file, from).unwrap(), want);
        // Sent again below: from the disk, from the start.
        let mut t = Tracker::default();
        t.begin("b", true, now);
        t.came("b", 0, &data[..100_000], now);
        t.came("b", 50_000, &data[50_000..150_000], now);
        let (h, from) = t.take_hash("b");
        assert_eq!(from, 0);
        assert_eq!(finish_hash(h, &file, from).unwrap(), want);
        // Taken up after a restart (not fresh): from the disk.
        let mut t = Tracker::default();
        t.begin("c", false, now);
        t.came("c", 0, &data[..10], now);
        assert_eq!(t.take_hash("c").1, 0);
        // A mismatch: everything again, hashed afresh.
        t.mismatch("c");
        let mut u = upload(300_000, vec![]);
        u.id = "c".into();
        assert_eq!(t.view(&u, false, now, 1_000).stage, Stage::Mismatch);
        t.came("c", 0, &data, now);
        let (h, from) = t.take_hash("c");
        assert_eq!(from, 300_000);
        assert_eq!(finish_hash(h, &file, from).unwrap(), want);
    }

    /// Saved: whole, its checksum, and whether it was the phone's.
    #[test]
    fn a_saved_file_says_whether_it_was_checked() {
        let t = Tracker::default();
        let mut u = upload(10, vec![(0, 10)]);
        u.complete = true;
        u.got = Some("ab".into());
        let v = t.view(&u, false, Instant::now(), 1_000);
        assert_eq!((v.stage, v.verified), (Stage::Saved, false));
        u.sha256 = Some("ab".into());
        assert!(t.view(&u, false, Instant::now(), 1_000).verified);
        assert_eq!(Via::parse(Via::Direct.as_str()), Some(Via::Direct));
    }
}
