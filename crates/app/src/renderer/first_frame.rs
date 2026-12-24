//! The first frame: a watched start must draw one in time, or DDM starts again with another way.
//! Its clock counts each main-window pass begun and done, with DDM's own work (a dialog of the
//! system's, a file read) left out of the time to the first frame.

use std::sync::atomic::AtomicU32;
use std::time::Duration;

use super::*;

/// The start of every main-window pass: the system's API's device checked (see `gpu::poll`).
/// The pass itself is DDM's own work, not the API's (see [`FirstFrameClock`]).
pub fn frame_begin(ctx: &egui::Context) {
    hooks::pace(ctx);
    own_work_begin();
    #[cfg(gpu)]
    gpu::poll();
}

/// The end of every main-window pass: its painting is the API's.
pub fn frame_done() {
    own_work_end();
}

/// The first frame was drawn (presented).
static DRAWN: AtomicBool = AtomicBool::new(false);

/// The main window was painted and its frame given to the display (hooks.rs): the first time, a
/// watched start made it.
pub(super) fn painted() {
    // MDM_TEST_NO_FIRST_FRAME=1 (off-screen test copies): a first frame that never comes (the
    // watch's check).
    if DRAWN.load(Ordering::Relaxed) || testing("MDM_TEST_NO_FIRST_FRAME") {
        return;
    }
    DRAWN.store(true, Ordering::Relaxed);
    let api = clock_counted().map_or(String::new(), |d| {
        format!(" ({} ms of it counted for the API)", d.as_millis())
    });
    // DDM's own share, to find what holds a start (2.3, item 21: docs/dev/instant.md).
    let own = OWN.lock().map(|o| o.total).unwrap_or_default();
    let made = MADE.lock().ok().and_then(|m| *m).unwrap_or_default();
    tracing::info!(
        "first frame drawn, {} ms after start{api}; DDM's own work {} ms (making the app {} ms, its passes {} ms)",
        since_start(),
        own.as_millis(),
        made.as_millis(),
        own.saturating_sub(made).as_millis()
    );
    if let Some(attempt) = watch_over() {
        drew(attempt.api());
    }
}

// ---- The watch ------------------------------------------------------------------------------

/// The start under watch, and its number: a try that fails goes on to the next way in the same
/// process, and the watch of the first must not end the second's.
static WATCHED: Mutex<Option<(u32, Attempt)>> = Mutex::new(None);

/// A start with `attempt` begins whose first frame must come within [`FIRST_FRAME_WITHIN`]. If it
/// doesn't (a driver stuck in its first present, a window left black), that way is remembered as
/// failed and DDM starts again with the next one. A start that ends before it leaves its marker.
pub(super) fn watch(attempt: Attempt) {
    static STARTS: AtomicU32 = AtomicU32::new(0);
    let n = STARTS.fetch_add(1, Ordering::Relaxed);
    if let Some(f) = file(attempt.api(), STARTING) {
        let _ = std::fs::write(f, "");
    }
    if let Ok(mut c) = CLOCK.lock() {
        *c = Some(FirstFrameClock::started(std::time::Instant::now()));
    }
    if let Ok(mut w) = WATCHED.lock() {
        *w = Some((n, attempt));
    }
    let _ = std::thread::Builder::new()
        .name("first frame watch".into())
        .spawn(move || first_frame_in_time(n, attempt));
}

fn watched(n: u32) -> bool {
    WATCHED.lock().is_ok_and(|w| w.is_some_and(|w| w.0 == n))
}

/// The watched start is over: it drew, or couldn't start, or DDM closes. Its marker goes; which
/// way it was.
pub(super) fn watch_over() -> Option<Attempt> {
    let (_, attempt) = WATCHED.lock().ok()?.take()?;
    remove(attempt.api(), STARTING);
    Some(attempt)
}

/// DDM closes as asked: a start ended so before its first frame is no failure.
pub fn closing() {
    watch_over();
}

/// Waits for start `n`'s first frame, on a thread of its own.
fn first_frame_in_time(n: u32, attempt: Attempt) {
    // The API's time only: DDM's own work meanwhile isn't counted (#280).
    let mut within = FIRST_FRAME_WITHIN;
    let mut since = cpu_times();
    // Was the computer busy at some point of the wait? Its last seconds alone don't tell: one
    // short of memory after its busiest reads its disk, its processors idle, and is as slow
    // (2026-12-24: 85 % busy for 20 s, then not, and no frame in 30 s).
    let mut was_busy = false;
    let why = loop {
        if !watched(n) {
            return;
        }
        if clock_counted().is_none_or(|d| d < within) {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // A computer too busy for the driver to draw (other programs' work: six builds at
        // 93 % kept the first frame back 23 s, 2026-12-02) is not a broken driver: waited
        // for longer, up to FIRST_FRAME_MOST, while it stays that busy.
        let now = cpu_times();
        let busy = busy_share(since, now);
        let busy_now = busy.is_some_and(|b| b >= BUSY);
        if busy_now && within < FIRST_FRAME_MOST {
            tracing::info!(
                "{}: no first frame within {} s, the computer {:.0} % busy: waiting longer",
                attempt.name(),
                within.as_secs(),
                busy.unwrap_or(0.0) * 100.0
            );
            // Ended now (a person who tires of waiting), it wasn't the way's fault either.
            say_busy(n, attempt.api());
            was_busy = true;
            within = (within + FIRST_FRAME_WITHIN).min(FIRST_FRAME_MOST);
            since = now;
            continue;
        }
        break if was_busy || busy_now {
            Why::Busy
        } else {
            Why::NoFirstFrame
        };
    };
    // Remembered as this reason, not as a start that ended before its first frame. (It may have
    // drawn just now.)
    if !watched(n) || watch_over().is_none() {
        return;
    }
    let said = format!(
        "{} drew no first frame within {} s ({} s after start{})",
        attempt.name(),
        within.as_secs(),
        since_start() / 1000,
        if why == Why::Busy {
            ", the computer busy"
        } else {
            ""
        }
    );
    remember(attempt.api(), why, &said);
    start_again(&said);
}

/// Start `n`'s marker says the computer is busy, unless that start is over (its marker gone).
fn say_busy(n: u32, api: Api) {
    if let Ok(w) = WATCHED.lock()
        && w.is_some_and(|w| w.0 == n)
        && let Some(f) = file(api, STARTING)
    {
        let _ = std::fs::write(f, BUSY_NOW);
    }
}

/// How busy the whole computer must have been (a share of its processors' time) for a late first
/// frame to be put down to it rather than to the driver.
const BUSY: f32 = 0.85;
/// The longest a busy computer's first frame is waited for.
const FIRST_FRAME_MOST: Duration = Duration::from_secs(60);

/// The whole computer's processor time so far, (idle, total) (win32.rs, unix.rs).
fn cpu_times() -> Option<(u64, u64)> {
    #[cfg(windows)]
    return crate::win32::cpu_times();
    #[cfg(unix)]
    return crate::unix::cpu_times();
    #[cfg(not(any(windows, unix)))]
    None
}

/// How busy the computer was between two readings of [`cpu_times`] (0 to 1); None without both.
pub(super) fn busy_share(before: Option<(u64, u64)>, after: Option<(u64, u64)>) -> Option<f32> {
    let ((idle0, total0), (idle1, total1)) = (before?, after?);
    let total = total1.checked_sub(total0).filter(|t| *t > 0)?;
    let idle = idle1.saturating_sub(idle0).min(total);
    Some(1.0 - idle as f32 / total as f32)
}

// ---- The first frame's clock ----------------------------------------------------------------

/// How long a watched start has been the graphics API's to bring its first frame: the time from
/// the start of [`run`] to the first frame, less DDM's own work meanwhile (making the app:
/// loading the list, the fonts, the icons; and its passes' logic and layout), which isn't the
/// API's. A slow computer just after it starts can spend more than [`FIRST_FRAME_WITHIN`] there
/// alone, and that was counted as Direct3D drawing no first frame: DDM started again with OpenGL
/// and kept it (#280).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FirstFrameClock {
    /// Counted before the stretch now running.
    counted: Duration,
    /// Since when it runs; None while DDM's own work pauses it.
    since: Option<std::time::Instant>,
}

impl FirstFrameClock {
    pub(super) fn started(now: std::time::Instant) -> Self {
        FirstFrameClock {
            counted: Duration::ZERO,
            since: Some(now),
        }
    }

    /// DDM's own work begins: not counted.
    pub(super) fn pause(&mut self, now: std::time::Instant) {
        if let Some(since) = self.since.take() {
            self.counted += now.saturating_duration_since(since);
        }
    }

    /// DDM's own work is done: the API's turn again.
    pub(super) fn resume(&mut self, now: std::time::Instant) {
        self.since.get_or_insert(now);
    }

    pub(super) fn counted(&self, now: std::time::Instant) -> Duration {
        self.counted
            + self
                .since
                .map_or(Duration::ZERO, |s| now.saturating_duration_since(s))
    }
}

/// The watched start's clock (None when no start is watched).
pub(super) static CLOCK: Mutex<Option<FirstFrameClock>> = Mutex::new(None);

fn with_clock<R>(f: impl FnOnce(&mut FirstFrameClock, std::time::Instant) -> R) -> Option<R> {
    let mut c = CLOCK.lock().ok()?;
    let now = std::time::Instant::now();
    c.as_mut().map(|c| f(c, now))
}

/// DDM's own work until the first frame, whatever API draws (stretches inside one another
/// counted once).
#[derive(Default)]
struct Own {
    depth: u32,
    since: Option<std::time::Instant>,
    total: Duration,
}

static OWN: Mutex<Own> = Mutex::new(Own {
    depth: 0,
    since: None,
    total: Duration::ZERO,
});

/// How long making the app took (its share of [`OWN`]).
static MADE: Mutex<Option<Duration>> = Mutex::new(None);

/// The app was made in `took` (renderer::run's creator).
pub(super) fn app_made(took: Duration) {
    if let Ok(mut m) = MADE.lock() {
        m.get_or_insert(took);
    }
}

/// DDM's own work begins (the app being made, a pass's logic and layout): the first-frame clock
/// stops until [`own_work_end`].
pub fn own_work_begin() {
    if !DRAWN.load(Ordering::Relaxed) {
        with_clock(|c, now| c.pause(now));
        if let Ok(mut o) = OWN.lock() {
            if o.depth == 0 {
                o.since = Some(std::time::Instant::now());
            }
            o.depth += 1;
        }
    }
}

/// DDM's own work is done: the first-frame clock runs again.
pub fn own_work_end() {
    if !DRAWN.load(Ordering::Relaxed) {
        with_clock(|c, now| c.resume(now));
        if let Ok(mut o) = OWN.lock() {
            o.depth = o.depth.saturating_sub(1);
            if o.depth == 0
                && let Some(since) = o.since.take()
            {
                o.total += since.elapsed();
            }
        }
    }
}

/// The time counted for the API so far (a watched start only).
pub(super) fn clock_counted() -> Option<Duration> {
    with_clock(|c, now| c.counted(now))
}

// ---- What draws now ---------------------------------------------------------------------------

static START: OnceLock<std::time::Instant> = OnceLock::new();

/// The program started (first thing in `main`).
pub fn mark_start() {
    let _ = START.set(std::time::Instant::now());
}

/// Milliseconds since `main` began: the start's steps in the log ("start time: … at N ms").
pub fn started_ms() -> u128 {
    since_start()
}

pub(super) fn since_start() -> u128 {
    START.get().map_or(0, |s| s.elapsed().as_millis())
}
