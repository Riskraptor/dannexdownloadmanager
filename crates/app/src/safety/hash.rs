//! A finished file's SHA-256, read from the disk at low priority: throttled while downloads
//! share the disk, cancelled at once when its download goes, and resumable (the hash's state at
//! a block boundary, [`Midstate`], is kept with the list: a hash that DDM's exit cut short goes
//! on from there at the next start, when the file is still the same).
//!
//! The compression is sha2's (with the processor's SHA extensions where it has them); the state
//! around it is kept here, so it can be saved.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// How much is read at a time (a whole number of blocks).
const CHUNK: usize = 1 << 20;

/// A hash cut short at a block boundary: the state after `done` bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Midstate {
    pub h: [u32; 8],
    pub done: u64,
}

/// The file a hash is of: its length and modification time (milliseconds since 1970). A
/// different stamp is a different file: its hash is made anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub len: u64,
    pub modified: i64,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Stamp> {
        let m = std::fs::metadata(path).ok()?;
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        Some(Stamp {
            len: m.len(),
            modified,
        })
    }
}

/// SHA-256 whose state can be taken at a block boundary and given back.
pub struct Sha256 {
    h: [u32; 8],
    done: u64,
    buf: [u8; 64],
    len: usize,
}

impl Default for Sha256 {
    fn default() -> Self {
        Sha256 {
            h: H0,
            done: 0,
            buf: [0; 64],
            len: 0,
        }
    }
}

impl Sha256 {
    pub fn resume(m: &Midstate) -> Self {
        Sha256 {
            h: m.h,
            done: m.done,
            ..Default::default()
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        if self.len > 0 {
            let take = (64 - self.len).min(data.len());
            self.buf[self.len..self.len + take].copy_from_slice(&data[..take]);
            self.len += take;
            data = &data[take..];
            if self.len < 64 {
                return;
            }
            sha2::block_api::compress256(&mut self.h, &[self.buf]);
            self.done += 64;
            self.len = 0;
        }
        let (blocks, rest) = data.as_chunks::<64>();
        if !blocks.is_empty() {
            sha2::block_api::compress256(&mut self.h, blocks);
            self.done += 64 * blocks.len() as u64;
        }
        self.buf[..rest.len()].copy_from_slice(rest);
        self.len = rest.len();
    }

    /// The state to go on from, when it is at a block boundary.
    pub fn midstate(&self) -> Option<Midstate> {
        (self.len == 0).then_some(Midstate {
            h: self.h,
            done: self.done,
        })
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = (self.done + self.len as u64) * 8;
        let mut tail = [0u8; 128];
        tail[..self.len].copy_from_slice(&self.buf[..self.len]);
        tail[self.len] = 0x80;
        let blocks = if self.len < 56 { 1 } else { 2 };
        tail[blocks * 64 - 8..blocks * 64].copy_from_slice(&bits.to_be_bytes());
        let (whole, _) = tail[..blocks * 64].as_chunks::<64>();
        sha2::block_api::compress256(&mut self.h, whole);
        let mut out = [0u8; 32];
        for (o, w) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.h) {
            o.copy_from_slice(&w.to_be_bytes());
        }
        out
    }
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `s` is a SHA-256 as hex.
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The most a hash reads per second while downloads run (0: as fast as the disk gives).
static CAP: AtomicU64 = AtomicU64::new(0);
/// While downloads run, the hashes leave the disk most of its speed.
pub const BUSY_CAP: u64 = 96 << 20;

pub fn set_cap(bytes_per_s: u64) {
    CAP.store(bytes_per_s, Ordering::Relaxed);
}

/// How a hash ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Done([u8; 32]),
    /// Cancelled: where it was, to go on from.
    Cut(Option<Midstate>),
}

/// Hash `path` from `resume` (when it fits the file), reading `CHUNK`s, at most `CAP` bytes a
/// second, stopping once `cancel` is set. `progress(done, total, state)` is called about ten
/// times a second; `state` is given every `SAVE_EVERY` or so, to keep.
pub fn file(
    path: &Path,
    resume: Option<&Midstate>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64, Option<Midstate>),
) -> std::io::Result<End> {
    const SAVE_EVERY: Duration = Duration::from_secs(5);
    let mut f = std::fs::File::open(path)?;
    let total = f.metadata()?.len();
    let mut h = match resume.filter(|m| m.done <= total && m.done % 64 == 0) {
        Some(m) => {
            use std::io::Seek;
            f.seek(std::io::SeekFrom::Start(m.done))?;
            Sha256::resume(m)
        }
        None => Sha256::default(),
    };
    let mut buf = vec![0u8; CHUNK];
    let (mut told, mut saved) = (Instant::now(), Instant::now());
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(End::Cut(h.midstate()));
        }
        let chunk_start = Instant::now();
        let n = read_full(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        let done = h.done + h.len as u64;
        if told.elapsed() >= Duration::from_millis(100) {
            let state = if saved.elapsed() >= SAVE_EVERY {
                saved = Instant::now();
                h.midstate()
            } else {
                None
            };
            progress(done, total, state);
            told = Instant::now();
        }
        // The cap, chunk by chunk (it changes as downloads start and end).
        let cap = CAP.load(Ordering::Relaxed);
        if cap > 0 {
            let due = Duration::from_secs_f64(n as f64 / cap as f64);
            let spent = chunk_start.elapsed();
            if due > spent {
                pause(due - spent, cancel);
            }
        }
    }
    Ok(End::Done(h.finish()))
}

/// Read until `buf` is full or the file ends.
fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Sleep `d`, waking for a cancel.
fn pause(d: Duration, cancel: &AtomicBool) {
    let end = Instant::now() + d;
    while !cancel.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= end {
            break;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(50)));
    }
}
