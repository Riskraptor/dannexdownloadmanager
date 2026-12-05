//! The first frame's clock: each main-window pass begun and done, DDM's own work (a dialog of
//! the system's, a file read) left out of the time to the first frame.

use super::*;

/// The start of every main-window pass: the system's API's device checked (see `gpu::poll`).
/// The pass itself is DDM's own work, not the API's (see [`FirstFrameClock`]).
pub fn frame_begin() {
    own_work_begin();
    #[cfg(gpu)]
    gpu::poll();
}

/// The first frame was drawn (presented).
pub(super) static DRAWN: AtomicBool = AtomicBool::new(false);

/// The end of every main-window pass. Once a frame has been completed before this one (egui's
/// frame count, not its passes: a first frame can run two), the first was drawn: a watched
/// start made it.
pub fn frame_done(ctx: &egui::Context) {
    own_work_end();
    if DRAWN.load(Ordering::Relaxed) || ctx.cumulative_frame_nr() == 0 {
        return;
    }
    // MDM_TEST_NO_FIRST_FRAME=1 (off-screen test copies): a first frame that never comes (the
    // watchdog's check).
    if testing("MDM_TEST_NO_FIRST_FRAME") {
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
    if let Some(f) = file(STARTING) {
        let _ = std::fs::remove_file(f);
    }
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
    counted: std::time::Duration,
    /// Since when it runs; None while DDM's own work pauses it.
    since: Option<std::time::Instant>,
}

impl FirstFrameClock {
    pub(super) fn started(now: std::time::Instant) -> Self {
        FirstFrameClock {
            counted: std::time::Duration::ZERO,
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

    pub(super) fn counted(&self, now: std::time::Instant) -> std::time::Duration {
        self.counted
            + self.since.map_or(std::time::Duration::ZERO, |s| {
                now.saturating_duration_since(s)
            })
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
    total: std::time::Duration,
}

static OWN: Mutex<Own> = Mutex::new(Own {
    depth: 0,
    since: None,
    total: std::time::Duration::ZERO,
});

/// How long making the app took (its share of [`OWN`]).
static MADE: Mutex<Option<std::time::Duration>> = Mutex::new(None);

/// The app was made in `took` (renderer::run's creator).
pub(super) fn app_made(took: std::time::Duration) {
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
pub(super) fn clock_counted() -> Option<std::time::Duration> {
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
