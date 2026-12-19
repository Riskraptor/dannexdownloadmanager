use super::{Adapters, GPU, hooks, lost, testing};
use eframe::egui_wgpu::{RenderState, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The API's name in the log and the crash reports.
fn api() -> &'static str {
    GPU.map_or("wgpu", |g| g.name())
}

/// wgpu's errors go to the log instead of ending DDM (its default handler panics), and a
/// device lost while DDM runs (a driver update or reset: none of the three APIs recovers
/// by itself) starts DDM again, with the same API, or with OpenGL after a second loss
/// within 10 minutes.
pub fn watch_device(state: &RenderState) {
    let device = &state.device;
    device.on_uncaptured_error(Arc::new(|e| {
        tracing::error!("{}: {e}", api());
    }));
    device.set_device_lost_callback(|reason, message| {
        let testing = TEST_LOSS.load(Ordering::Relaxed);
        if (reason == wgpu::DeviceLostReason::Unknown || testing)
            && let Some(api) = GPU
        {
            lost(
                api,
                &format!("the graphics card was lost ({reason:?}: {message})"),
            );
        }
    });
    let _ = DRAWS.set((device.clone(), state.queue.clone()));
}

/// What draws, and what is sent to it.
static DRAWS: OnceLock<(wgpu::Device, wgpu::Queue)> = OnceLock::new();

/// Each main-window pass, before its frame is painted: wgpu notices a lost device here and
/// calls [`watch_device`]'s callback, before painting with it would fail.
pub fn poll() {
    if let Some((device, _)) = DRAWS.get() {
        let _ = device.poll(wgpu::PollType::Poll);
    }
}

/// A new window waits for the card ([`earlier_work_busy`]).
static WAITING: AtomicBool = AtomicBool::new(false);
/// The number of that wait, and of the last one whose work the card has done.
static ASKED: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);

/// How long a new window waits for the card at once, in the pass that brings it: a card in order
/// is done with the frame before within it.
const AT_ONCE: Duration = Duration::from_millis(40);

/// Has the card still work to do that DDM sent it before a new window first waited? wgpu makes a
/// window's surface only once all of it is done, and waits for that however long it takes. What
/// is drawn while the window waits isn't counted: it is never all done.
pub fn earlier_work_busy() -> bool {
    let Some((device, queue)) = DRAWS.get() else {
        return false;
    };
    if !WAITING.load(Ordering::Relaxed) {
        let done = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(AT_ONCE),
        });
        // Any other error (the card lost) isn't a wait: the window's own making says it.
        if !matches!(done, Err(wgpu::PollError::Timeout)) {
            return false;
        }
        WAITING.store(true, Ordering::Relaxed);
        let asked = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
        queue.on_submitted_work_done(move || DONE.store(asked, Ordering::Relaxed));
        return true;
    }
    let _ = device.poll(wgpu::PollType::Poll);
    let done = DONE.load(Ordering::Relaxed) >= ASKED.load(Ordering::Relaxed);
    if done {
        WAITING.store(false, Ordering::Relaxed);
    }
    !done
}

/// The new window opens all the same: the next one waits for the work sent by then.
pub fn stop_waiting() {
    WAITING.store(false, Ordering::Relaxed);
}

static TEST_LOSS: AtomicBool = AtomicBool::new(false);

/// `/show renderer-lost` (off-screen test copies): lose the device on purpose.
pub fn lose_device() {
    if let Some((device, _)) = DRAWS.get() {
        TEST_LOSS.store(true, Ordering::Relaxed);
        device.destroy();
        poll();
    }
}

pub fn options(adapters: Adapters) -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    let desc = &mut setup.instance_descriptor;
    // The system's API only, and nothing from WGPU_* variables: what draws is DDM's choice.
    desc.flags = wgpu::InstanceFlags::from_build_config();
    #[cfg(windows)]
    {
        desc.backends = wgpu::Backends::DX12;
        desc.backend_options = wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                // Windows' own compiler (d3dcompiler_47.dll): no dxcompiler.dll looked for
                // on the PATH, where any program could have put one.
                shader_compiler: wgpu::Dx12Compiler::Fxc,
                ..Default::default()
            },
            ..Default::default()
        };
    }
    // Vulkan's loader still reads its own variables (VK_ICD_FILENAMES, VK_LOADER_*): the
    // system's way to pick a driver, and the lab's to take it away (#206).
    #[cfg(target_os = "linux")]
    {
        desc.backends = wgpu::Backends::VULKAN;
    }
    #[cfg(target_os = "macos")]
    {
        desc.backends = wgpu::Backends::METAL;
    }
    setup.power_preference = wgpu::PowerPreference::LowPower;
    setup.native_adapter_selector = Some(Arc::new(move |list, surface| {
        let kinds: Vec<(wgpu::DeviceType, bool)> = list
            .iter()
            .map(|a| {
                let fits = surface.is_none_or(|s| a.is_surface_supported(s));
                (a.get_info().device_type, fits)
            })
            .collect();
        match super::choose(&kinds, adapters, cfg!(target_os = "macos")) {
            Some(i) => Ok(list[i].clone()),
            None => Err(format!(
                "no {} {} adapter among [{}]",
                match adapters {
                    Adapters::Hardware => "hardware",
                    Adapters::Software => "software",
                    Adapters::Any => "usable",
                    Adapters::Nothing => "(none wanted)",
                },
                api(),
                list.iter()
                    .map(|a| describe(&a.get_info()))
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
        }
    }));
    setup.device_descriptor = Arc::new(|_adapter| wgpu::DeviceDescriptor {
        label: Some("DDM"),
        required_limits: wgpu::Limits {
            // As eframe asks: windows as large as 4K and more.
            max_texture_dimension_2d: 8192,
            // Direct3D 12 keeps one descriptor heap this large, in the graphics card's memory
            // and a copy in DDM's: wgpu's default (a million, 32 MB each) is for games. egui
            // uses one per texture (icons, fonts, file icons): a few hundred. (Vulkan and
            // Metal size their pools by use; the cap costs them nothing.)
            max_non_sampler_bindings: 65_536,
            ..wgpu::Limits::default()
        },
        // Small memory blocks: a download manager's windows need little, and it often sits
        // in the tray.
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    });
    // A software renderer as a card (MDM_TEST_SOFTWARE_CARD=1) is said in the log.
    if testing("MDM_TEST_SOFTWARE_CARD") {
        tracing::info!("testing: a software renderer counts as a graphics card");
    }
    let mut config = WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    };
    // Its windows all present the same way: where not every one may wait for the screen, none
    // does, and DDM spaces its frames itself (hooks.rs).
    if hooks::swaps() != hooks::Swaps::AsMade {
        config.surface.present_mode = wgpu::PresentMode::AutoNoVsync;
    }
    config
}

pub fn describe(info: &wgpu::AdapterInfo) -> String {
    let mut s = format!("{} on {}", api(), info.name);
    let driver = [&info.driver, &info.driver_info]
        .into_iter()
        .filter(|d| !d.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if !driver.is_empty() {
        s.push_str(&format!(" (driver {driver})"));
    }
    if info.device_type == wgpu::DeviceType::Cpu {
        s.push_str(" [software]");
    }
    s
}
