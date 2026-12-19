//! What draws the windows (#89, #206): OpenGL (eframe's glow), or the system's own graphics API
//! through eframe's wgpu with that one backend only ([`GPU`]): Direct3D 12 on Windows, Vulkan on
//! Linux (Wayland and X11 windows alike), Metal on macOS. View → Draw with picks one, from the
//! next start. Windows draws with Direct3D by default (#89); Linux and macOS keep OpenGL by
//! default until Vulkan and Metal have clean reports from real graphics cards (#206), as
//! Direct3D had before it became Windows' default.
//!
//! The windows always open: when the chosen way can't start (no driver for it, a virtual
//! machine, Remote Desktop), the other is tried, and the reason is logged. Every way is watched
//! the same (`Plan::watches`): a start that ends before its first frame (a crash or a kill inside
//! the driver) is remembered, and so is one whose first frame doesn't come within
//! [`FIRST_FRAME_WITHIN`] (DDM starts again), one lost twice, and one in whose driver DDM froze or
//! crashed (failure.rs). The next starts pass that way over, the last way left being the API on a
//! software renderer, until it is tried again after a while or a driver update, or is chosen
//! again; View → Draw with says why. A graphics card lost while DDM runs (a driver update or
//! reset) starts DDM again (lost.rs). The same code does all of this on every system: only [`GPU`]
//! and the backend in `gpu::options` differ.
//!
//! Testing overrides, in this order: `/renderer <name>` on the command line, then
//! `MDM_RENDERER=<name>`. Names: `opengl` (`gl`); `direct3d` (`d3d`) on Windows, `vulkan` (`vk`)
//! on Linux, `metal` on macOS, or `gpu` for whichever this system has; `warp` (Windows),
//! `vulkan-software` (`lavapipe`, Linux) or `software`: the system's API drawn by a software
//! renderer (Microsoft's WARP, Mesa's lavapipe), as on a computer without a graphics driver.
//! Another system's name is ignored.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

mod failure;
mod first_frame;
mod hooks;
mod lost;
mod plan;
#[cfg(test)]
mod tests;

pub use self::failure::*;
pub use self::first_frame::*;
pub use self::lost::*;
pub use self::plan::*;

/// A choice of View → Draw with, as saved in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Api {
    #[serde(rename = "opengl")]
    OpenGl,
    #[serde(rename = "direct3d")]
    Direct3D,
    #[serde(rename = "vulkan")]
    Vulkan,
    #[serde(rename = "metal")]
    Metal,
}

impl Api {
    /// Its name in the log and the crash reports (the menu's are translated texts, app.rs).
    pub fn name(self) -> &'static str {
        match self {
            Api::OpenGl => "OpenGL",
            Api::Direct3D => "Direct3D 12",
            Api::Vulkan => "Vulkan",
            Api::Metal => "Metal",
        }
    }

    /// The first part of its files' names in the data folder (`direct3d-failed.txt`…).
    fn key(self) -> &'static str {
        match self {
            Api::OpenGl => "opengl",
            Api::Direct3D => "direct3d",
            Api::Vulkan => "vulkan",
            Api::Metal => "metal",
        }
    }
}

/// The system's own graphics API, through wgpu (build.rs sets `gpu` where wgpu is built):
/// Direct3D 12 on Windows, Vulkan on Linux, Metal on macOS. None elsewhere (the BSDs: OpenGL
/// only).
pub const GPU: Option<Api> = if !cfg!(gpu) {
    None
} else if cfg!(windows) {
    Some(Api::Direct3D)
} else if cfg!(target_os = "macos") {
    Some(Api::Metal)
} else {
    Some(Api::Vulkan)
};

/// What draws when the user chose nothing (the settings' `renderer: None`): Direct3D on Windows
/// (#89), OpenGL elsewhere (#206: Vulkan and Metal are choices until real cards have tried them).
pub const DEFAULT: Api = if cfg!(windows) {
    Api::Direct3D
} else {
    Api::OpenGl
};

/// What the setting means here: OpenGL, or this system's API; [`DEFAULT`] when nothing was
/// chosen, or another system's API was (a settings file brought from another computer).
pub fn chosen(setting: Option<Api>) -> Api {
    setting
        .filter(|&a| a == Api::OpenGl || Some(a) == GPU)
        .unwrap_or(DEFAULT)
}

/// How long a watched start may take to its first frame before DDM starts again with the next way
/// (a driver stuck in its first present, a window that never shows). Generous: a slow computer
/// just after it starts (#57) can take seconds.
const FIRST_FRAME_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// Which graphics adapters a start with the system's API may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapters {
    /// A graphics card's driver only.
    Hardware,
    /// A software renderer only (Microsoft's WARP, Mesa's lavapipe).
    Software,
    /// A card first, else a software renderer: the last way to open the windows at all.
    Any,
    /// None at all: the API fails to start (`MDM_RENDERER=gpu-none`, or `direct3d-none`…, in
    /// off-screen test copies, to check the way back to OpenGL).
    Nothing,
}

/// What draws now (set once the window started), for View → Draw with.
static ACTIVE: OnceLock<Api> = OnceLock::new();

#[cfg(gpu)]
pub fn active() -> Option<Api> {
    ACTIVE.get().copied()
}

/// The system's API draws without a graphics card (WARP, lavapipe).
static SOFTWARE: AtomicBool = AtomicBool::new(false);

#[cfg(gpu)]
pub fn software() -> bool {
    SOFTWARE.load(Ordering::Relaxed)
}

/// Why a start failed, from eframe's error: no adapter, surface or pixel format for it (no driver,
/// `VK_ICD_FILENAMES` pointing at nothing, only a software renderer when a card was wanted), or
/// something else. None when it wasn't that way's doing (no display to open a window on).
fn why_failed(e: &eframe::Error) -> Option<Why> {
    if let eframe::Error::Winit(_) | eframe::Error::WinitEventLoop(_) = e {
        return None;
    }
    if let eframe::Error::NoGlutinConfigs(..) = e {
        return Some(Why::NoAdapter);
    }
    #[cfg(gpu)]
    {
        use eframe::egui_wgpu::WgpuError;
        if let eframe::Error::Wgpu(
            WgpuError::CustomNativeAdapterSelectionError(_)
            | WgpuError::RequestAdapterError(_)
            | WgpuError::CreateSurfaceError(_),
        ) = e
        {
            return Some(Why::NoAdapter);
        }
    }
    Some(Why::Other)
}

/// An OpenGL older than DDM's windows need, as it says (the cards of 2008 and before): it starts,
/// and draws garbage. Windows only: there the system's API has a software renderer behind it on
/// every computer; elsewhere an old card's Mesa draws what its version lacks itself.
fn too_old(gl: &eframe::glow::Context) -> Option<String> {
    use eframe::glow::HasContext as _;
    let v = gl.version();
    let mut version = (v.major, v.minor);
    // MDM_TEST_GL_VERSION=2.1 (off-screen test copies): what OpenGL says it is.
    if crate::offscreen()
        && let Ok(t) = std::env::var("MDM_TEST_GL_VERSION")
        && let Some((major, minor)) = t.split_once('.')
        && let (Ok(major), Ok(minor)) = (major.parse(), minor.parse())
    {
        version = (major, minor);
    }
    (cfg!(windows) && !v.is_embedded && version < (3, 0)).then(|| {
        format!(
            "OpenGL {}.{} is older than DDM's windows need (3.0)",
            version.0, version.1
        )
    })
}

/// Run eframe's window with each way of the plan until one starts. `options` makes the window's
/// options (each try needs its own); `creator` makes the app, once (a try that fails before
/// that leaves it for the next). Returns the last try's result.
pub fn run<A: eframe::App + 'static>(
    name: &str,
    plan: &Plan,
    options: impl Fn() -> eframe::NativeOptions,
    creator: impl FnOnce(&eframe::CreationContext<'_>) -> A,
) -> eframe::Result {
    let creator = std::rc::Rc::new(std::cell::RefCell::new(Some(creator)));
    RESTARTS.store(plan.restarts, Ordering::Relaxed);
    let mut result = Ok(());
    let mut instead: Option<String> = None;
    for (n, &attempt) in plan.attempts.iter().enumerate() {
        let watched = plan.watches(attempt);
        // A watched start must show its first frame in time, or DDM starts again.
        if watched {
            watch(attempt);
        }
        let mut opts = options();
        configure(&mut opts, attempt);
        tracing::info!("drawing with {}", attempt.name());
        let make = creator.clone();
        // Why this way: the plan's reason for its first, the last one's failure for another.
        let why_not = match &instead {
            Some(w) => w.clone(),
            None => plan.because.words(),
        };
        // Drawn with all the same when nothing else is left.
        let last = n + 1 == plan.attempts.len();
        let old = std::rc::Rc::new(std::cell::Cell::new(false));
        let is_old = old.clone();
        result = eframe::run_native(
            name,
            opts,
            Box::new(move |cc| {
                if let Some(gl) = cc.gl.as_ref().filter(|_| !last)
                    && let Some(why) = too_old(gl)
                {
                    is_old.set(true);
                    return Err(why.into());
                }
                let make = make.borrow_mut().take().ok_or("the app was already made")?;
                started(cc, attempt, why_not);
                // Making the app is DDM's own work, not the API's: off the first frame's clock.
                own_work_begin();
                let t = std::time::Instant::now();
                let app = make(cc);
                app_made(t.elapsed());
                own_work_end();
                Ok(Box::new(app))
            }),
        );
        // A failure after the app was made is the app's own (or a later one): no retry.
        let Err(e) = &result else { break };
        if creator.borrow().is_none() {
            break;
        }
        watch_over();
        let why = format!("{} didn't start: {e}", attempt.name());
        tracing::warn!("{why}");
        let reason = if old.get() {
            Some(Why::TooOld)
        } else {
            why_failed(e)
        };
        // A software renderer's is no failure of the card's.
        if let Some(reason) = reason
            && attempt != Attempt::Gpu(Adapters::Software)
        {
            let details = e.to_string();
            if watched {
                remember(attempt.api(), reason, &details);
            } else {
                note(attempt.api(), reason, &details);
            }
        }
        instead = Some(why);
    }
    result
}

/// The window's options for one way of drawing.
fn configure(opts: &mut eframe::NativeOptions, attempt: Attempt) {
    opts.viewport_hooks = Some(std::sync::Arc::new(hooks::Hooks));
    match attempt {
        Attempt::OpenGl => {
            opts.renderer = eframe::Renderer::Glow;
            // MDM_TEST_NO_OPENGL=1 (off-screen test copies): a pixel format no OpenGL has, as on
            // a computer whose only OpenGL is Windows' own 1.1 (Remote Desktop, a VM).
            if testing("MDM_TEST_NO_OPENGL") {
                opts.multisampling = 255;
                opts.depth_buffer = 255;
                opts.stencil_buffer = 255;
            }
        }
        #[cfg(gpu)]
        Attempt::Gpu(adapters) => {
            opts.renderer = eframe::Renderer::Wgpu;
            opts.wgpu_options = gpu::options(adapters);
        }
        // Not built here (plan() never asks for it).
        #[cfg(not(gpu))]
        Attempt::Gpu(_) => opts.renderer = eframe::Renderer::Glow,
    }
}

/// The app is being made: what draws is known.
/// `why`: why this way (the plan's reason, or why the way before it didn't start).
fn started(cc: &eframe::CreationContext<'_>, attempt: Attempt, why: String) {
    #[cfg(gpu)]
    let gpu = cc
        .wgpu_render_state
        .as_ref()
        .map(|rs| gpu::describe(&rs.adapter.get_info()));
    #[cfg(not(gpu))]
    let gpu: Option<String> = None;
    // OpenGL names its card and driver too (#280: a freeze inside Intel's OpenGL driver came
    // with "OpenGL" alone).
    #[cfg(unix)]
    use crate::unix::gl_driver;
    #[cfg(windows)]
    use crate::win32::gl_driver;
    let detail = gpu
        .or_else(|| {
            cc.gl
                .as_ref()
                .map(|gl| format!("{} on {}", attempt.name(), gl_driver(gl)))
        })
        .unwrap_or_else(|| attempt.name().to_owned());
    tracing::info!(
        "drawing with {detail}, {} ms after start ({why})",
        since_start()
    );
    // The crash reports say it, and why ("OpenGL on Intel(R) UHD Graphics 620 (4.6.0 - Build …)
    // — Direct3D 12 failed here before: …").
    crate::crash::renderer(&format!("{detail} — {why}"));
    // Errors are logged, not panics, and a lost graphics card starts DDM again.
    #[cfg(gpu)]
    if let Some(rs) = &cc.wgpu_render_state {
        gpu::watch_device(rs);
    }
    SOFTWARE.store(
        attempt != Attempt::OpenGl && detail.ends_with("[software]"),
        Ordering::Relaxed,
    );
    let _ = ACTIVE.set(attempt.api());
}

/// eframe's wgpu set up for the system's API only: Direct3D 12, Vulkan or Metal.
#[cfg(gpu)]
mod gpu;
