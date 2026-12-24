//! A way of drawing that failed here (it couldn't start, ended before its first frame, its first
//! frame didn't come in time, the card was lost twice, DDM stopped inside its driver): each way is
//! remembered by itself, with why, so that the next starts pass it over for a while. It is tried
//! again later ([`Failure::waits`]): a cause can pass, or go with a driver update.

use super::*;

/// Written before a watched start, removed once its first frame is drawn.
pub(super) const STARTING: &str = "starting";
/// In [`STARTING`]'s file once that start waits longer because the whole computer is busy.
pub(super) const BUSY_NOW: &str = "busy";
/// Why that way couldn't draw here.
pub(super) const FAILED: &str = "failed.txt";
/// When DDM's window last stopped inside that way's driver and went on.
const STOPPED: &str = "stopped";

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// Why a way couldn't draw here, for View → Draw with's note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No adapter for it (no driver; only a software renderer when a card was wanted), or no
    /// way to draw to the window with it.
    NoAdapter,
    /// Its first frame didn't come within [`FIRST_FRAME_WITHIN`].
    NoFirstFrame,
    /// Its first frame didn't come, or the start was ended before it, while the whole computer was
    /// busy with other programs' work.
    Busy,
    /// A start with it ended before its first frame (a crash or a kill in the driver).
    EndedEarly,
    /// The graphics card was lost twice within 10 minutes.
    LostTwice,
    /// DDM's window stopped answering inside its driver.
    FrozeInDriver,
    /// DDM crashed inside its driver.
    CrashedInDriver,
    /// OpenGL older than DDM's windows need.
    TooOld,
    /// Anything else (the log has eframe's error).
    Other,
}

impl Why {
    pub(super) const ALL: [Why; 9] = [
        Why::NoAdapter,
        Why::NoFirstFrame,
        Why::Busy,
        Why::EndedEarly,
        Why::LostTwice,
        Why::FrozeInDriver,
        Why::CrashedInDriver,
        Why::TooOld,
        Why::Other,
    ];

    /// Its first line in the failure file.
    pub(super) fn key(self) -> &'static str {
        match self {
            Why::NoAdapter => "no-adapter",
            Why::NoFirstFrame => "no-first-frame",
            Why::Busy => "busy",
            Why::EndedEarly => "ended-early",
            Why::LostTwice => "lost-twice",
            Why::FrozeInDriver => "froze-in-driver",
            Why::CrashedInDriver => "crashed-in-driver",
            Why::TooOld => "too-old",
            Why::Other => "other",
        }
    }

    /// Is it settled once that way, tried again, draws a first frame? The others came after one.
    fn over_once_drawn(self) -> bool {
        !matches!(
            self,
            Why::LostTwice | Why::FrozeInDriver | Why::CrashedInDriver
        )
    }
}

/// How long a way that failed for `why` is passed over, the `tries`th time in a row: twice as
/// long after each try that fails. None: until the drivers change or it is chosen again.
///
/// A computer that was busy says nothing against the way itself, and is seldom busy for long: an
/// hour, up to about five days when it is so at each start. A late first frame, a start that ended
/// early or a card lost twice can come from a shutdown or a driver's reset: a week, up to three
/// months. What can't start, or stops inside
/// the driver, seldom mends by itself and costs a lost window each time: a month, up to half a
/// year. An OpenGL too old stays so until its driver changes.
pub(super) fn wait(why: Why, tries: u32) -> Option<u64> {
    let (first, most) = match why {
        Why::Busy => (HOUR, 7 * DAY),
        Why::NoFirstFrame | Why::EndedEarly | Why::LostTwice => (7 * DAY, 90 * DAY),
        Why::NoAdapter | Why::Other | Why::FrozeInDriver | Why::CrashedInDriver => {
            (30 * DAY, 180 * DAY)
        }
        Why::TooOld => return None,
    };
    Some((first << tries.clamp(1, 8).saturating_sub(1)).min(most))
}

/// A way's failure, as its file keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Failure {
    pub why: Why,
    /// In words, for the log and the crash reports.
    pub details: String,
    /// Seconds since 1970.
    pub when: u64,
    /// How many times in a row.
    pub tries: u32,
    /// This computer's graphics drivers then ([`drivers`]); empty when unknown.
    pub drivers: String,
    /// The person was told of it.
    pub told: bool,
}

impl Failure {
    /// A failure file's text: its reason's key, the details, then the rest by name. DDM 2.4's had
    /// the first two lines only (`written`: the file's own time); one older still has one line of
    /// details, and is `Other`.
    pub(super) fn read(text: &str, written: u64) -> Failure {
        let text = text.trim();
        let mut f = Failure {
            why: Why::Other,
            details: String::new(),
            when: written,
            tries: 1,
            drivers: String::new(),
            told: false,
        };
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default().trim();
        let mut details = Vec::new();
        match Why::ALL.into_iter().find(|w| w.key() == first) {
            Some(w) => f.why = w,
            None => details.push(first),
        }
        for line in lines {
            match line.split_once('=') {
                Some(("when", v)) => f.when = v.trim().parse().unwrap_or(written),
                Some(("tries", v)) => f.tries = v.trim().parse().unwrap_or(1).max(1),
                Some(("drivers", v)) => f.drivers = v.trim().to_owned(),
                Some(("told", v)) => f.told = v.trim() == "1",
                _ => details.push(line),
            }
        }
        f.details = details.join("\n").trim().to_owned();
        f
    }

    /// Its file's text.
    pub(super) fn text(&self) -> String {
        let one_line = |s: &str| s.replace(['\r', '\n'], " ");
        format!(
            "{}\n{}\nwhen={}\ntries={}\ndrivers={}\ntold={}",
            self.why.key(),
            one_line(&self.details),
            self.when,
            self.tries,
            one_line(&self.drivers),
            u8::from(self.told)
        )
    }

    /// Is this way still passed over at `now`, with these graphics `drivers`? A failure from the
    /// future (the clock was wrong then, or is now) has waited long enough.
    pub(super) fn waits(&self, now: u64, drivers: &str) -> bool {
        if !self.drivers.is_empty() && !drivers.is_empty() && self.drivers != drivers {
            return false;
        }
        match wait(self.why, self.tries) {
            None => true,
            Some(w) => now < self.when.saturating_add(w) && self.when <= now.saturating_add(DAY),
        }
    }

    /// The failure for `why` that follows this one in a row with the same drivers: how many it
    /// makes. One long after its time to be tried again begins anew, and so does one that a busy
    /// computer had no part in after those it had.
    pub(super) fn tries_after(&self, why: Why, now: u64, drivers: &str) -> u32 {
        let in_a_row = (self.why == Why::Busy) == (why == Why::Busy)
            && (self.drivers.is_empty() || drivers.is_empty() || self.drivers == drivers)
            && now
                < self
                    .when
                    .saturating_add(wait(self.why, self.tries).unwrap_or(0))
                    .saturating_add(90 * DAY);
        if in_a_row {
            self.tries.saturating_add(1)
        } else {
            1
        }
    }
}

/// The ways passed over in this start: they failed here not long ago.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Failed {
    /// The system's API on the graphics card.
    pub gpu: bool,
    pub opengl: bool,
}

impl Failed {
    pub(super) fn has(self, api: Api) -> bool {
        if api == Api::OpenGl {
            self.opengl
        } else {
            self.gpu
        }
    }

    fn set(&mut self, api: Api) {
        if api == Api::OpenGl {
            self.opengl = true;
        } else {
            self.gpu = true;
        }
    }
}

/// The ways this system has beside its software renderer. None where there is OpenGL only: with
/// nothing else to draw with, its failures change nothing.
fn ways() -> impl Iterator<Item = Api> {
    GPU.into_iter().chain(GPU.is_some().then_some(Api::OpenGl))
}

/// Why each way doesn't draw now, if it failed (before this start, or in it) and wasn't chosen
/// again since: the system's API, OpenGL.
static FAILURES: Mutex<[Option<Failure>; 2]> = Mutex::new([None, None]);

fn slot(api: Api) -> usize {
    usize::from(api == Api::OpenGl)
}

fn keep(api: Api, f: Option<Failure>) {
    if let Ok(mut all) = FAILURES.lock() {
        all[slot(api)] = f;
    }
}

fn kept(api: Api) -> Option<Failure> {
    FAILURES.lock().ok().and_then(|all| all[slot(api)].clone())
}

/// Why `api` doesn't draw here, for View → Draw with's note.
#[cfg(gpu)]
pub fn failed(api: Api) -> Option<Why> {
    kept(api).map(|f| f.why)
}

/// What the log and the crash reports say of `api`'s failure.
pub(super) fn details(api: Api) -> String {
    kept(api).map(|f| f.details).unwrap_or_default()
}

/// Way `api`'s file `name` in the data folder (`direct3d-failed.txt`, `opengl-starting`…).
pub(super) fn file(api: Api, name: &str) -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join(format!("{}-{name}", api.key())))
}

pub(super) fn remove(api: Api, name: &str) {
    if let Some(f) = file(api, name) {
        let _ = std::fs::remove_file(f);
    }
}

/// A time kept alone in a file (seconds since 1970).
pub(super) fn time_in(api: Api, name: &str) -> Option<u64> {
    let text = std::fs::read_to_string(file(api, name)?).ok()?;
    text.trim().parse().ok()
}

pub(super) fn now() -> u64 {
    seconds(std::time::SystemTime::now())
}

fn seconds(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// This computer's graphics drivers, in words that change with them (win32.rs, unix.rs); read
/// once, and only when a way failed.
fn drivers() -> &'static str {
    static DRIVERS: OnceLock<String> = OnceLock::new();
    DRIVERS.get_or_init(|| {
        #[cfg(windows)]
        return crate::win32::graphics_drivers();
        #[cfg(unix)]
        return crate::unix::graphics_drivers();
        #[cfg(not(any(windows, unix)))]
        String::new()
    })
}

/// The failure in `api`'s file.
fn on_disk(api: Api) -> Option<Failure> {
    let f = file(api, FAILED)?;
    let text = std::fs::read_to_string(&f).ok()?;
    let written = std::fs::metadata(&f)
        .and_then(|m| m.modified())
        .map_or(0, seconds);
    Some(Failure::read(&text, written))
}

/// The ways that failed here and are still passed over. A watched start that left its marker
/// behind ended before its first frame: that becomes its way's reason.
pub fn failed_before() -> Failed {
    let mut failed = Failed::default();
    for api in ways() {
        let name = api.name();
        if let Some(marker) = file(api, STARTING).filter(|f| f.exists()) {
            let marker = std::fs::read_to_string(marker).unwrap_or_default();
            let (why, meanwhile) = ended_early(&marker);
            let said =
                format!("the last start with {name} ended before its first frame{meanwhile}");
            remember(api, why, &said);
            remove(api, STARTING);
        }
        let Some(f) = on_disk(api) else { continue };
        if f.waits(now(), drivers()) {
            tracing::info!(
                "{name} is passed over: it failed here before ({:?}, {} in a row: {})",
                f.why,
                f.tries,
                f.details
            );
            failed.set(api);
            keep(api, Some(f));
        } else {
            tracing::info!(
                "{name} is tried again: it failed here before ({})",
                f.details
            );
        }
    }
    failed
}

/// Why a start ended before its first frame, from the marker it left, and what to add to it: the
/// first frame's watch writes there that the computer is [`BUSY_NOW`].
pub(super) fn ended_early(marker: &str) -> (Why, &'static str) {
    if marker.trim() == BUSY_NOW {
        (Why::Busy, ", the computer busy")
    } else {
        (Why::EndedEarly, "")
    }
}

/// The ways that failed here, or whose start hasn't drawn yet. Only looks (the crash monitor: its
/// report may be about that start).
pub fn suspect() -> Failed {
    let mut failed = Failed::default();
    for api in ways() {
        if file(api, STARTING).is_some_and(|f| f.exists())
            || on_disk(api).is_some_and(|f| f.waits(now(), drivers()))
        {
            failed.set(api);
        }
    }
    failed
}

/// `api` failed: the next starts pass it over for a while.
pub(super) fn remember(api: Api, why: Why, details: &str) {
    let (now, drivers) = (now(), drivers());
    let f = Failure {
        why,
        details: details.to_owned(),
        when: now,
        tries: on_disk(api).map_or(1, |before| before.tries_after(why, now, drivers)),
        drivers: drivers.to_owned(),
        told: false,
    };
    if after_a_loss(why, now, ways().filter_map(|w| time_in(w, LOST))) {
        tracing::info!(
            "{}: {details}; not remembered, the graphics card was lost just before",
            api.name()
        );
    } else if let Some(path) = file(api, FAILED)
        && let Err(e) = std::fs::write(&path, f.text())
    {
        tracing::warn!("{}: {} not written: {e}", api.name(), path.display());
    }
    keep(api, Some(f));
}

/// `api` failed in a start of which nothing is remembered (a testing override's, the report
/// window's): said in this run only.
pub(super) fn note(api: Api, why: Why, details: &str) {
    if kept(api).is_none() {
        keep(
            api,
            Some(Failure {
                why,
                details: details.to_owned(),
                when: now(),
                tries: 1,
                drivers: String::new(),
                told: true,
            }),
        );
    }
}

/// Couldn't a way start just because the card was lost a moment before (`losses`, seconds since
/// 1970)? Its driver is still coming back then: DDM starts again at once after a loss, finds no
/// card, and would draw without it for a month.
pub(super) fn after_a_loss(why: Why, now: u64, losses: impl IntoIterator<Item = u64>) -> bool {
    matches!(why, Why::NoAdapter | Why::Other)
        && losses.into_iter().any(|at| lost_again(Some(at), now))
}

/// A watched start with `api` drew its first frame: what kept it from drawing is over.
pub(super) fn drew(api: Api) {
    if on_disk(api).is_some_and(|f| f.why.over_once_drawn()) {
        remove(api, FAILED);
    }
}

/// `api` chosen again (View → Draw with): its next start is tried.
#[cfg(gpu)]
pub fn forget_failure(api: Api) {
    keep(api, None);
    for name in [FAILED, STARTING, STOPPED] {
        remove(api, name);
    }
}

/// The way DDM drew with until it stopped inside that way's driver, if the person hasn't been
/// told yet: said once.
pub fn stopped_before() -> Option<Api> {
    ways().find(|&api| {
        let Some(mut f) = kept(api).filter(|f| !f.told && !f.why.over_once_drawn()) else {
            return false;
        };
        f.told = true;
        if let Some(path) = file(api, FAILED) {
            let _ = std::fs::write(path, f.text());
        }
        keep(api, Some(f));
        true
    })
}

/// DDM's window froze, or DDM crashed, inside the driver of the way it drew with (found by the
/// crash monitor in the stacks).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverStop {
    api: Api,
    why: Why,
    details: String,
}

impl DriverStop {
    /// What drew, from the session's own words (`renderer::started`): "Direct3D 12 on … — the
    /// default here". None when it was a software renderer, or isn't known. `at`: the driver's
    /// module the thread was in.
    pub fn of(drew: &str, crashed: bool, at: &str) -> Option<DriverStop> {
        let drew = drew.split(" — ").next().unwrap_or(drew);
        let api = ways().find(|a| drew.starts_with(a.name()))?;
        if drew.ends_with("[software]") {
            return None;
        }
        let (why, what) = if crashed {
            (Why::CrashedInDriver, "DDM crashed")
        } else {
            (Why::FrozeInDriver, "DDM stopped answering")
        };
        Some(DriverStop {
            api,
            why,
            details: format!("{what} inside the graphics driver ({at})"),
        })
    }

    /// The next starts pass this way over.
    pub fn remember(&self) {
        tracing::warn!("{}: {}", self.api.name(), self.details);
        remember(self.api, self.why, &self.details);
    }

    /// The window answers again. Once is the card waking from sleep or recovering; another time
    /// within a month is the driver: true then, and it is for [`DriverStop::remember`].
    pub fn again(&self) -> bool {
        let (last, now) = (time_in(self.api, STOPPED), now());
        if let Some(f) = file(self.api, STOPPED) {
            let _ = std::fs::write(f, now.to_string());
        }
        last.is_some_and(|at| now.saturating_sub(at) < 30 * DAY)
    }
}

/// A test's failure asked for (`name`=1), honoured only by off-screen test copies.
pub(super) fn testing(name: &str) -> bool {
    crate::offscreen() && std::env::var_os(name).is_some_and(|v| v == "1")
}

/// MDM_TEST_SLOW_START=<ms> (off-screen test copies): making the app takes that much longer, as
/// on a slow computer just after it starts (#280, the first frame's clock).
pub fn test_slow_start() {
    let ms = std::env::var("MDM_TEST_SLOW_START")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|_| crate::offscreen());
    if let Some(ms) = ms {
        tracing::info!("testing: making the app {ms} ms slower");
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}
