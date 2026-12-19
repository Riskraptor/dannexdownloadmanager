//! What the connections received and the disk hasn't taken yet: held in memory while the part
//! file is flushed (#361), and how much may wait for the disk before it is (`DiskPace`).

use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;

use super::*;

/// While the resume save flushes the part file to the disk (`Shared::flushing`), the connections
/// keep what they receive in memory, at most this much for all of DDM's downloads together,
/// instead of waiting on the disk (#361): on NTFS a file's writes wait for its flush, whatever
/// their handle (measured: 8 connections' writes held for each whole flush, 3-10 s on a slow
/// disk).
const FLUSH_HOLD_MAX: u64 = 256 << 20;

/// A write that keeps a connection waiting this long says the disk can't keep up.
pub(super) const SLOW_DISK: Duration = Duration::from_millis(500);

/// The bytes all downloads hold now.
static HELD: AtomicU64 = AtomicU64::new(0);

/// Bytes a connection received and claimed, not yet written: in blocks of `BATCH`. In one
/// growing buffer they took up to twice their length in memory, all of it copied each time it
/// grew.
pub(super) struct Waiting {
    blocks: Vec<Vec<u8>>,
    len: u64,
    shared: Arc<Shared>,
}

impl Waiting {
    pub(super) fn new(shared: &Arc<Shared>) -> Waiting {
        Waiting {
            blocks: Vec::new(),
            len: 0,
            shared: shared.clone(),
        }
    }

    pub(super) fn len(&self) -> u64 {
        self.len
    }

    pub(super) fn push(&mut self, mut data: &[u8]) {
        let n = data.len() as u64;
        self.len += n;
        self.shared.held.fetch_add(n, Ordering::Relaxed);
        HELD.fetch_add(n, Ordering::Relaxed);
        while !data.is_empty() {
            if self.blocks.last().is_none_or(|b| b.len() >= BATCH) {
                self.blocks.push(Vec::with_capacity(BATCH));
            }
            let block = self.blocks.last_mut().expect("pushed");
            let n = data.len().min(BATCH - block.len());
            block.extend_from_slice(&data[..n]);
            data = &data[n..];
        }
    }

    /// Whether it may grow while the disk is busy: a share of `FLUSH_HOLD_MAX` each, for the
    /// `most` connections the download may have.
    pub(super) fn may_grow(&self, most: u32) -> bool {
        self.len < FLUSH_HOLD_MAX / u64::from(most.max(1))
            && HELD.load(Ordering::Relaxed) < FLUSH_HOLD_MAX
    }

    /// Write it into `file` at `at`, each block freed as it is written; once `stop` is
    /// cancelled, only the block under way. How much of it is written.
    pub(super) fn write(
        &mut self,
        file: &File,
        at: u64,
        stop: &CancellationToken,
    ) -> io::Result<u64> {
        let mut written = 0;
        for block in self.blocks.drain(..) {
            if written > 0 && stop.is_cancelled() {
                break;
            }
            write_all_at(file, at + written, &block)?;
            written += block.len() as u64;
        }
        Ok(written)
    }
}

/// However a connection ends, what it held is no longer held.
impl Drop for Waiting {
    fn drop(&mut self) {
        self.shared.held.fetch_sub(self.len, Ordering::Relaxed);
        HELD.fetch_sub(self.len, Ordering::Relaxed);
    }
}

/// A flush should take about this long at most.
const FLUSH_OVER: f64 = 1.0;

/// The part file is never flushed sooner than after this many bytes for the disk's pace alone.
const BEHIND_LEAST: u64 = 16 << 20;

/// What the disk is taken to write a second before a flush was measured: a hard disk's pace, or
/// a busy one's when the download's first save already took `BUSY_START`.
const GUESS: f64 = (64 << 20) as f64;
const GUESS_BUSY: f64 = (16 << 20) as f64;
const BUSY_START: Duration = Duration::from_millis(300);

/// How fast the disk takes the part file, learnt from its flushes. Bytes written to a file wait
/// in the system's memory; the flush then takes as long as the disk needs for them. Left to pile
/// up for a minute on a fast line, they took a hard disk most of the next minute, the connections
/// standing still meanwhile. So the file is flushed as soon as about a second's work for the disk
/// waits (`most_waiting`), unless a flush takes its time whatever its size (a network share, a
/// virus scanner): then often is worse (`flush_gap`).
#[derive(Clone, Debug, Default)]
pub(super) struct DiskPace {
    busy: bool,
    /// The last flush of each size (by powers of two): its bytes, and how long it took.
    seen: BTreeMap<u32, (u64, Duration)>,
}

impl DiskPace {
    /// The download's first save, before any data, took `took`.
    pub(super) fn started(&mut self, took: Duration) {
        self.busy = took >= BUSY_START;
    }

    /// A flush of `bytes` took `took`.
    pub(super) fn flushed(&mut self, bytes: u64, took: Duration) {
        if bytes > 0 {
            self.seen.insert(bytes.ilog2(), (bytes, took));
        }
    }

    /// Bytes a second; None when more bytes take it no longer.
    fn rate(&self) -> Option<f64> {
        let n = self.seen.len() as f64;
        let points = || {
            let v = self.seen.values();
            v.map(|(bytes, took)| (*bytes as f64, took.as_secs_f64()))
        };
        match self.seen.len() {
            0 if self.busy => Some(GUESS_BUSY),
            0 => Some(GUESS),
            1 => points().next().map(|(b, t)| b / t.max(1e-6)),
            // The line through them: what each byte adds, whatever a flush costs of itself.
            _ => {
                let (b, t) = points().fold((0.0, 0.0), |(b, t), p| (b + p.0, t + p.1));
                let (b, t) = (b / n, t / n);
                let (mut up, mut down) = (0.0, 0.0);
                for (x, y) in points() {
                    up += (x - b) * (y - t);
                    down += (x - b) * (x - b);
                }
                (up > 0.0).then(|| down / up)
            }
        }
    }

    /// The most bytes to leave waiting for the disk before they are flushed.
    pub(super) fn most_waiting(&self) -> u64 {
        match self.rate() {
            Some(rate) => ((rate * FLUSH_OVER) as u64).max(BEHIND_LEAST),
            None => u64::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    /// Rows l.917, l.855, l.591: what waits for the disk is bounded by what the disk does.
    #[test]
    fn a_flush_comes_before_the_disk_is_a_second_behind() {
        let mut d = DiskPace::default();
        assert_eq!(
            d.most_waiting(),
            64 * MB,
            "a hard disk's pace until measured"
        );
        d.started(secs(0.5));
        assert_eq!(d.most_waiting(), 16 * MB, "busy from the start");
        d.flushed(40 * MB, secs(1.0));
        assert_eq!(d.most_waiting(), 40 * MB);
        // The same disk again, a bigger flush: what each byte takes.
        d.flushed(80 * MB, secs(2.0));
        assert_eq!(d.most_waiting(), 40 * MB);
        // A slow stick: never less than 16 MB at once.
        let mut stick = DiskPace::default();
        stick.flushed(32 * MB, secs(8.0));
        assert_eq!(stick.most_waiting(), 16 * MB);
    }

    /// A flush that takes as long whatever its size isn't made sooner for being behind: it would
    /// only hold the writes up more often (#361).
    #[test]
    fn a_flush_of_one_price_is_not_hurried() {
        let mut d = DiskPace::default();
        d.flushed(16 * MB, secs(3.0));
        d.flushed(300 * MB, secs(3.0));
        assert_eq!(d.most_waiting(), u64::MAX);
        d.flushed(700 * MB, secs(2.9));
        assert_eq!(d.most_waiting(), u64::MAX);
    }
}
