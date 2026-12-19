//! The window that gets the Dannex Player when it is missing as the person plays: one click
//! installs it, with its progress, then it plays. Windows and macOS: DDM downloads it (checked,
//! `mdm_tools::mpv`); Linux: the system's package, installed through the package manager, the
//! desktop asking for the password (or said how, without one). A failure offers to try again;
//! the web browser only as a last fallback, for an MP4 or WebM file streamed from a torrent (a
//! file on the disk opens in the system's own program instead).

use std::sync::{Arc, LazyLock, Mutex};

use super::{Found, From, Plan};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

type Slot = Arc<Mutex<Option<Result<(), String>>>>;

enum State {
    /// Install it? (Install / Cancel.)
    Asking,
    /// Being installed: how far (Windows, macOS; unknown on Linux), and its outcome once done.
    Getting {
        progress: Arc<mdm_tools::update::Progress>,
        slot: Slot,
    },
    /// Installed: waiting for the look at the tools folder to see it, then it plays.
    Installed,
    /// It couldn't be installed: why.
    Failed(String),
    /// Linux without a way to install the package here: said how.
    Manual,
}

struct Getter {
    plan: Plan,
    state: State,
}

static GETTER: LazyLock<Mutex<Option<Getter>>> = LazyLock::new(Default::default);

/// Servers kept for the browser fallback's pages (until DDM closes, as the browser may reload).
static BROWSER: LazyLock<Mutex<Vec<super::server::Server>>> = LazyLock::new(Default::default);

/// Open the window for `plan` (the player is missing). One at a time: a later Play takes the
/// place of the one asked before.
pub fn ask(plan: Plan, unrunnable: bool) {
    let mut g = GETTER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if unrunnable {
        if let Some(old) = g.take() {
            dropped(&old.plan);
        }
        *g = Some(Getter {
            plan,
            state: State::Manual,
        });
        return;
    }
    // One already installing keeps going, with the newest plan to play.
    let state = match g.take() {
        Some(old) => {
            dropped(&old.plan);
            match old.state {
                s @ (State::Getting { .. } | State::Installed) => s,
                _ => State::Asking,
            }
        }
        None => State::Asking,
    };
    *g = Some(Getter { plan, state });
}

/// `plan` won't play (the window was closed, or another Play took its place): what waited for it
/// is told, as if its player had closed (a torrent watched without saving goes).
fn dropped(plan: &Plan) {
    super::tell(super::Event::Ended {
        item: plan.item,
        hash: plan.torrent.as_ref().map(|t| t.hash.clone()),
        watch: plan.watch.is_some(),
        left: Default::default(),
    });
}

/// How the player is got here.
fn by_package() -> bool {
    !mdm_tools::mpv::installs()
}

/// Start installing it: downloaded with DDM's engine (Windows, macOS), or the system's package
/// (Linux). The background's own install, if one is under way, is waited for (one at a time).
fn begin(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> State {
    let progress = Arc::new(mdm_tools::update::Progress::default());
    let slot: Slot = Arc::new(Mutex::new(None));
    let (p, s, ctx) = (progress.clone(), slot.clone(), ctx.clone());
    if by_package() {
        // The system's package: no download to count.
        #[cfg(target_os = "linux")]
        let _ = &p;
        #[cfg(target_os = "linux")]
        crate::launch::spawn("player-package", move || {
            let res = crate::unix::install_package("mpv").map_err(|e| match e {
                crate::unix::PackageError::NoTool => String::new(),
                crate::unix::PackageError::Failed => crate::i18n::t(
                    // i18n: why the Dannex Player couldn't be installed on Linux: the system's package manager failed, or the password wasn't given
                    "not installed",
                )
                .to_owned(),
            });
            super::tools_changed();
            *s.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
            ctx.request_repaint();
        });
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (p, s, ctx, rt);
            return State::Manual;
        }
    } else {
        rt.spawn(async move {
            let res = match mdm_tools::tools_dir() {
                Some(dir) => {
                    let res =
                        super::install_player(&dir, &crate::settings::own_net(), Some(&p)).await;
                    // Installed on purpose: kept up to date from now on.
                    if res.is_ok() {
                        let _ = mdm_tools::mpv::set_wanted(&dir, true);
                    }
                    res.map(|_| ()).map_err(|e| crate::errors::tools(&e))
                }
                None => Err(crate::i18n::t("no data folder").to_owned()),
            };
            *s.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
            ctx.request_repaint();
        });
    }
    State::Getting { progress, slot }
}

/// The entry `plan` starts at, when the web browser can play it from DDM's stream (an MP4 or
/// WebM file of a torrent).
fn browser_can(plan: &Plan) -> bool {
    plan.torrent.is_some()
        && plan.entries.get(plan.start).is_some_and(|e| {
            matches!(e.from, From::Torrent(_))
                && super::server::browser_mime(&e.name).is_some_and(|m| m.starts_with("video/"))
        })
}

/// Play `plan`'s first file in the web browser (the last fallback): a page on DDM's server.
fn in_browser(rt: &tokio::runtime::Handle, plan: &Plan) -> Result<(), String> {
    let (Some(t), Some(e)) = (&plan.torrent, plan.entries.get(plan.start)) else {
        return Err(String::new());
    };
    let From::Torrent(index) = e.from else {
        return Err(String::new());
    };
    let page = super::server::Page {
        title: e.name.clone(),
        // i18n: under the player of a torrent's video in the web browser (the last fallback when the Dannex Player can't be installed)
        line: crate::i18n::t(
            "Dannex Download Manager downloads this file in order while you watch or listen.",
        )
        .to_owned(),
        index,
        name: e.name.clone(),
    };
    let server = super::server::start(
        rt,
        Arc::new(super::server::TorrentFiles {
            torrents: t.torrents.clone(),
            hash: t.hash.clone(),
        }),
        t.names.clone(),
        Some(page),
        super::server::Tuning::default(),
    )
    .map_err(|e| e.to_string())?;
    crate::launch::open(server.page_url());
    BROWSER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(server);
    Ok(())
}

/// Draw the window if it is open; the plan and the player once it is installed (it plays then).
pub fn show(ctx: &egui::Context, rt: &tokio::runtime::Handle) -> Option<(Plan, Found)> {
    let mut guard = GETTER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let g = guard.as_mut()?;
    // The outcome of an install under way.
    if let State::Getting { slot, .. } = &g.state {
        let done = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        match done {
            Some(Ok(())) => g.state = State::Installed,
            Some(Err(why)) if why.is_empty() => g.state = State::Manual,
            Some(Err(why)) => g.state = State::Failed(why),
            None => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
        }
    }
    if matches!(g.state, State::Installed) {
        match super::found(Some(ctx)).and_then(|l| l.player) {
            Some(found) => {
                let g = guard.take()?;
                return Some((g.plan, found));
            }
            None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        }
    }
    let browser = browser_can(&g.plan);
    let disk = g
        .plan
        .entries
        .get(g.plan.start)
        .and_then(|e| match &e.from {
            From::Disk(p) => Some(p.clone()),
            From::Torrent(_) | From::Remote(_) => None,
        });
    let text = match &g.state {
        State::Asking if by_package() => crate::i18n::t(
            // i18n: the Dannex Player window on Linux, when it isn't installed yet: it uses the system's media player package, installed through the system (which asks for the password)
            "Install Dannex Player to play this. Your system asks for your password.",
        )
        .to_owned(),
        State::Asking => crate::i18n::t(
            // i18n: the Dannex Player window when it isn't installed yet (Windows, macOS): one click downloads it, then plays
            "Install Dannex Player to play this.",
        )
        .to_owned(),
        State::Getting { progress, .. } => {
            // i18n: the Dannex Player window while it is installed; a percentage may follow
            let msg = crate::i18n::t("Installing Dannex Player...");
            match progress
                .fraction()
                .or_else(|| crate::autohelpers::player_downloading().flatten())
            {
                Some(f) if !by_package() => {
                    format!("{msg} {}", crate::i18n::percent(f64::from(f.min(1.0)), 0))
                }
                _ => msg.to_owned(),
            }
        }
        State::Installed => crate::i18n::t("Installing Dannex Player...").to_owned(),
        State::Failed(why) => crate::i18n::fmt(
            // i18n: the Dannex Player window when it couldn't be installed, with the reason
            crate::i18n::t("Dannex Player couldn't be installed: {error}"),
            &[("error", why)],
        ),
        State::Manual if cfg!(target_os = "macos") => crate::i18n::t(
            // i18n: the Dannex Player window on a Mac whose macOS is older than the player's build: "brew install mpv" is a command (Homebrew's), not translated
            "Install it with Homebrew (brew install mpv), then press Play again.",
        )
        .to_owned(),
        State::Manual => crate::i18n::t(
            // i18n: the Dannex Player window on Linux when DDM can't install the system's package itself: "mpv" is the package's name, not translated
            "Install the \"mpv\" package, then press Play again.",
        )
        .to_owned(),
    };
    let getting = matches!(g.state, State::Getting { .. } | State::Installed);
    let fraction = match &g.state {
        State::Getting { progress, .. } if !by_package() => progress.fraction(),
        _ => None,
    };
    let failed = matches!(g.state, State::Failed(_));
    let manual = matches!(g.state, State::Manual);
    let asking = matches!(g.state, State::Asking);
    let mut act: Option<&'static str> = None;
    let out = window(
        ctx,
        "dannex-player-get",
        "Dannex Player",
        [420.0, 112.0],
        false,
        winui::BG(),
        |ui, o| {
            let p = ui.painter().clone();
            winui::paragraph(
                &p,
                o.x + 14.0,
                o.y + 26.0,
                &text,
                winui::TEXT(),
                o.x + 406.0,
                15.0,
            );
            if getting {
                winui::meter(&p, r(o, 14.0, 46.0, 392.0, 12.0), fraction.unwrap_or(0.0));
                if fraction.is_none() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
            // The row: the main action first, at the right edge Cancel or Close.
            let mut row: Vec<(&'static str, f32)> = Vec::new();
            if asking {
                row.push((
                    // i18n: button of the Dannex Player window: install it, then it plays
                    "Install", 120.0,
                ));
            }
            if failed {
                row.push((
                    // i18n: button of the Dannex Player window: install it again after a failure
                    "Try again",
                    91.0,
                ));
            }
            if (failed || manual) && browser {
                row.push((
                    // i18n: button of the Dannex Player window when it couldn't be installed: play the torrent's video in the web browser instead (MP4 and WebM only)
                    "Play in browser",
                    120.0,
                ));
            }
            if (failed || manual) && disk.is_some() {
                row.push((
                    // i18n: button of the Dannex Player window when it couldn't be installed: open the finished file in the system's own program for it
                    "Open", 120.0,
                ));
            }
            row.push((if asking || getting { "Cancel" } else { "Close" }, 91.0));
            let placed = winui::buttons_to_right(&p, 406.0, 6.0, &row, 200.0);
            for (i, ((label, _), at)) in row.iter().zip(&placed).enumerate() {
                let kind = if i == 0 && row.len() > 1 {
                    ButtonKind::Default
                } else {
                    ButtonKind::Normal
                };
                if winui::button(ui, r(o, at.0, 78.0, at.1, 23.0), label, kind, false, None)
                    .clicked()
                {
                    act = Some(label);
                }
            }
            if winui::escape_pressed(ui) {
                return Outcome::<()>::Closed;
            }
            if asking && winui::enter_pressed(ui) {
                act = Some("Install");
            }
            Outcome::Open
        },
    );
    match (out, act) {
        (Outcome::Closed, _) | (_, Some("Cancel" | "Close")) => {
            dropped(&g.plan);
            *guard = None;
        }
        (_, Some("Install" | "Try again")) => {
            g.state = begin(rt, ctx);
        }
        // The browser plays from DDM's server as long as DDM runs (a torrent watched without
        // saving goes at DDM's next start: nothing tells when a browser's tab closes).
        (_, Some("Play in browser")) => {
            if let Err(e) = in_browser(rt, &g.plan) {
                tracing::warn!("player: the browser couldn't play it: {e}");
                dropped(&g.plan);
            }
            *guard = None;
        }
        (_, Some("Open")) => {
            if let Some(path) = disk {
                crate::launch::open(path);
            }
            dropped(&g.plan);
            *guard = None;
        }
        _ => {}
    }
    None
}
