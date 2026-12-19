//! A helper's output, read while it runs and a little after. What a helper started (the program
//! its launcher runs, an ffmpeg) may keep the output open long after the helper itself ended: a
//! reading that waited for the output's end waited as long as that ran, the video saved and
//! still shown as downloading.

use super::*;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};

/// How long a helper's output is still read once the helper itself has ended: its last lines are
/// in the pipe already, and come at once even on a busy computer.
pub const AFTER_END: Duration = Duration::from_secs(2);
/// How often it is asked whether the helper has ended.
const ASKED_EVERY: Duration = Duration::from_millis(100);
/// How much is read at a time, and how many of those wait to be taken (the helper waits then, as
/// it did on the pipe).
const CHUNK: usize = 32 << 10;
const WAITING: usize = 64;

/// The output of a helper, to be read to its end: the end of the output, or [`AFTER_END`] after
/// the helper ended while something else still holds the output open.
pub struct Reading<F> {
    chunks: Receiver<Vec<u8>>,
    chunk: std::io::Cursor<Vec<u8>>,
    ended: F,
    asked: Instant,
    since: Option<Instant>,
    /// How many chunks are still taken once it is over: those that had come by then.
    left: usize,
}

/// `out`, a helper's output, as a [`Reading`]; `ended` says whether the helper has ended.
///
/// Its thread ends with the output, at the latest when everything the helper started is ended
/// ([`Spawned`] dropped).
pub fn reading<F: FnMut() -> bool>(mut out: impl Read + Send + 'static, ended: F) -> Reading<F> {
    let (tx, chunks) = sync_channel(WAITING);
    std::thread::spawn(move || {
        loop {
            let mut chunk = vec![0; CHUNK];
            match out.read(&mut chunk) {
                Ok(0) => return,
                Ok(n) => {
                    chunk.truncate(n);
                    // Nobody reads any more.
                    if tx.send(chunk).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    });
    Reading {
        chunks,
        chunk: Default::default(),
        ended,
        asked: Instant::now(),
        since: None,
        left: WAITING,
    }
}

impl<F: FnMut() -> bool> Reading<F> {
    /// The helper ended [`AFTER_END`] ago.
    fn over(&mut self) -> bool {
        if self.since.is_none() && self.asked.elapsed() >= ASKED_EVERY {
            self.asked = Instant::now();
            if (self.ended)() {
                self.since = Some(Instant::now());
            }
        }
        self.since.is_some_and(|t| t.elapsed() >= AFTER_END)
    }
}

impl<F: FnMut() -> bool> Read for Reading<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let n = self.chunk.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            if self.over() {
                // What had come by then is read all the same (a computer too busy to have
                // taken it earlier).
                match self.chunks.try_recv() {
                    Ok(chunk) if self.left > 0 => {
                        self.left -= 1;
                        self.chunk = std::io::Cursor::new(chunk);
                        continue;
                    }
                    _ => return Ok(0),
                }
            }
            match self.chunks.recv_timeout(ASKED_EVERY) {
                Ok(chunk) => self.chunk = std::io::Cursor::new(chunk),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
    }
}

/// A helper kept where others can end it.
pub type Kept = Arc<Mutex<Option<Spawned>>>;

/// Whether the helper in `kept` has ended (or was taken away to be ended), for [`reading`].
pub fn has_ended(kept: &Kept) -> impl FnMut() -> bool + Send + use<> {
    let kept = kept.clone();
    move || {
        kept.lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            .is_none_or(|s| !matches!(s.child.try_wait(), Ok(None)))
    }
}
