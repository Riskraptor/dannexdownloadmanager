//! The player as installed: found beside the window (DDM's own build, else the system's),
//! installed one at a time, and kept up to date once per session.

use super::*;

/// The player found: its program, its version, and whether it is DDM's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub exe: PathBuf,
    pub version: (u32, u32),
    pub own: bool,
}

/// What a look at the tools folder found: the player (none: missing), and whether it is wanted
/// (the setup's choice).
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub player: Option<Found>,
    pub wanted: bool,
    /// DDM's own build is there but doesn't run here (a Mac older than the build's macOS): the
    /// window that gets the player says how to get the system's instead.
    pub unrunnable: bool,
}

static FOUND: LazyLock<crate::launch::Asked<(), Look>> = LazyLock::new(Default::default);

/// The player as last found, read beside the window (#743); None until a first look answers.
pub fn found(repaint: Option<&egui::Context>) -> Option<Look> {
    FOUND.get(
        &(),
        Duration::from_secs(30),
        Duration::ZERO,
        repaint,
        |_| look(),
    )
}

/// The player was installed or updated: looked at again.
pub fn tools_changed() {
    FOUND.again();
    let _ = found(None);
}

/// Reads the disk (and asks a player its version): for a thread other than the window's.
fn look() -> Look {
    let Some(dir) = mdm_tools::tools_dir() else {
        return Look {
            player: None,
            wanted: false,
            unrunnable: false,
        };
    };
    let found = |i: mdm_tools::Installed| {
        let own = !i.is_system();
        // DDM's own on Windows by its version's name; elsewhere it is asked (a Mac's build may
        // not run on an older macOS: then the system's, Homebrew's, is looked for).
        let version = if own && cfg!(windows) {
            let mut p = i.version.split('.').filter_map(|n| n.parse().ok());
            (p.next().unwrap_or(0), p.next().unwrap_or(0))
        } else {
            mdm_tools::mpv::ask_version(&i.exe)?
        };
        Some(Found {
            exe: i.exe,
            version,
            own,
        })
    };
    let mut unrunnable = false;
    let player = mdm_tools::mpv::installed(&dir).and_then(|i| {
        let own = !i.is_system();
        found(i).or_else(|| {
            unrunnable |= own;
            None
        })
    });
    #[cfg(target_os = "macos")]
    let player = player.or_else(|| found(mdm_tools::mpv::system()?));
    Look {
        unrunnable: unrunnable && player.is_none(),
        player,
        wanted: mdm_tools::mpv::wanted(&dir),
    }
}

/// Whether the player was chosen in the setup and is still missing where DDM installs it (the
/// background gets it, `autohelpers`). Never waits.
pub fn wanted_but_missing() -> bool {
    mdm_tools::mpv::installs() && found(None).is_some_and(|l| l.wanted && l.player.is_none())
}

/// Options → Archives → Dannex Player: get it by itself, and keep it up to date, or not. Written
/// beside the window; the look answers it then (the checkbox follows).
pub fn set_wanted(on: bool) {
    let Some(dir) = mdm_tools::tools_dir() else {
        return;
    };
    crate::launch::spawn("player-choice", move || {
        if let Err(e) = mdm_tools::mpv::set_wanted(&dir, on) {
            tracing::warn!("player: the choice couldn't be kept: {e}");
        }
        tools_changed();
    });
}

/// One install of the player at a time (the setup's background and the play window's).
static INSTALLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Install (or update) the player into `dir`, counted into `progress`.
pub async fn install_player(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&mdm_tools::update::Progress>,
) -> Result<mdm_tools::Installed, mdm_tools::Error> {
    let _one = INSTALLING.lock().await;
    let res = mdm_tools::mpv::install_latest(dir, net, progress).await;
    match &res {
        Ok(i) => tracing::info!("player: mpv {} is ready ({})", i.version, i.exe.display()),
        Err(e) => tracing::warn!("player: mpv could not be installed: {e}"),
    }
    tools_changed();
    res
}

/// Keep DDM's own player current, as yt-dlp is: once per session, after a first play, the
/// newest release is fetched in the background (checked against GitHub's digest, switched
/// atomically, the previous version kept; a player playing keeps its files). Quiet: a failure
/// leaves the installed one.
pub(super) fn refresh_once(rt: &tokio::runtime::Handle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    let Some(dir) = mdm_tools::tools_dir() else {
        return;
    };
    // Not over a metered connection: a later play asks again.
    if crate::network::own_downloads_wait() {
        return;
    }
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    rt.spawn(async move {
        let look = dir.clone();
        // DDM's own, and still wanted (Options: kept up to date).
        let own = crate::launch::blocking_here(move || {
            mdm_tools::mpv::refreshable(&look) && mdm_tools::mpv::wanted(&look)
        })
        .await
        .unwrap_or(false);
        if own {
            let _ = install_player(&dir, &crate::settings::own_net(), None).await;
        }
    });
}
