//! A graphics card's driver at the top of a stack. When the window thread freezes or crashes
//! inside the driver while DDM draws, the report blames the driver, not DDM. Every report of
//! that kind gets the same name per driver, so they are filed together. Seen in DDM 2.2.0:
//! NVIDIA's Direct3D 12 driver didn't answer a buffer request for over 8 s while the display
//! woke.

use crate::analyze::Frame;

/// The graphics driver the thread was in, if any. It is the first driver module above the
/// first of the program's own frames (`main`, its module; wgpu and egui are linked into it;
/// with no module list, the first Rust function). The system's waits above the driver
/// (ntdll.dll, KERNELBASE.dll) and the graphics runtimes between it and DDM (D3D12Core.dll,
/// dxgi.dll, opengl32.dll, the Vulkan loader) don't change that.
pub fn on_top<'a>(frames: &'a [Frame], main: Option<&str>) -> Option<&'a str> {
    let own = |f: &Frame| match main {
        Some(m) => f.module.as_deref() == Some(m),
        None => f.function.as_deref().is_some_and(|n| n.contains("::")),
    };
    frames
        .iter()
        .take_while(|f| !own(f))
        .filter_map(|f| f.module.as_deref())
        .find(|m| is_driver(m))
}

/// A module of a graphics card's driver, the part that runs in the program: Direct3D, OpenGL,
/// Vulkan and Metal from NVIDIA, AMD, Intel, Qualcomm and Apple, and Mesa's. Software renderers
/// (WARP, llvmpipe, lavapipe) are not drivers here: they run on the processor like the rest of
/// DDM.
pub fn is_driver(module: &str) -> bool {
    // The file's name only, whichever separator the path has.
    let name = module
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(module)
        .to_ascii_lowercase();
    const STARTS: &[&str] = &[
        // NVIDIA, Windows: Direct3D 10-12, Direct3D 9, OpenGL and Vulkan, their shader compiler.
        "nvwgf2um",
        "nvd3dum",
        "nvoglv",
        "nvldumd",
        "nvgpucomp",
        "nvumdshim",
        // AMD, Windows: Direct3D 12, 11 and 9, OpenGL, Vulkan.
        "amdxc",
        "amdxn",
        "amdxx",
        "atidxx",
        "atiumd",
        "aticfx",
        "atio6axx",
        "atig6",
        "amdvlk",
        // Intel, Windows: Direct3D 12, 11 and 9, OpenGL, Vulkan, the shader compiler.
        "igd10",
        "igd11",
        "igd12",
        "igdumd",
        "igdusc",
        "igdgmm",
        "igc64",
        "igvk",
        "ig4icd",
        "ig7icd",
        "ig75icd",
        "ig8icd",
        "ig9icd",
        "ig11icd",
        // Qualcomm (Windows on Arm).
        "qcdx",
        "qcvk",
        "qcgl",
        // Linux: NVIDIA's own driver, and Mesa's for each card.
        "libnvidia-",
        "libglx_nvidia",
        "libegl_nvidia",
        "libvulkan_radeon",
        "libvulkan_intel",
        "libvulkan_nouveau",
        "radeonsi_dri",
        "r600_dri",
        "iris_dri",
        "crocus_dri",
        "i965_dri",
        "nouveau_dri",
        "libgallium",
        "libdrm_amdgpu",
        "libdrm_intel",
        "libdrm_nouveau",
        // macOS: Apple's, AMD's and NVIDIA's Metal drivers.
        "agxmetal",
        "amdradeonx",
        "amdmtl",
        "geforcemtl",
    ];
    STARTS.iter().any(|s| name.starts_with(s))
        // Intel's Metal drivers on older Macs (AppleIntelKBLGraphicsMTLDriver).
        || (name.starts_with("appleintel") && name.contains("mtldriver"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(module: &str, function: Option<&str>) -> Frame {
        Frame {
            function: function.map(str::to_owned),
            module: Some(module.to_owned()),
            ..Default::default()
        }
    }

    /// 2.2.0's report: NVIDIA's Direct3D 12 driver waits in the system under wgpu's buffer
    /// request, which egui's painter made, which a window message started.
    #[test]
    fn the_driver_under_the_systems_wait_and_above_ddm() {
        let exe = "dannexdownloadmanager.exe";
        let frames = [
            at("ntdll.dll", None),
            at("KERNELBASE.dll", None),
            at("nvwgf2umx.dll", None),
            at("D3D12Core.dll", None),
            at(exe, Some("wgpu_hal::dx12::suballocation::create_buffer")),
            at(
                exe,
                Some("egui_wgpu::winit::Painter::paint_and_update_textures"),
            ),
            at(
                exe,
                Some("dannexdownloadmanager::win32::frame::main_minimize_proc"),
            ),
        ];
        assert_eq!(on_top(&frames, Some(exe)), Some("nvwgf2umx.dll"));
        // DDM's own code above the driver: DDM's freeze, wherever the driver sits below.
        let mut ours = frames.to_vec();
        ours.insert(0, at(exe, Some("dannexdownloadmanager::app::App::dialogs")));
        assert_eq!(on_top(&ours, Some(exe)), None);
        // No driver at all: a lock of the system's.
        assert_eq!(on_top(&frames[..2], Some(exe)), None);
    }

    #[test]
    fn drivers_are_known_by_their_files_and_software_renderers_are_not() {
        for d in [
            "nvwgf2umx.dll",
            r"C:\Windows\System32\DriverStore\FileRepository\nv_dispi.inf_amd64\nvoglv64.dll",
            "amdxc64.dll",
            "atio6axx.dll",
            "igd12umd64.dll",
            "ig9icd64.dll",
            "qcdx12arm64xum.dll",
            "/usr/lib/x86_64-linux-gnu/libnvidia-glcore.so.550.54",
            "/usr/lib/x86_64-linux-gnu/dri/radeonsi_dri.so",
            "libgallium-24.2.8-1ubuntu1.so",
            "AGXMetalG14X",
            "AppleIntelKBLGraphicsMTLDriver",
        ] {
            assert!(is_driver(d), "{d}");
        }
        for not in [
            "d3d10warp.dll",
            "D3D12Core.dll",
            "dxgi.dll",
            "opengl32.dll",
            "vulkan-1.dll",
            "libvulkan_lvp.so",
            "swrast_dri.so",
            "ntdll.dll",
            "dannexdownloadmanager.exe",
        ] {
            assert!(!is_driver(not), "{not}");
        }
    }
}
