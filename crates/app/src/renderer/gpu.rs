use super::{
    Adapters, DRAWN, FIRST_FRAME_WITHIN, GPU, Why, clock_counted, file, remember_failure, testing,
};
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// The API's name in the log and the crash reports.
fn api() -> &'static str {
    GPU.map_or("wgpu", |g| g.name())
}

/// The try under way is the system's API's (a failed one goes on to OpenGL in the same
/// process).
pub static TRYING: AtomicBool = AtomicBool::new(false);

/// The first frame of this start must come within [`FIRST_FRAME_WITHIN`]; if it doesn't (a
/// driver stuck in its first present, a window left black), the API is remembered as failed
/// and DDM starts again, drawing with OpenGL.
pub fn watch_first_frame() {
    let _ = std::thread::Builder::new()
        .name("first frame watch".into())
        .spawn(|| {
            // The API's time only: DDM's own work meanwhile isn't counted (#280).
            let mut within = FIRST_FRAME_WITHIN;
            let mut since = cpu_times();
            loop {
                let over = clock_counted().is_some_and(|d| d >= within);
                if DRAWN.load(Ordering::Relaxed) || !TRYING.load(Ordering::Relaxed) {
                    return;
                }
                if !over {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                // A computer too busy for the driver to draw (other programs' work: six builds at
                // 93 % kept the first frame back 23 s, 2026-12-02) is not a broken driver: waited
                // for longer, up to FIRST_FRAME_MOST, while it stays that busy.
                let now = cpu_times();
                let busy = busy_share(since, now);
                if busy.is_some_and(|b| b >= BUSY) && within < FIRST_FRAME_MOST {
                    tracing::info!(
                        "{}: no first frame within {} s, the computer {:.0} % busy: waiting longer",
                        api(),
                        within.as_secs(),
                        busy.unwrap_or(0.0) * 100.0
                    );
                    within = (within + FIRST_FRAME_WITHIN).min(FIRST_FRAME_MOST);
                    since = now;
                    continue;
                }
                break;
            }
            let why = format!(
                "{} drew no first frame within {} s ({} s after start)",
                api(),
                FIRST_FRAME_WITHIN.as_secs(),
                super::since_start() / 1000
            );
            remember_failure(Why::NoFirstFrame, &why);
            // Remembered as this reason, not as a start that ended before its first frame.
            if let Some(f) = file(super::STARTING) {
                let _ = std::fs::remove_file(f);
            }
            start_again(&why);
        });
}

/// How busy the whole computer must have been (a share of its processors' time) for a late first
/// frame to be put down to it rather than to the driver.
const BUSY: f32 = 0.85;
/// The longest a busy computer's first frame is waited for.
const FIRST_FRAME_MOST: Duration = Duration::from_secs(60);

/// The whole computer's processor time so far, (idle, total) (win32.rs, unix.rs).
fn cpu_times() -> Option<(u64, u64)> {
    #[cfg(windows)]
    return crate::win32::cpu_times();
    #[cfg(unix)]
    return crate::unix::cpu_times();
    #[cfg(not(any(windows, unix)))]
    None
}

/// How busy the computer was between two readings of [`cpu_times`] (0 to 1); None without both.
fn busy_share(before: Option<(u64, u64)>, after: Option<(u64, u64)>) -> Option<f32> {
    let ((idle0, total0), (idle1, total1)) = (before?, after?);
    let total = total1.checked_sub(total0).filter(|t| *t > 0)?;
    let idle = idle1.saturating_sub(idle0).min(total);
    Some(1.0 - idle as f32 / total as f32)
}

/// When the graphics card is lost twice this close together, the API counts as failing.
const LOST_AGAIN_WITHIN: Duration = Duration::from_secs(600);
/// When the card was last lost (its time inside).
const LOST: &str = "lost";

/// wgpu's errors go to the log instead of ending DDM (its default handler panics), and a
/// device lost while DDM runs (a driver update or reset: none of the three APIs recovers
/// by itself) starts DDM again, with the same API, or with OpenGL after a second loss
/// within 10 minutes.
pub fn watch_device(device: &wgpu::Device) {
    device.on_uncaptured_error(Arc::new(|e| {
        tracing::error!("{}: {e}", api());
    }));
    device.set_device_lost_callback(|reason, message| {
        let testing = TEST_LOSS.load(Ordering::Relaxed);
        if reason != wgpu::DeviceLostReason::Unknown && !testing {
            return;
        }
        let why = format!("the graphics card was lost ({reason:?}: {message})");
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let last = file(LOST)
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| t.trim().parse::<u64>().ok());
        if last.is_some_and(|t| now.saturating_sub(t) < LOST_AGAIN_WITHIN.as_secs()) {
            remember_failure(Why::LostTwice, &format!("{why}, twice within 10 minutes"));
        } else if let Some(f) = file(LOST) {
            let _ = std::fs::write(f, now.to_string());
        }
        start_again(&why);
    });
    let _ = DEVICE.set(device.clone());
}

static DEVICE: std::sync::OnceLock<wgpu::Device> = std::sync::OnceLock::new();

/// Each main-window pass, before its frame is painted: wgpu notices a lost device here and
/// calls [`watch_device`]'s callback, before painting with it would fail.
pub fn poll() {
    if let Some(d) = DEVICE.get() {
        let _ = d.poll(wgpu::PollType::Poll);
    }
}
static TEST_LOSS: AtomicBool = AtomicBool::new(false);

/// `/show renderer-lost` (off-screen test copies): lose the device on purpose.
pub fn lose_device() {
    if let Some(d) = DEVICE.get() {
        TEST_LOSS.store(true, Ordering::Relaxed);
        d.destroy();
        poll();
    }
}

/// End this copy and start DDM again: the new one waits for this one to be gone (as after
/// an update), and draws as the failure markers now say.
fn start_again(why: &str) {
    tracing::warn!("{why}: starting DDM again");
    // The AppImage file itself on Linux (this program sits in its temporary mount).
    #[cfg(windows)]
    let program = std::env::current_exe().ok();
    #[cfg(unix)]
    let program = crate::unix::program();
    let started = program.and_then(|exe| {
        std::process::Command::new(exe)
            .arg(crate::update::UPDATED)
            // An override would bring the same failure back.
            .env_remove("MDM_RENDERER")
            .spawn()
            .ok()
    });
    if started.is_none() {
        tracing::error!("DDM couldn't start again");
    }
    crate::crash::clean_exit();
    // The window thread may be stuck in the driver: end at once, without unwinding.
    #[cfg(windows)]
    crate::win32::end_process(std::process::id());
    #[cfg(unix)]
    crate::unix::end_process(std::process::id());
    std::process::exit(1);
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
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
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

#[cfg(test)]
mod busy_tests {
    use super::busy_share;

    #[test]
    fn how_busy_the_computer_was_between_two_readings() {
        let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
        assert!(near(busy_share(Some((100, 1000)), Some((150, 2000))), 0.95));
        assert!(near(busy_share(Some((100, 1000)), Some((1000, 2000))), 0.1));
        // No time passed, or a reading missing: unknown.
        assert_eq!(busy_share(Some((100, 1000)), Some((100, 1000))), None);
        assert_eq!(busy_share(None, Some((1, 2))), None);
    }
}
