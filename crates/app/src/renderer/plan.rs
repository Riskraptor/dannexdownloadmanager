//! Which way to draw is tried first and which next, and why (the setting, a testing override, a
//! failure remembered), and the adapter chosen among the system's.

use super::*;

/// One way to start drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    OpenGl,
    /// The system's API ([`GPU`]).
    Gpu(Adapters),
}

impl Attempt {
    pub fn api(self) -> Api {
        match self {
            Attempt::OpenGl => Api::OpenGl,
            Attempt::Gpu(_) => GPU.unwrap_or(Api::OpenGl),
        }
    }

    pub(super) fn name(self) -> &'static str {
        match (self, GPU) {
            (Attempt::OpenGl, _) | (_, None) => "OpenGL",
            (Attempt::Gpu(Adapters::Software), Some(Api::Direct3D)) => "Direct3D 12 (WARP)",
            (Attempt::Gpu(Adapters::Software), Some(Api::Vulkan)) => "Vulkan (software)",
            (Attempt::Gpu(Adapters::Software), Some(Api::Metal)) => "Metal (software)",
            (Attempt::Gpu(_), Some(api)) => api.name(),
        }
    }
}

/// A testing override's name. Another system's API isn't built here: no attempt.
fn parse(name: &str) -> Option<Attempt> {
    let name = name.trim().to_ascii_lowercase();
    // `<name>-none` (off-screen test copies): that API, with no adapter at all.
    if let Some(base) = name.strip_suffix("-none") {
        return match parse(base) {
            Some(Attempt::Gpu(_)) if crate::offscreen() => Some(Attempt::Gpu(Adapters::Nothing)),
            _ => None,
        };
    }
    let (api, adapters) = match name.as_str() {
        "opengl" | "gl" | "glow" => return Some(Attempt::OpenGl),
        "direct3d" | "d3d" | "d3d12" | "dx12" => (Some(Api::Direct3D), Adapters::Hardware),
        "warp" => (Some(Api::Direct3D), Adapters::Software),
        "vulkan" | "vk" => (Some(Api::Vulkan), Adapters::Hardware),
        "vulkan-software" | "lavapipe" => (Some(Api::Vulkan), Adapters::Software),
        "metal" => (Some(Api::Metal), Adapters::Hardware),
        "gpu" | "wgpu" => (GPU, Adapters::Hardware),
        "software" => (GPU, Adapters::Software),
        _ => return None,
    };
    (api.is_some() && api == GPU).then_some(Attempt::Gpu(adapters))
}

/// The ways to try, in order, and whether the first is the user's choice of the system's API
/// (whose start is watched: see [`run`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub attempts: Vec<Attempt>,
    pub watched: bool,
    /// Why the first way is the one tried first, for the log and the crash reports.
    pub because: Because,
}

/// Why a plan's first way is tried first (#280: a report drawn with OpenGL where Direct3D is the
/// default must say why).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Because {
    /// Chosen in View → Draw with.
    Chosen,
    /// Nothing chosen (or another system's API): this system's default.
    Default,
    /// `/renderer` or `MDM_RENDERER`.
    Override,
    /// The system's API is the choice, but it failed here before: OpenGL until it is chosen
    /// again.
    FailedBefore,
}

impl Because {
    /// Its words after "Drawing with: …" (`api`: the system's API's name).
    pub(super) fn words(self, api: &str) -> String {
        match self {
            Because::Chosen => "chosen in View → Draw with".into(),
            Because::Default => "the default here".into(),
            Because::Override => "the testing override (/renderer, MDM_RENDERER)".into(),
            Because::FailedBefore => format!(
                "{api} failed here before: {}",
                FAILED_DETAILS
                    .lock()
                    .ok()
                    .and_then(|d| d.clone())
                    .unwrap_or_default()
            ),
        }
    }
}

/// What to try: the override if any, else the setting (or [`DEFAULT`]) unless the system's API
/// failed here before; then the other way. A graphics card's API falls back to OpenGL, then to
/// the API on a software renderer (Remote Desktop, a virtual machine: no card's driver, and
/// Windows' own OpenGL 1.1 can't draw DDM). Only OpenGL where wgpu isn't built.
pub fn plan(setting: Option<Api>, overridden: Option<&str>, failed_before: bool) -> Plan {
    let forced = overridden.and_then(|o| {
        let a = parse(o);
        if a.is_none() {
            tracing::warn!(
                "unknown renderer {o:?} (here: opengl{}): not used",
                GPU.map(|g| format!(", {}, software", g.key()))
                    .unwrap_or_default()
            );
        }
        a
    });
    let wants_gpu = Some(chosen(setting)) == GPU;
    let (first, because) = match forced {
        Some(a) => (a, Because::Override),
        None if wants_gpu && failed_before => (Attempt::OpenGl, Because::FailedBefore),
        None => (
            if wants_gpu {
                Attempt::Gpu(Adapters::Hardware)
            } else {
                Attempt::OpenGl
            },
            // Only this system's own choices count as chosen (chosen()).
            if setting.is_some_and(|s| s == chosen(setting)) {
                Because::Chosen
            } else {
                Because::Default
            },
        ),
    };
    let then: &[Attempt] = match first {
        Attempt::OpenGl => &[Attempt::Gpu(Adapters::Any)],
        Attempt::Gpu(Adapters::Hardware) if forced.is_none() => {
            &[Attempt::OpenGl, Attempt::Gpu(Adapters::Software)]
        }
        Attempt::Gpu(_) => &[Attempt::OpenGl],
    };
    let attempts: Vec<Attempt> = std::iter::once(first)
        .chain(then.iter().copied())
        .filter(|a| GPU.is_some() || *a == Attempt::OpenGl)
        .collect();
    Plan {
        watched: forced.is_none() && attempts.first() == Some(&Attempt::Gpu(Adapters::Hardware)),
        attempts,
        because,
    }
}

/// The testing override: `/renderer <name>` (or `--renderer`) among the arguments, else
/// `MDM_RENDERER`.
pub fn overridden(args: &[String]) -> Option<String> {
    args.iter()
        .position(|a| {
            a.trim_start_matches(['/', '-'])
                .eq_ignore_ascii_case("renderer")
        })
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var("MDM_RENDERER").ok())
        .filter(|s| !s.trim().is_empty())
}

/// The adapter to draw with, among (kind, can draw to the window) in the system's order (the
/// one showing the main screen first on Windows; Mesa's device-select layer puts the default
/// one, or `DRI_PRIME`'s, first on Linux): the first fitting one of the kinds `adapters`
/// allows. `integrated_first` (macOS, whose order puts no card first): of the cards, a built-in
/// one before a separate one, as macOS itself picks for a program that asks for little, so a
/// Mac's separate card can sleep.
#[cfg(gpu)]
pub(super) fn choose(
    list: &[(eframe::wgpu::DeviceType, bool)],
    adapters: Adapters,
    integrated_first: bool,
) -> Option<usize> {
    use eframe::wgpu::DeviceType;
    // MDM_TEST_NO_HARDWARE=1 (off-screen test copies): no graphics card's driver, only a
    // software renderer, as over Remote Desktop. MDM_TEST_SOFTWARE_CARD=1: the other way, a
    // software renderer taken for a card (lavapipe in the lab's virtual machines, which have no
    // graphics card, to check what a card's start does).
    let no_card = testing("MDM_TEST_NO_HARDWARE");
    let soft_card = testing("MDM_TEST_SOFTWARE_CARD");
    let hardware = |t: DeviceType| (t != DeviceType::Cpu || soft_card) && !no_card;
    let integrated = |t: DeviceType| t == DeviceType::IntegratedGpu && !no_card;
    let software = |t: DeviceType| t == DeviceType::Cpu;
    let first =
        |want: &dyn Fn(DeviceType) -> bool| list.iter().position(|&(t, fits)| fits && want(t));
    let card = || {
        integrated_first
            .then(|| first(&integrated))
            .flatten()
            .or_else(|| first(&hardware))
    };
    match adapters {
        Adapters::Hardware => card(),
        Adapters::Software => first(&software),
        Adapters::Any => card().or_else(|| first(&software)),
        Adapters::Nothing => None,
    }
}
