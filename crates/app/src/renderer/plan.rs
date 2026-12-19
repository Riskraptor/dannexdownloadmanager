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

/// The ways to try, in order (see [`run`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub attempts: Vec<Attempt>,
    /// Its starts are watched ([`Plan::watches`]): not with a testing override.
    pub watched: bool,
    /// DDM starts again when the graphics card is lost.
    pub restarts: bool,
    /// The ways known to fail here.
    pub failed: Failed,
    /// Why the first way is the one tried first, for the log and the crash reports.
    pub because: Because,
}

impl Plan {
    /// The same for the crash monitor's report window: it only draws, and what happens to it says
    /// nothing of DDM's own start.
    pub fn for_the_report(self) -> Plan {
        Plan {
            watched: false,
            restarts: false,
            ..self
        }
    }

    /// Is a start with this way watched, and its failure remembered? Not one known to fail that is
    /// tried as the last way left, nor the software renderer: DDM would start again and again.
    pub(super) fn watches(&self, attempt: Attempt) -> bool {
        self.watched
            && GPU.is_some()
            && match attempt {
                Attempt::OpenGl => !self.failed.opengl,
                Attempt::Gpu(Adapters::Hardware | Adapters::Any) => !self.failed.gpu,
                Attempt::Gpu(Adapters::Software | Adapters::Nothing) => false,
            }
    }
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
    /// This way is the choice (or the default), but it failed here before: passed over for a while
    /// (failure.rs).
    FailedBefore(Api),
}

impl Because {
    /// Its words after "Drawing with: …".
    pub(super) fn words(self) -> String {
        match self {
            Because::Chosen => "chosen in View → Draw with".into(),
            Because::Default => "the default here".into(),
            Because::Override => "the testing override (/renderer, MDM_RENDERER)".into(),
            Because::FailedBefore(api) => {
                format!("{} failed here before: {}", api.name(), details(api))
            }
        }
    }
}

/// What to try: the override if any, else the setting (or [`DEFAULT`]) unless it failed here
/// before; then the other way, and last the system's API on a software renderer (Remote Desktop, a
/// virtual machine: no card's driver, and Windows' own OpenGL 1.1 can't draw DDM). With both known
/// to fail here the software renderer comes first; they stay behind it, so that the windows open
/// wherever anything draws. Only OpenGL where wgpu isn't built.
pub fn plan(setting: Option<Api>, overridden: Option<&str>, failed: Failed) -> Plan {
    const CARD: Attempt = Attempt::Gpu(Adapters::Hardware);
    const SOFTWARE: Attempt = Attempt::Gpu(Adapters::Software);
    const ANY: Attempt = Attempt::Gpu(Adapters::Any);
    const GL: Attempt = Attempt::OpenGl;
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
    let choice = chosen(setting);
    let (attempts, because) = match forced {
        Some(GL) => (vec![GL, ANY], Because::Override),
        Some(a) => (vec![a, GL], Because::Override),
        None => (
            match (Some(choice) == GPU, failed.gpu, failed.opengl) {
                (true, false, false) => vec![CARD, GL, SOFTWARE],
                (_, false, true) => vec![CARD, SOFTWARE, GL],
                (false, false, false) => vec![GL, ANY],
                (_, true, false) => vec![GL, SOFTWARE, CARD],
                (_, true, true) => vec![SOFTWARE, GL, CARD],
            },
            if GPU.is_some() && failed.has(choice) {
                Because::FailedBefore(choice)
            // Only this system's own choices count as chosen (chosen()).
            } else if setting == Some(choice) {
                Because::Chosen
            } else {
                Because::Default
            },
        ),
    };
    Plan {
        attempts: attempts
            .into_iter()
            .filter(|a| GPU.is_some() || *a == GL)
            .collect(),
        watched: forced.is_none(),
        restarts: true,
        failed,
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
