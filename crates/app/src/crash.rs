//! Crash and freeze reports, the app's side (mdm-crash has the rest). At start DDM launches its
//! monitor (itself with `--crash-monitor`), which writes a minidump when DDM:
//! - crashes natively (win32.rs / unix.rs catch it through crash-handler),
//! - panics (the hook here sends the message, then asks for the dump),
//! - or freezes: a watchdog thread sees a frame of the window run past [`FREEZE_AFTER`] and asks
//!   for a dump of every thread while DDM is still stuck (a deadlock, an endless loop). A frame
//!   is two timed stretches: the app's logic (commands and the clock, which egui runs alone while
//!   the main window is minimized) and its UI. The waits between frames aren't timed. A frame
//!   running long is sampled before that ([`SAMPLE_AT`]): a freeze over before its own dump is
//!   read from the last sample, taken while the window still didn't answer (#14).
//!
//! The monitor then shows the report window (crashui.rs). It is started and connected to beside
//! the window, which doesn't wait for it; without one (it couldn't start) DDM runs on.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use mdm_crash::client::Reporter;
use mdm_crash::protocol::{AppState, Busy, Freeze, Panic, Sample, Session};

/// A frame running this long is a freeze (Windows calls a window "Not responding" after 5 s).
pub const FREEZE_AFTER: Duration = Duration::from_secs(8);

/// A frame running this long is sampled (a dump of every thread, kept aside by the monitor, the
/// newest in place of the one before), in case it becomes a freeze: the window may answer again
/// before the freeze's own dump is written, and that dump then shows only the wait for the next
/// event (#14: 8 s, back by the snapshot). A frame that ends sooner drops its sample.
pub const SAMPLE_AT: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(6)];

/// After a start with the session, and after the computer slept: the computer is busy with
/// itself, and a window that doesn't answer then is a freeze only if it still doesn't after this.
const AT_LOGIN: Duration = Duration::from_secs(180);
const AFTER_SLEEP: Duration = Duration::from_secs(60);

static REPORTER: OnceLock<Reporter> = OnceLock::new();
/// The monitor is still being started ([`connect`]).
static CONNECTING: AtomicBool = AtomicBool::new(false);
/// The session as sent, to send again when it learns more (what draws). Held while the monitor
/// is told of it, so that an exit meanwhile is told too.
static SESSION: std::sync::Mutex<Option<Session>> = std::sync::Mutex::new(None);
static EPOCH: OnceLock<Instant> = OnceLock::new();
/// When the current stretch of a frame started (ms since EPOCH, + 1); 0 between them.
static FRAME_START: AtomicU64 = AtomicU64::new(0);
/// Which stretch that is ([`LOGIC`] or [`UI`]), for the log.
static PART: AtomicU8 = AtomicU8::new(UI);
const LOGIC: u8 = 0;
const UI: u8 = 1;
/// A freeze was reported and the window hasn't answered since.
static FROZEN: AtomicBool = AtomicBool::new(false);
/// The last stretch that ran past FREEZE_AFTER unreported (its FRAME_START), and how long it ran
/// (ms): one that ended while a sample's dump held the watchdog up.
static LONG_START: AtomicU64 = AtomicU64::new(0);
static LONG_MS: AtomicU64 = AtomicU64::new(0);
/// A panic was reported: later ones (a burst on worker threads) are logged, not dumped again.
static PANICKED: AtomicBool = AtomicBool::new(false);
/// The window thread (the dump's id for it; 0 where it can't be known).
static UI_THREAD: OnceLock<u32> = OnceLock::new();

thread_local! {
    /// The windows drawn this frame and last frame (ids), for the log and the report.
    static WINDOWS: RefCell<(BTreeSet<String>, BTreeSet<String>)> =
        RefCell::new(Default::default());
}

fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Catch crashes, panics and freezes, and start the monitor. Called on the window thread, after
/// this process became DDM's instance; `at_login` when the session started it. Nothing here
/// waits for the monitor: a computer just started took up to 5 s to bring it up, and DDM's window
/// came that much later.
pub fn start(data: &Path, session: Session, at_login: bool) {
    let _ = EPOCH.set(Instant::now());
    #[cfg(windows)]
    let _ = UI_THREAD.set(crate::win32::thread_id());
    #[cfg(unix)]
    let _ = UI_THREAD.set(crate::unix::thread_id());
    if let Ok(mut s) = SESSION.lock() {
        *s = Some(session);
    }
    #[cfg(windows)]
    let attached = crate::win32::attach_crash_handler();
    #[cfg(unix)]
    let attached = crate::unix::attach_crash_handler();
    if !attached {
        tracing::warn!("crash reports: native crashes won't be caught");
    }
    hook_panics();
    let _ = std::thread::Builder::new()
        .name("freeze watchdog".into())
        .spawn(move || watchdog(at_login));
    let Some(exe) = std::env::current_exe().ok() else {
        return;
    };
    let data = data.to_owned();
    CONNECTING.store(true, Ordering::Release);
    let over = || CONNECTING.store(false, Ordering::Release);
    crate::launch::spawn_else(
        "crash monitor",
        move || {
            connect(&exe, &data);
            over();
        },
        over,
    );
}

/// Start the monitor, and tell it of this session once it listens; or that DDM has closed
/// meanwhile, which is no crash.
fn connect(exe: &Path, data: &Path) {
    let Some(reporter) = Reporter::start(exe, data) else {
        return;
    };
    #[cfg(target_os = "linux")]
    crate::unix::let_monitor_read(reporter.monitor_pid());
    let Ok(session) = SESSION.lock() else { return };
    if CLOSING.load(Ordering::Acquire) {
        reporter.clean();
        return;
    }
    if let Some(s) = session.as_ref() {
        reporter.session(s);
    }
    let _ = REPORTER.set(reporter);
    drop(session);
    tracing::info!("crash reports on");
}

/// The monitor for a panic's report: waited for while it is still starting, as a panic at start
/// ends DDM before it would listen.
fn reporter_waited_for() -> Option<&'static Reporter> {
    let until = Instant::now() + Duration::from_secs(5);
    while REPORTER.get().is_none() && CONNECTING.load(Ordering::Acquire) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    REPORTER.get()
}

/// Have the monitor dump this process, `context` being the thread that asks (the crash handler's:
/// win32.rs / unix.rs). False when there is none, or not yet.
pub fn dump(context: &mdm_crash::crash_handler::CrashContext) -> bool {
    REPORTER.get().is_some_and(|r| r.dump(context))
}

/// What draws the windows, for the report (renderer.rs, once the window started).
pub fn renderer(detail: &str) {
    let Ok(mut s) = SESSION.lock() else { return };
    if let Some(s) = s.as_mut() {
        s.renderer = detail.to_owned();
        // Not listening yet: it gets the session, with this, when it is.
        if let Some(r) = REPORTER.get() {
            r.session(s);
        }
    }
}

/// Ask the monitor for a dump of every thread now.
fn dump_now() -> bool {
    #[cfg(windows)]
    return crate::win32::dump_now();
    #[cfg(unix)]
    return crate::unix::dump_now();
}

/// A panic: its message and Rust's backtrace to the monitor, then a dump; then the default hook
/// (the message on stderr) and the panic goes on (on the window thread it ends DDM).
fn hook_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // tokio's "no thread", caught by launch::blocking (the work runs elsewhere): no crash.
        if crate::launch::expected_panic(info.payload_as_str().unwrap_or_default()) {
            return;
        }
        // The graphics card lost while drawing: DDM starts again (it doesn't come back here).
        crate::renderer::lost_panic(
            info.payload_as_str().unwrap_or_default(),
            &info.location().map(|l| l.to_string()).unwrap_or_default(),
        );
        let p = Panic {
            message: info
                .payload_as_str()
                .unwrap_or("(a panic without a message)")
                .to_owned(),
            location: info.location().map(|l| l.to_string()).unwrap_or_default(),
            thread: std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_owned(),
            backtrace: std::backtrace::Backtrace::force_capture().to_string(),
        };
        tracing::error!("panic: {} at {} ({})", p.message, p.location, p.thread);
        // In the file before the report reads the log's end (the log writes on its own thread).
        mdm_crash::logs::flush(LOG_FOR_A_REPORT);
        if !panic_reported(CLOSING.load(Ordering::Acquire), &p.thread) {
            default(info);
            return;
        }
        if !PANICKED.swap(true, Ordering::AcqRel)
            && let Some(r) = reporter_waited_for()
        {
            r.panic(&p);
            dump_now();
        }
        default(info);
    }));
}

/// The window thread starts a timed stretch.
fn stretch_begin(part: u8) {
    PART.store(part, Ordering::Relaxed);
    FRAME_START.store(now_ms() + 1, Ordering::Release);
}

/// The stretch ended: no freeze (or no more of one).
fn stretch_end() {
    let start = FRAME_START.swap(0, Ordering::AcqRel);
    if FROZEN.swap(false, Ordering::AcqRel) {
        tracing::warn!("the window answers again");
        if let Some(r) = REPORTER.get() {
            r.recovered();
        }
    } else if start != 0 {
        let ran = now_ms().saturating_sub(start - 1);
        if ran >= FREEZE_AFTER.as_millis() as u64 {
            LONG_MS.store(ran, Ordering::Relaxed);
            LONG_START.store(start, Ordering::Release);
        }
    }
}

/// The window starts a frame's logic (top of `App::logic`): commands that came in and the clock.
/// egui runs it every frame, and alone while the main window is minimized (#202).
pub fn logic_begin() {
    stretch_begin(LOGIC);
}

/// The frame's logic is done (end of `App::logic`); its UI, when egui runs one, follows at once.
pub fn logic_end() {
    stretch_end();
}

/// The window starts drawing a frame (top of `App::ui`).
pub fn frame_begin() {
    stretch_begin(UI);
}

/// The window finished a frame: no freeze; windows opened or closed since the last are logged.
pub fn frame_end() {
    stretch_end();
    WINDOWS.with(|w| {
        let mut w = w.borrow_mut();
        let (now, last) = &mut *w;
        if now != last {
            for opened in now.difference(last) {
                tracing::info!("window opened: {opened}");
            }
            for closed in last.difference(now) {
                tracing::info!("window closed: {closed}");
            }
        }
        *last = std::mem::take(now);
    });
}

/// A window is drawn this frame (dialogs::dialog_window, the progress windows…).
pub fn window(id: &str) {
    WINDOWS.with(|w| {
        let mut w = w.borrow_mut();
        if !w.0.contains(id) {
            w.0.insert(id.to_owned());
        }
    });
}

/// What DDM has open and running, for the report (sent when it changes).
pub fn state(downloads: usize, running: usize, queues: usize, scale: f32) {
    let Some(r) = REPORTER.get() else { return };
    let windows = WINDOWS.with(|w| w.borrow().1.iter().cloned().collect());
    r.state(&AppState {
        downloads,
        running,
        queues,
        windows,
        scale,
    });
}

/// DDM has started closing normally: what panics on the runtime's own threads now (a task's
/// timer once the runtime is shutting down, #422) is the runtime going away, not a problem.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// Is this panic worth a report? Not one on a runtime worker while DDM is closing (#422).
fn panic_reported(closing: bool, thread: &str) -> bool {
    !(closing && thread.starts_with("tokio"))
}

/// DDM is closing normally: the monitor leaves without a report.
pub fn clean_exit() {
    CLOSING.store(true, Ordering::Release);
    crate::renderer::closing();
    // A monitor that connects only now sees that under this lock (`connect`).
    let session = SESSION.lock();
    if let Some(r) = REPORTER.get() {
        tracing::info!("closing");
        r.clean();
    }
    drop(session);
    // Some ends exit at once after this: the log's last lines first.
    mdm_crash::logs::flush(LOG_FOR_A_REPORT);
}

/// How long a report (or an exit) waits for the log's last lines to be in the file: the log
/// writes on its own thread (#513), and a disk held longer than this leaves them out.
const LOG_FOR_A_REPORT: Duration = Duration::from_secs(1);

/// How often the watchdog looks.
const TICK: Duration = Duration::from_millis(500);

/// How long a stretch of the window's ran, by the watchdog's own clock: only the time in which
/// the computer ran the watchdog when it should have counts. A computer asleep, starting, or out
/// of memory stops every program, and DDM's report said that its window had frozen.
#[derive(Debug)]
struct Watched {
    /// The last look (ms since EPOCH), and the wall clock's then (ms): a sleep shows in either.
    last: u64,
    wall: u64,
    /// Stretches that began before this are counted from it.
    from: u64,
    /// Until then a stall is the computer's ([`AT_LOGIN`], [`AFTER_SLEEP`]).
    quiet: u64,
    /// The stretch under way (its FRAME_START), and how late the looks during it came (ms).
    late: (u64, u64),
}

impl Watched {
    fn new(now: u64, wall: u64, at_login: bool) -> Watched {
        let quiet = if at_login { AT_LOGIN } else { Duration::ZERO };
        Watched {
            last: now,
            wall,
            from: 0,
            quiet: now + quiet.as_millis() as u64,
            late: (0, 0),
        }
    }

    /// A look at `now`, the stretch `start` under way; `waits` when the window's thread waits for
    /// events in it ([`waits_for_events`]), which is no stall. True when the computer slept since
    /// the last one.
    fn look(&mut self, now: u64, wall: u64, start: u64, waits: bool) -> bool {
        let tick = TICK.as_millis() as u64;
        let took = now.saturating_sub(self.last);
        let slept = took > 3_000 || wall.saturating_sub(self.wall) > took + 3_000;
        (self.last, self.wall) = (now, wall);
        if slept {
            self.quiet = self.quiet.max(now + AFTER_SLEEP.as_millis() as u64);
        }
        let late = if took > 2 * tick { took - tick } else { 0 };
        if slept || waits {
            self.from = now;
            self.late = (start, 0);
        } else if self.late.0 != start {
            // It began somewhere in the time since the last look.
            self.late = (start, late.min(now.saturating_sub(start.saturating_sub(1))));
        } else {
            self.late.1 += late;
        }
        slept
    }

    /// How late the looks during stretch `start` came (ms).
    fn late(&self, start: u64) -> u64 {
        if self.late.0 == start { self.late.1 } else { 0 }
    }

    /// How long stretch `start` has run at the last look, in ms: its own time, and the part of it
    /// that counts towards a freeze.
    fn ran(&self, start: u64) -> (u64, u64) {
        let since = |from: u64| {
            let from = (start.saturating_sub(1)).max(self.from).max(from);
            self.last
                .saturating_sub(from)
                .saturating_sub(self.late(start))
        };
        (since(0), since(self.quiet))
    }
}

/// Whether the window's thread waits for the system's events though a stretch is open: macOS
/// runs its Open and Save panels and its menus on that thread, within a frame, and a person who
/// took 9 s to choose a file was told that the window had frozen. Elsewhere they run on threads
/// of their own.
fn waits_for_events() -> bool {
    #[cfg(target_os = "macos")]
    return crate::unix::window_waits_for_events();
    #[cfg(not(target_os = "macos"))]
    false
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Watch the window's frames: a stretch of one (its logic or its UI) running past FREEZE_AFTER
/// is reported once. What counts is the window's own time ([`Watched`]), not the waits between
/// frames (no stretch runs then).
fn watchdog(at_login: bool) {
    let mut watched = Watched::new(now_ms(), wall_ms(), at_login);
    let mut reported_frame = 0u64;
    // The frame whose stall while the computer was busy with itself is in the log.
    let mut noted_frame = 0u64;
    let ui = UI_THREAD.get().copied().unwrap_or(0);
    // The window thread's use when this tick first saw the current frame: (frame, ms, use).
    let mut seen: Option<(u64, u64, Option<Usage>)> = None;
    // The frame sampled, how many of SAMPLE_AT it has had, and the ms its samples' dumps took:
    // the window thread stood still for them, and the watchdog waited.
    let mut sampled: Option<(u64, usize, u64)> = None;
    loop {
        std::thread::sleep(TICK);
        let now = now_ms();
        let start = FRAME_START.load(Ordering::Acquire);
        let late = sampled.map_or(0, |s| watched.late(s.0));
        let slept = watched.look(now, wall_ms(), start, start != 0 && waits_for_events());
        if let Some((frame, _, held)) = sampled.filter(|s| s.0 != start) {
            sampled = None;
            match over_long(frame, held + late).filter(|_| !slept) {
                // It ran past the freeze's time while a sample's dump held the watchdog up: a
                // freeze, over already, read from its sample.
                Some(ran) => {
                    reported_frame = frame;
                    tracing::error!(
                        "the window stopped responding ({} s), and answered again before it \
                         was seen",
                        ran / 1000
                    );
                    report_freeze(ui, ran, busy(seen, frame, ui, now, held));
                    if let Some(r) = REPORTER.get() {
                        r.recovered();
                    }
                }
                None => {
                    tracing::info!("the window answers again, before it was a freeze");
                    if let Some(r) = REPORTER.get() {
                        r.sample_over();
                    }
                }
            }
        }
        if slept {
            seen = None;
        }
        if start == 0 || start == reported_frame {
            continue;
        }
        if seen.is_none_or(|(frame, _, _)| frame != start) {
            seen = Some((start, now, usage(ui)));
        }
        let (taken, held) = sampled
            .filter(|s| s.0 == start)
            .map_or((0, 0), |s| (s.1, s.2));
        let (own, counts) = watched.ran(start);
        let (own, ran) = (own.saturating_sub(held), counts.saturating_sub(held));
        if ran < FREEZE_AFTER.as_millis() as u64 {
            if own >= FREEZE_AFTER.as_millis() as u64 && noted_frame != start {
                noted_frame = start;
                tracing::warn!(
                    "the window hasn't answered for {} s (in its {}), the computer having just \
                     started or woken: reported if it lasts",
                    own / 1000,
                    part_name()
                );
            }
            if let Some(next) = sample_due(ran, taken) {
                tracing::warn!(
                    "the window hasn't answered for {} s (in its {}): a snapshot, in case it \
                     doesn't",
                    ran / 1000,
                    part_name()
                );
                let asked = now_ms();
                if let Some(r) = REPORTER.get() {
                    r.sample(&Sample {
                        seconds: ran / 1000,
                    });
                    dump_now();
                }
                // The dump's time is neither the window's nor a sleep.
                (watched.last, watched.wall) = (now_ms(), wall_ms());
                sampled = Some((start, next, held + watched.last.saturating_sub(asked)));
            }
            continue;
        }
        // The freeze's report takes the frame's sample with it.
        sampled = None;
        reported_frame = start;
        FROZEN.store(true, Ordering::Release);
        tracing::error!(
            "the window stopped responding ({} s into a frame, in its {})",
            ran / 1000,
            part_name()
        );
        report_freeze(ui, ran, busy(seen, start, ui, now, held));
    }
}

/// The window thread's use from when the watchdog first saw `frame` (`seen`) to `now`, less the
/// `held` ms samples' dumps stood it still.
fn busy(
    seen: Option<(u64, u64, Option<Usage>)>,
    frame: u64,
    ui: u32,
    now: u64,
    held: u64,
) -> Option<Busy> {
    let (_, at, before) = seen.filter(|s| s.0 == frame)?;
    let (before, after) = (before?, usage(ui)?);
    Some(Busy {
        wall_ms: now.saturating_sub(at).saturating_sub(held),
        cpu_ms: after.cpu_ms.saturating_sub(before.cpu_ms),
        faults: before
            .faults
            .zip(after.faults)
            .map(|(b, a)| a.saturating_sub(b)),
    })
}

/// Tell the monitor the window froze `ran` ms into a frame, with the system's memory, and ask for
/// the dump.
fn report_freeze(ui: u32, ran: u64, busy: Option<Busy>) {
    if let Some(b) = busy {
        tracing::warn!(
            "the window thread ran {} of {} ms meanwhile ({} page faults)",
            b.cpu_ms,
            b.wall_ms,
            b.faults.map_or("unknown".to_owned(), |n| n.to_string())
        );
    }
    // The system's memory as the window froze: a system out of it makes every program wait.
    let memory = crate::lowmem::now(None);
    if let Some(m) = &memory {
        tracing::warn!(
            "memory at the freeze: {}",
            mdm_crash::memory::describe(m, crate::lowmem::OS)
        );
    }
    mdm_crash::logs::flush(LOG_FOR_A_REPORT);
    if let Some(r) = REPORTER.get() {
        r.freeze(&Freeze {
            ui_thread: ui,
            main: true,
            seconds: ran / 1000,
            busy,
            memory,
        });
        dump_now();
    }
}

/// How long the stretch that started at `frame` ran, less the `held` ms its samples' dumps took,
/// when that was past FREEZE_AFTER: it ended while a sample's dump held the watchdog up.
fn over_long(frame: u64, held: u64) -> Option<u64> {
    (LONG_START.load(Ordering::Acquire) == frame)
        .then(|| LONG_MS.load(Ordering::Relaxed).saturating_sub(held))
        .filter(|ran| *ran >= FREEZE_AFTER.as_millis() as u64)
}

/// The stretch under way, for the log.
fn part_name() -> &'static str {
    if PART.load(Ordering::Relaxed) == LOGIC {
        "logic"
    } else {
        "UI"
    }
}

/// How many of [`SAMPLE_AT`] a frame that has run `ran` ms has had once one more is taken now,
/// having had `taken`; None when none is due.
fn sample_due(ran: u64, taken: usize) -> Option<usize> {
    let at = SAMPLE_AT.get(taken)?;
    (ran >= at.as_millis() as u64).then_some(taken + 1)
}

/// A thread's processor time so far and the page faults counted so far (see `Busy::faults`).
#[derive(Clone, Copy, Debug)]
pub struct Usage {
    pub cpu_ms: u64,
    pub faults: Option<u64>,
}

/// The window thread's use so far. None on macOS: the dump can't name the window thread there
/// (`thread_id` is 0), so its use isn't measured either.
fn usage(ui_thread: u32) -> Option<Usage> {
    if ui_thread == 0 {
        return None;
    }
    #[cfg(windows)]
    return crate::win32::thread_usage(ui_thread);
    #[cfg(unix)]
    return crate::unix::thread_usage(ui_thread);
}

/// The session's description for the monitor.
pub fn session(language: &str, dark: bool) -> Session {
    #[cfg(windows)]
    let os_version = crate::win32::windows_version();
    #[cfg(unix)]
    let os_version = crate::unix::os_version();
    Session {
        version: crate::help::VERSION.to_owned(),
        commit: crate::help::COMMIT.to_owned(),
        install: mdm_tools::update::Install::detect().label().to_owned(),
        os: if cfg!(windows) {
            "Windows"
        } else if cfg!(target_os = "macos") {
            "macOS"
        } else {
            "Linux"
        }
        .to_owned(),
        os_version,
        arch: std::env::consts::ARCH.to_owned(),
        language: language.to_owned(),
        dark,
        pid: std::process::id(),
        exe: std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        started: chrono::Utc::now().timestamp(),
        // Known once the window started (renderer.rs).
        renderer: String::new(),
    }
}

/// MDM_CRASH_TEST=1 lets `/show crash-test:<what>` crash DDM on purpose (the crash reports'
/// own end-to-end check): panic, crash (an access violation / SIGSEGV), freeze (a deadlock on
/// the window thread), spin (the window thread busy for 12 s, then it answers again), abort.
pub fn test(what: &str) {
    if std::env::var_os("MDM_CRASH_TEST").is_none_or(|v| v != "1") {
        return;
    }
    tracing::warn!("crash test: {what}");
    match what {
        "panic" => panic!("crash test: a panic on purpose"),
        "crash" => {
            #[cfg(windows)]
            crate::win32::crash_now();
            #[cfg(unix)]
            crate::unix::crash_now();
        }
        "freeze" => crash_test_freeze(),
        "spin" => crash_test_spin(),
        "abort" => std::process::abort(),
        _ => {}
    }
}

/// The window thread runs for 12 s without a break, as an endless loop would.
#[inline(never)]
fn crash_test_spin() {
    let until = Instant::now() + Duration::from_secs(12);
    let mut n = 0u64;
    while Instant::now() < until {
        n = std::hint::black_box(n.wrapping_add(1));
    }
}

/// The window thread waits on itself, as 0.2.2's Add URL did.
#[inline(never)]
fn crash_test_freeze() {
    let lock = std::sync::Mutex::new(());
    let _held = lock.lock();
    let _never = lock.lock();
}

#[cfg(test)]
mod sample_tests {
    use super::*;

    /// A long frame is sampled at 4 s and 6 s, once each, before it is a freeze at 8 s.
    #[test]
    fn a_long_frame_is_sampled_twice_before_it_is_a_freeze() {
        assert_eq!(sample_due(3_900, 0), None);
        assert_eq!(sample_due(4_000, 0), Some(1));
        assert_eq!(sample_due(4_500, 1), None, "once at 4 s");
        assert_eq!(sample_due(6_200, 1), Some(2));
        assert_eq!(sample_due(7_900, 2), None, "no third");
        // A watchdog tick late past both (a busy computer): one sample now, the next at the
        // next tick.
        assert_eq!(sample_due(6_500, 0), Some(1));
        assert!(SAMPLE_AT.iter().all(|at| *at < FREEZE_AFTER));
    }

    /// A sampled frame that ended past the freeze's time while the sample's dump held the
    /// watchdog up is a freeze; the dumps' own time doesn't count.
    #[test]
    fn a_frame_past_the_freeze_while_sampled_is_one() {
        LONG_MS.store(9_000, Ordering::Relaxed);
        LONG_START.store(42, Ordering::Release);
        assert_eq!(over_long(42, 0), Some(9_000));
        assert_eq!(over_long(42, 500), Some(8_500));
        assert_eq!(over_long(42, 2_000), None, "7 s of its own");
        assert_eq!(over_long(41, 0), None, "another frame");
    }
}

#[cfg(test)]
mod watched_tests {
    use super::*;

    /// Looks every half second from `from` to `to` (ms) at the stretch that began at ms 1000.
    fn look(w: &mut Watched, from: u64, to: u64) {
        for now in (from..=to).step_by(500) {
            w.look(now, now, 1001, false);
        }
    }

    /// A window that hangs is seen after 8 s of its own.
    #[test]
    fn a_stretch_counts_from_its_start() {
        let mut w = Watched::new(0, 0, false);
        look(&mut w, 500, 9_000);
        assert_eq!(w.ran(1001), (8_000, 8_000));
        w.look(9_500, 9_500, 9_201, false);
        assert_eq!(w.ran(9_201), (300, 300), "the next one");
    }

    /// A computer that ran the watchdog late (out of memory, starting) ran the window late too:
    /// that time is the computer's. It was reported as a frozen window.
    #[test]
    fn the_time_the_watchdog_was_late_is_not_the_windows() {
        let mut w = Watched::new(0, 0, false);
        look(&mut w, 500, 2_000);
        for now in [4_500, 7_000, 9_500] {
            w.look(now, now, 1001, false);
        }
        assert_eq!(w.ran(1001).1, 8_500 - 3 * 2_000);
        // Late in the tick in which the stretch began: no more than the stretch itself.
        let mut w = Watched::new(0, 0, false);
        w.look(2_900, 2_900, 2_501, false);
        assert_eq!(w.ran(2_501).1, 0);
    }

    /// After a sleep the window has a minute, and after a start with the session three; a stall
    /// that lasts past them is a freeze.
    #[test]
    fn a_stall_just_after_a_sleep_or_the_start_waits() {
        for wall in [0, 600_000] {
            let mut w = Watched::new(0, 0, false);
            look(&mut w, 500, 2_000);
            // Ten minutes asleep, by this clock or only by the wall's.
            let woke = if wall == 0 { 602_000 } else { 2_500 };
            assert!(w.look(woke, woke + wall, 1001, false));
            let mut now = woke;
            while now < woke + 70_000 {
                now += 500;
                assert!(!w.look(now, now + wall, 1001, false));
                if now == woke + 50_000 {
                    assert_eq!(w.ran(1001), (50_000, 0));
                }
            }
            assert_eq!(w.ran(1001), (70_000, 10_000));
        }
        let mut w = Watched::new(0, 0, true);
        look(&mut w, 500, 180_000);
        assert_eq!(w.ran(1001), (179_000, 0));
        look(&mut w, 180_500, 188_000);
        assert_eq!(w.ran(1001).1, 8_000);
    }

    /// The thread waiting for the system's events (a file panel on macOS) isn't stuck.
    #[test]
    fn waiting_for_events_is_no_stall() {
        let mut w = Watched::new(0, 0, false);
        for now in (500..=20_000).step_by(500) {
            w.look(now, now, 1001, true);
        }
        assert_eq!(w.ran(1001), (0, 0));
        look(&mut w, 20_500, 28_000);
        assert_eq!(w.ran(1001), (8_000, 8_000));
    }
}

#[cfg(test)]
mod closing_tests {
    /// #422: a Tokio task panicking while DDM closes is no crash; the window thread's would be.
    #[test]
    fn a_runtime_panic_while_closing_is_not_reported() {
        use super::panic_reported;
        assert!(!panic_reported(true, "tokio-rt-worker"));
        assert!(panic_reported(false, "tokio-rt-worker"));
        assert!(panic_reported(true, "main"));
    }
}
