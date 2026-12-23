//! The video helpers come with DDM, never asked for (the owner's decision, 2026-11-27): yt-dlp,
//! and ffmpeg where DDM installs it (Windows), as `mdm_tools::needed` names them.
//!
//! - **The Windows setup** gets them as it installs: it runs the installed program with
//!   `--install-helpers` ([`setup_main`]), which downloads and checks them with the same code as
//!   everywhere else (`mdm_tools::needed::install`: yt-dlp's checksum list signed by its
//!   developers' key, ffmpeg's published checksums) and reports how far it is on its standard
//!   output, line by line, for the setup's progress bar ([`Line`]). Offline, or a download that
//!   fails or stalls: the setup finishes anyway, and DDM gets them itself.
//! - **DDM** gets whatever is still missing whenever it runs ([`tick`]): a portable copy's or a
//!   Linux or macOS package's first start, a setup that was offline, a helper deleted. Quietly,
//!   in the background: at once (once the network is there), again after a failure with a
//!   growing wait, and at once when the network comes back (the adapter watch, `netwatch`). A
//!   video asked for meanwhile waits and starts by itself once yt-dlp is there (app.rs
//!   `start_video`, [`video_waits`]). On a metered connection they wait for another one, or
//!   for somebody to want a video.
//!
//! - **The Dannex Player** (`mdm_tools::mpv`, the app's `player`) is got the same way while it is
//!   wanted: by default (2.0's users who update get it too). The setup records its "Install Dannex
//!   Player" choice (`--install-helpers --player` ticked, [`PLAYER`]; `--install-helpers` alone
//!   not), and gets it after the video helpers when ticked; Options → Archives changes it later.
//!   Whatever was missing at the setup (offline, or a silent install that skips the step), DDM
//!   gets by itself in the background once online, as it does the helpers. Not wanted, it is
//!   installed in one click when something first plays (the player's own window).
//!
//! What a person sees of it is generic (the owner's wish, 2026-11-27: a modern app neither names
//! nor explains its parts): "Getting ready..." in the status strip while one downloads
//! ([`note`]), nothing once it has come; the helpers' names only in Helpers..., opened on purpose,
//! and in the log. The person's own programs (Helpers..., `mdm_tools::chosen`) and, on Linux and
//! macOS, the system's count as there: nothing is downloaded over them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use mdm_tools::chosen::Helper;
use mdm_tools::update::Progress;

pub mod scripts;

/// The first wait after a failure; each one after doubles it, up to [`WAIT_AT_MOST`].
const FIRST_WAIT: Duration = Duration::from_secs(15);
const WAIT_AT_MOST: Duration = Duration::from_secs(10 * 60);
/// How often the background looks at the network while it waits.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Off-screen test runs only (MDM_OFFSCREEN): with this set, DDM gets what is missing there too
/// (pictures of a video or of the player).
const FETCH: &str = "MDM_TEST_FETCH";

/// Whether DDM gets by itself what is missing. Not in an off-screen test copy, whose empty data
/// folder has nothing: each would download some 100 MB it never uses.
fn fetches(offscreen: bool, asked: bool) -> bool {
    !offscreen || asked
}

/// [`fetches`], of this copy.
fn fetches_here() -> bool {
    fetches(crate::offscreen(), std::env::var_os(FETCH).is_some())
}

/// What DDM gets by itself: a video helper, or the Dannex Player (`mdm_tools::mpv`) when the
/// person chose it in the setup (`--install-helpers --player`) and it is still missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Helper(Helper),
    Player,
}

impl Part {
    /// Its name in the log and in the setup's lines (never shown: the setup's line is generic).
    fn name(self) -> &'static str {
        match self {
            Part::Helper(h) => h.name(),
            Part::Player => "mpv",
        }
    }
}

/// The parts missing from `dir`, in the order they are got: the video helpers first (what a
/// video needs), then the player when it is wanted and DDM installs it here. Reads the disk.
fn missing_parts(dir: &Path) -> Vec<Part> {
    let mut list: Vec<Part> = mdm_tools::needed::missing(dir)
        .into_iter()
        .map(Part::Helper)
        .collect();
    if player_missing(dir) {
        list.push(Part::Player);
    }
    list
}

/// Whether the Dannex Player was chosen (the setup's choice, or installed once) and isn't there,
/// where DDM installs it (Windows, macOS). Reads the disk.
fn player_missing(dir: &Path) -> bool {
    mdm_tools::mpv::installs()
        && mdm_tools::mpv::wanted(dir)
        && mdm_tools::mpv::installed(dir).is_none()
}

/// Install `part` into `dir`, counted into `progress`.
async fn install_part(
    part: Part,
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&Progress>,
) -> Result<mdm_tools::Installed, mdm_tools::Error> {
    match part {
        Part::Helper(h) => mdm_tools::needed::install(h, dir, net, progress).await,
        // One install of the player at a time (the play window's may be under way).
        Part::Player => crate::app::player::install_player(dir, net, progress).await,
    }
}

/// The background's state, for the windows that show it.
#[derive(Default)]
struct Shared {
    /// The background task is running (something was missing when it started).
    running: bool,
    /// The part downloading now, and how far it is.
    current: Option<(Part, Arc<Progress>)>,
    /// The last failure (none since a part came): which part, and why, in words.
    failed: Option<(Part, String)>,
    /// The main window, repainted when this changes.
    ctx: Option<egui::Context>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Default::default);
/// "Try now": the video window's Install button, while the background waits.
static NUDGE: LazyLock<tokio::sync::Notify> = LazyLock::new(tokio::sync::Notify::new);

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Change the state and repaint the main window (asked once the state is let go: egui's own
/// lock is never taken while this one is held).
fn set(change: impl FnOnce(&mut Shared)) {
    let ctx = {
        let mut s = shared();
        change(&mut s);
        s.ctx.clone()
    };
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

/// At every pass of the app's clock: when the helpers as last found (`videodlg::found_tools`,
/// read beside the window) miss one, the background starts getting it, unless it already is.
pub fn tick(ctx: &egui::Context, rt: &tokio::runtime::Handle) {
    scripts::remember(rt);
    if !fetches_here() {
        return;
    }
    let Some((Some(dir), ytdlp, ffmpeg)) = crate::videodlg::found_tools(None) else {
        return;
    };
    let missing = ytdlp.is_none()
        || (mdm_tools::needed::installs_ffmpeg() && ffmpeg.is_none())
        || crate::app::player::wanted_but_missing();
    if !missing {
        return;
    }
    {
        let mut s = shared();
        if s.running {
            return;
        }
        s.running = true;
        s.ctx = Some(ctx.clone());
    }
    rt.spawn(run(dir));
}

/// Get what is missing in `dir`, one helper after the other, until nothing is.
async fn run(dir: PathBuf) {
    let mut failures = 0u32;
    loop {
        let look = dir.clone();
        let missing = crate::launch::blocking_here(move || missing_parts(&look))
            .await
            .unwrap_or_default();
        if missing.is_empty() {
            break;
        }
        // No network at all (no adapter has an address, or the one chosen in Options is down):
        // nothing to try until it is there.
        if is_down(&crate::settings::own_route()) {
            tracing::info!("video helpers: waiting for the network");
            wait_for_network().await;
        }
        // A connection paid by the amount: until somebody wants a video, it waits for another.
        let mut missing = missing;
        if crate::network::own_downloads_wait() {
            tracing::info!("video helpers: waiting, the connection is metered");
            let wanted = wait_for_free_line(crate::network::own_downloads_wait, LOOK_EVERY).await;
            missing = wanted_now(missing, wanted);
        }
        let mut failed = false;
        for h in missing {
            let progress = Arc::new(Progress::default());
            set(|s| s.current = Some((h, progress.clone())));
            tracing::info!("video helpers: getting {}", h.name());
            let res = install_part(h, &dir, &crate::settings::own_net(), Some(&progress)).await;
            match res {
                Ok(got) => {
                    tracing::info!(
                        "video helpers: {} {} is ready ({})",
                        h.name(),
                        got.version,
                        got.exe.display()
                    );
                    set(|s| {
                        s.current = None;
                        s.failed = None;
                    });
                    // The quality menu, the video window and a waiting video see it; the
                    // player's look too.
                    crate::videodlg::tools_changed(None);
                    crate::app::player::tools_changed();
                }
                Err(e) => {
                    tracing::warn!("video helpers: {} could not be downloaded: {e}", h.name());
                    let why = crate::errors::part(&e);
                    set(|s| {
                        s.current = None;
                        s.failed = Some((h, why));
                    });
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            failures = 0;
            continue;
        }
        failures += 1;
        let wait = wait_after(failures);
        tracing::info!(
            "video helpers: trying again in {} s, or when the network changes",
            wait.as_secs()
        );
        wait_or_wake(wait).await;
    }
    set(|s| {
        s.running = false;
        s.current = None;
    });
}

/// The wait after `failures` failures in a row: 15 s, 30 s, 1 min… up to 10 min.
fn wait_after(failures: u32) -> Duration {
    let doubled = FIRST_WAIT.saturating_mul(1 << failures.saturating_sub(1).min(16));
    doubled.min(WAIT_AT_MOST)
}

fn is_down(route: &mdm_engine::Route) -> bool {
    matches!(route, mdm_engine::Route::Down { .. })
}

/// Whether the network adapter chosen for DDM isn't there: nothing can be got until it is.
pub fn offline() -> bool {
    is_down(&crate::settings::own_route())
}

/// Until the network is there (the adapter watch says so), or "Try now".
async fn wait_for_network() {
    while is_down(&crate::settings::own_route()) {
        tokio::select! {
            _ = tokio::time::sleep(LOOK_EVERY) => {}
            _ = NUDGE.notified() => return,
        }
    }
}

/// Until `paid` is over (a metered connection left), or somebody wants what is missing
/// ([`nudge`]): true then.
async fn wait_for_free_line(paid: impl Fn() -> bool, look: Duration) -> bool {
    while paid() {
        tokio::select! {
            _ = tokio::time::sleep(look) => {}
            _ = NUDGE.notified() => return true,
        }
    }
    false
}

/// What of `missing` to get once the wait for a free connection is over: all of it, or on a
/// metered one, where somebody `wanted` a video, what a video needs (the player's own window
/// gets the player when something is to be played).
fn wanted_now(missing: Vec<Part>, wanted: bool) -> Vec<Part> {
    let all = missing.into_iter();
    all.filter(|p| !wanted || *p != Part::Player).collect()
}

/// `wait`, cut short when the network changes (back after being down, another adapter, a VPN
/// connected) or "Try now" is asked.
async fn wait_or_wake(wait: Duration) {
    let until = Instant::now() + wait;
    let before = crate::settings::own_route();
    let mut went_down = false;
    while Instant::now() < until {
        tokio::select! {
            _ = tokio::time::sleep(LOOK_EVERY) => {}
            _ = NUDGE.notified() => return,
        }
        let now = crate::settings::own_route();
        if is_down(&now) {
            went_down = true;
        } else if went_down || now != before {
            tracing::info!("video helpers: the network changed, trying again");
            return;
        }
    }
}

/// "Try now" (the video window's Install button, a video that waits): the background tries at
/// once, if it is waiting.
pub fn nudge() {
    NUDGE.notify_one();
}

/// The helper downloading now, and how far it is (None while unknown).
pub fn downloading() -> Option<(Helper, Option<f32>)> {
    shared().current.as_ref().and_then(|(part, p)| match part {
        Part::Helper(h) => Some((*h, p.fraction().map(|f| f.min(1.0)))),
        Part::Player => None,
    })
}

/// Whether the background is getting the Dannex Player now, and how far it is (None while
/// unknown): the play window shows it rather than starting a download of its own.
pub fn player_downloading() -> Option<Option<f32>> {
    shared()
        .current
        .as_ref()
        .filter(|(part, _)| *part == Part::Player)
        .map(|(_, p)| p.fraction().map(|f| f.min(1.0)))
}

/// Why `h` couldn't be downloaded last time, while the background waits to try again.
pub fn failed(h: Helper) -> Option<String> {
    let s = shared();
    s.failed
        .as_ref()
        .filter(|(f, _)| *f == Part::Helper(h) && s.current.is_none())
        .map(|(_, why)| why.clone())
}

/// Whether DDM gets yt-dlp by itself when it is missing: whenever it has a data folder to put
/// it in. A video asked for meanwhile waits for it ([`video_waits`]).
pub fn gets_ytdlp() -> bool {
    mdm_tools::tools_dir().is_some()
}

/// The status strip's note while a helper downloads in the background: "Getting ready...", and
/// how far it is; never its name. None otherwise: waiting for the network, and the end, are quiet.
pub fn note(ctx: &egui::Context) -> Option<String> {
    let fraction = match downloading() {
        Some((_, f)) => f,
        None => scripts::downloading()?,
    };
    ctx.request_repaint_after(Duration::from_millis(500));
    Some(getting_ready(fraction))
}

/// "Getting ready...", and how far it is, when that is known.
pub fn getting_ready(fraction: Option<f32>) -> String {
    // i18n: Download video, while DDM gets what it needs for videos by itself (in the background, after an offline start); a percentage may follow
    let msg = crate::i18n::t("Getting ready...");
    match fraction {
        Some(f) => format!("{msg} {}", crate::i18n::percent(f64::from(f), 0)),
        None => msg.to_owned(),
    }
}

/// A video's log line when it waits for yt-dlp (app.rs `start_video`): in general words.
pub fn video_waits() -> String {
    // i18n: a video download's log entry: DDM is still getting what it needs for videos (it was offline); the video starts by itself once that is done
    crate::i18n::t("Waiting until everything is ready: the video then starts by itself").to_owned()
}

// ---- The Windows setup's step: --install-helpers ----------------------------------------------

/// The command line switch the setup runs the installed program with.
pub const SWITCH: &str = "--install-helpers";
/// With [`SWITCH`]: the setup's "Dannex Player" choice is ticked. The player is got too (after
/// the video helpers), and remembered as wanted: offline, DDM gets it by itself once online.
pub const PLAYER: &str = "--player";

/// Given up when no byte comes for this long (the setup leaves the rest to DDM, which resumes).
const STALL: Duration = Duration::from_secs(90);
/// And when the whole step takes longer than this, on a very slow connection.
const AT_MOST: Duration = Duration::from_secs(20 * 60);

/// A line of [`setup_main`]'s output, for the setup (tools/installer/mdm.iss reads them): plain
/// words and numbers, never translated (the setup shows its own translated texts).
#[derive(Debug, PartialEq)]
enum Line<'a> {
    /// How many helpers are to be got (0: all there).
    Helpers(usize),
    /// Helper `k` of `n` starts.
    Get(&'a str, usize, usize),
    /// How far the whole step is, in thousandths.
    Progress(u32),
    Ready(&'a str, &'a str),
    Failed(&'a str, &'a str),
}

impl std::fmt::Display for Line<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Line::Helpers(n) => write!(f, "helpers {n}"),
            Line::Get(name, k, n) => write!(f, "get {name} {k} {n}"),
            Line::Progress(p) => write!(f, "progress {p}"),
            Line::Ready(name, version) => write!(f, "ready {name} {version}"),
            // One line: a reason never breaks it.
            Line::Failed(name, why) => {
                write!(f, "failed {name} {}", why.replace(['\r', '\n'], " "))
            }
        }
    }
}

/// Write `line` to the standard output at once (the setup reads it as it comes). Nobody reading
/// (no pipe) is no error.
fn say(line: Line<'_>) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// About how big each part's download is, so the bar moves evenly over all of them (MB).
fn weight(part: Part) -> f64 {
    match part {
        Part::Helper(Helper::YtDlp) => 24.0,
        Part::Helper(Helper::Ffmpeg) => 80.0,
        Part::Helper(Helper::GalleryDl) => 12.0,
        // Windows' build is about 29 MB, macOS's about 50.
        Part::Player => 35.0,
    }
}

/// How far the whole step is, in thousandths: the parts before `at` done, `at` itself
/// `fraction` of the way.
fn overall(list: &[Part], at: usize, fraction: f64) -> u32 {
    let total: f64 = list.iter().map(|h| weight(*h)).sum();
    if total <= 0.0 {
        return 1000;
    }
    let done: f64 = list[..at.min(list.len())]
        .iter()
        .map(|h| weight(*h))
        .sum::<f64>()
        + list
            .get(at)
            .map_or(0.0, |h| weight(*h) * fraction.clamp(0.0, 1.0));
    ((done / total) * 1000.0).round().min(1000.0) as u32
}

/// `dannexdownloadmanager --install-helpers [--player]`: the setup's step
/// (tools/installer/mdm.iss). Gets the helpers missing from the data folder's tools folder, as
/// DDM would, through the proxy, DNS and network adapter its settings name (an update keeps
/// them), and says how far it is ([`Line`]); with `--player` (the setup's "Dannex Player"
/// choice), the player too, after them ("get mpv 3 3"...), remembered as wanted first. Exit code
/// 0 once nothing is missing, 1 when something still is (offline, a failure, too slow): DDM gets
/// it itself when it runs. Nothing else of the app runs.
pub fn setup_main() -> std::process::ExitCode {
    let Some(data) = mdm_ipc::data_dir() else {
        say(Line::Failed("all", "no data folder"));
        return std::process::ExitCode::FAILURE;
    };
    let _ = mdm_crash::logs::init(&data, mdm_crash::logs::APP);
    tracing::info!(
        "Dannex Download Manager {}: the setup's video helpers",
        crate::help::VERSION
    );
    let settings = crate::store::settings_only().unwrap_or_default();
    let adapter = settings.net_adapter.trim();
    let net = mdm_engine::Options {
        dns: settings.dns(),
        route: if adapter.is_empty() {
            mdm_engine::Route::Any
        } else {
            mdm_engine::net::route_for(adapter, &crate::netwatch::adapters())
        },
        ..mdm_tools::net(settings.proxy())
    };
    let tools = data.join("tools");
    // The setup's "Install Dannex Player": kept (Options changes it later). Wanted, what isn't
    // got now DDM gets by itself once online (`tick`).
    if let Err(e) = mdm_tools::mpv::set_wanted(&tools, player_asked(std::env::args())) {
        tracing::warn!("setup: the player's choice couldn't be kept: {e}");
    }
    let all_there = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(get_for_setup(&tools, &net)),
        Err(e) => {
            say(Line::Failed("all", &e.to_string()));
            false
        }
    };
    mdm_crash::logs::flush(Duration::from_secs(2));
    if all_there {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

// ---- The build's step: --ship-helpers --------------------------------------------------------

/// The command line switch the build runs the built program with, then a folder:
/// tools/installer/build.ps1 puts the folder beside the program in the setup and zips
/// (`mdm_tools::shipped`).
pub const SHIP: &str = "--ship-helpers";

/// `dannexdownloadmanager --ship-helpers <folder>`: fill `<folder>` with the helpers DDM ships
/// (`mdm_tools::shipped::ship`: each checked as every install is), one line per helper on the
/// standard output ("yt-dlp 2026.12.05"). Exit code 0 once all are there. Nothing else of the app
/// runs: no data folder, no settings (a plain connection).
pub fn ship_main() -> std::process::ExitCode {
    let Some(out) = std::env::args_os().nth(2).map(PathBuf::from) else {
        eprintln!("usage: {SHIP} <folder>");
        return std::process::ExitCode::FAILURE;
    };
    let net = mdm_tools::net(mdm_engine::Proxy::default());
    let got = tokio::runtime::Runtime::new()
        .map_err(mdm_tools::Error::Io)
        .and_then(|rt| rt.block_on(mdm_tools::shipped::ship(&out, &net)));
    match got {
        Ok(list) => {
            let mut stdout = std::io::stdout();
            for (name, i) in list {
                let _ = writeln!(stdout, "{name} {}", i.version);
            }
            let _ = stdout.flush();
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("the helpers to ship couldn't be got: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Whether the setup's command line asks for the player ([`PLAYER`] after [`SWITCH`]).
fn player_asked(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().skip(1).any(|a| a == PLAYER)
}

/// [`setup_main`]'s work: true when nothing is missing at the end. The player is among the parts
/// once it is wanted ([`missing_parts`]).
async fn get_for_setup(dir: &Path, net: &mdm_engine::Options) -> bool {
    let look = dir.to_owned();
    let list = crate::launch::blocking_here(move || missing_parts(&look))
        .await
        .unwrap_or_default();
    say(Line::Helpers(list.len()));
    let started = Instant::now();
    for (k, h) in list.iter().enumerate() {
        say(Line::Get(h.name(), k + 1, list.len()));
        say(Line::Progress(overall(&list, k, 0.0)));
        let progress = Progress::default();
        let install = install_part(*h, dir, net, Some(&progress));
        tokio::pin!(install);
        let (mut last, mut moved) = (0u64, Instant::now());
        let mut every = tokio::time::interval(Duration::from_millis(250));
        let res = loop {
            tokio::select! {
                res = &mut install => break res.map_err(|e| e.to_string()),
                _ = every.tick() => {
                    let got = progress.got.load(Relaxed);
                    if got != last {
                        (last, moved) = (got, Instant::now());
                    }
                    let f = progress.fraction().map_or(0.0, f64::from);
                    say(Line::Progress(overall(&list, k, f)));
                    if moved.elapsed() >= STALL {
                        break Err(format!("nothing came for {} s", STALL.as_secs()));
                    }
                    if started.elapsed() >= AT_MOST {
                        break Err(format!("slower than {} minutes", AT_MOST.as_secs() / 60));
                    }
                }
            }
        };
        match res {
            Ok(got) => {
                tracing::info!("setup: {} {} ready", h.name(), got.version);
                say(Line::Ready(h.name(), &got.version));
            }
            Err(why) => {
                // The rest waits for DDM too: the network is the likely reason. What came of
                // this one is kept, and DDM's own download resumes it.
                tracing::warn!("setup: {} could not be downloaded: {why}", h.name());
                say(Line::Failed(h.name(), &why));
                return false;
            }
        }
    }
    say(Line::Progress(1000));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_grows_after_each_failure_up_to_ten_minutes() {
        let waits: Vec<u64> = (1..=8).map(|n| wait_after(n).as_secs()).collect();
        assert_eq!(waits, [15, 30, 60, 120, 240, 480, 600, 600]);
        assert_eq!(wait_after(1000), WAIT_AT_MOST);
    }

    /// A test copy downloads nothing by itself unless its script says so; a person's always does.
    #[test]
    fn a_test_copy_gets_nothing_by_itself() {
        assert!(fetches(false, false) && fetches(false, true));
        assert!(!fetches(true, false));
        assert!(fetches(true, true));
    }

    /// On a connection paid by the amount, what nobody asked for yet isn't got.
    #[tokio::test]
    async fn a_metered_connection_waits_until_a_video_is_wanted() {
        let look = Duration::from_millis(5);
        assert!(!wait_for_free_line(|| false, look).await);
        let left = std::cell::Cell::new(3);
        let paid = || left.replace(left.get() - 1) > 0;
        assert!(!wait_for_free_line(paid, look).await, "another connection");
        let waits = tokio::time::timeout(look * 20, wait_for_free_line(|| true, look));
        assert!(waits.await.is_err(), "nobody wants anything");
        nudge();
        assert!(wait_for_free_line(|| true, look).await);
        let all = vec![Part::Helper(Helper::YtDlp), Part::Player];
        assert_eq!(wanted_now(all.clone(), true), all[..1]);
        assert_eq!(wanted_now(all.clone(), false), all);
    }

    /// The setup reads these lines (mdm.iss `HelperLine`): their words and order are a contract.
    #[test]
    fn the_setup_reads_plain_lines() {
        assert_eq!(Line::Helpers(2).to_string(), "helpers 2");
        assert_eq!(Line::Get("yt-dlp", 1, 2).to_string(), "get yt-dlp 1 2");
        assert_eq!(Line::Progress(250).to_string(), "progress 250");
        assert_eq!(
            Line::Ready("ffmpeg", "9.0.20261126").to_string(),
            "ready ffmpeg 9.0.20261126"
        );
        assert_eq!(
            Line::Failed("yt-dlp", "network:\r\nno route").to_string(),
            "failed yt-dlp network:  no route"
        );
    }

    /// The bar moves by each helper's size: yt-dlp is the smaller part, ffmpeg the larger.
    #[test]
    fn the_bar_moves_by_size() {
        let both = [Part::Helper(Helper::YtDlp), Part::Helper(Helper::Ffmpeg)];
        assert_eq!(overall(&both, 0, 0.0), 0);
        assert_eq!(overall(&both, 0, 1.0), 231);
        assert_eq!(overall(&both, 1, 0.0), 231);
        assert_eq!(overall(&both, 1, 0.5), 615);
        assert_eq!(overall(&both, 1, 1.0), 1000);
        assert_eq!(overall(&both, 2, 0.0), 1000);
        assert_eq!(overall(&[Part::Helper(Helper::Ffmpeg)], 0, 0.25), 250);
        assert_eq!(overall(&[], 0, 0.0), 1000);
        // With the player: the helpers' share shrinks, the player comes last.
        let all = [
            Part::Helper(Helper::YtDlp),
            Part::Helper(Helper::Ffmpeg),
            Part::Player,
        ];
        assert_eq!(overall(&all, 2, 0.0), 748);
        assert_eq!(overall(&all, 2, 1.0), 1000);
    }

    /// `--install-helpers --player`: the setup's choice; the player's line names it as the log
    /// does (the setup shows only its generic line).
    #[test]
    fn the_setup_asks_for_the_player_with_its_switch() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(player_asked(args(&["ddm.exe", SWITCH, PLAYER])));
        assert!(!player_asked(args(&["ddm.exe", SWITCH])));
        assert!(!player_asked(args(&["--player"])), "the program's own name");
        assert_eq!(
            Line::Get(Part::Player.name(), 3, 3).to_string(),
            "get mpv 3 3"
        );
        assert_eq!(
            Line::Ready(Part::Player.name(), "0.42.0").to_string(),
            "ready mpv 0.42.0"
        );
    }

    /// The player is missing where DDM installs it while it is wanted (by default); not once the
    /// setup or Options said no.
    #[test]
    fn the_player_is_got_while_wanted() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            missing_parts(dir.path()).contains(&Part::Player),
            mdm_tools::mpv::installs()
        );
        mdm_tools::mpv::set_wanted(dir.path(), false).unwrap();
        assert!(!missing_parts(dir.path()).contains(&Part::Player));
    }

    /// Off-line (the adapter watch's `Down`), the background doesn't try; any other route is a
    /// network to try on.
    #[test]
    fn a_network_still_down_is_no_reason_to_try() {
        let down = mdm_engine::Route::Down {
            label: String::from("x"),
        };
        assert!(is_down(&down));
        assert!(!is_down(&mdm_engine::Route::Any));
    }
}
