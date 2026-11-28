use super::*;

#[test]
fn the_setting_or_an_override_then_the_other_way() {
    let gpu = Attempt::Gpu(Adapters::Hardware);
    let any = Attempt::Gpu(Adapters::Any);
    let soft = Attempt::Gpu(Adapters::Software);
    let Some(api) = GPU else {
        // No wgpu here: OpenGL whatever was asked.
        for p in [
            plan(None, None, false),
            plan(Some(Api::Vulkan), None, false),
            plan(None, Some("gpu"), false),
        ] {
            assert_eq!(p.attempts, [Attempt::OpenGl]);
            assert!(!p.watched);
        }
        return;
    };
    // The system's API chosen: it, watched; OpenGL behind it, then a software renderer.
    let p = plan(Some(api), None, false);
    assert_eq!(p.attempts, [gpu, Attempt::OpenGl, soft]);
    assert!(p.watched);
    // ... unless it failed here before.
    let p = plan(Some(api), None, true);
    assert_eq!(p.attempts, [Attempt::OpenGl, any]);
    assert!(!p.watched);
    // Nothing chosen: Direct3D on Windows (#89), OpenGL on Linux and macOS (#206).
    let p = plan(None, None, false);
    if cfg!(windows) {
        assert_eq!(p.attempts, [gpu, Attempt::OpenGl, soft]);
        assert!(p.watched);
        assert_eq!(plan(None, None, true).attempts, [Attempt::OpenGl, any]);
    } else {
        assert_eq!(p.attempts, [Attempt::OpenGl, any]);
        assert!(!p.watched);
    }
    // OpenGL chosen: kept, the system's API only if OpenGL can't start.
    let p = plan(Some(Api::OpenGl), None, false);
    assert_eq!(p.attempts, [Attempt::OpenGl, any]);
    assert!(!p.watched);
    // Another system's API chosen (a settings file from another computer): the default.
    for other in [Api::Direct3D, Api::Vulkan, Api::Metal]
        .into_iter()
        .filter(|&a| a != api)
    {
        assert_eq!(plan(Some(other), None, false), plan(None, None, false));
        assert_eq!(chosen(Some(other)), DEFAULT);
    }
    // Overrides win, failure or not, and aren't watched: by the API's own name or `gpu`.
    for name in [api.key(), "gpu", "GPU"] {
        let p = plan(Some(Api::OpenGl), Some(name), true);
        assert_eq!(p.attempts, [gpu, Attempt::OpenGl]);
        assert!(!p.watched);
    }
    let p = plan(Some(api), Some("gl"), false);
    assert_eq!(p.attempts, [Attempt::OpenGl, any]);
    let p = plan(None, Some("software"), false);
    assert_eq!(p.attempts, [soft, Attempt::OpenGl]);
    // An unknown name, or another system's API, is ignored.
    let default = plan(None, None, false).attempts[0];
    assert_eq!(plan(None, Some("glide"), false).attempts[0], default);
    for other in ["direct3d", "vulkan", "metal"]
        .into_iter()
        .filter(|&n| n != api.key())
    {
        assert_eq!(plan(None, Some(other), false).attempts[0], default);
    }
    // Each system's own names.
    let names: &[(&str, Attempt)] = match api {
        Api::Direct3D => &[("d3d", gpu), ("dx12", gpu), ("warp", soft)],
        Api::Vulkan => &[("vk", gpu), ("lavapipe", soft), ("vulkan-software", soft)],
        _ => &[("metal", gpu)],
    };
    for &(name, want) in names {
        assert_eq!(plan(None, Some(name), false).attempts[0], want, "{name}");
    }
}

/// Windows' plans are what they were before Vulkan and Metal (#206): the same attempts for
/// every setting, failure and override.
#[cfg(windows)]
#[test]
fn windows_plans_unchanged() {
    let d3d = Attempt::Gpu(Adapters::Hardware);
    let any = Attempt::Gpu(Adapters::Any);
    let warp = Attempt::Gpu(Adapters::Software);
    let gl = Attempt::OpenGl;
    for setting in [None, Some(Api::Direct3D)] {
        assert_eq!(plan(setting, None, false).attempts, [d3d, gl, warp]);
        assert_eq!(plan(setting, None, true).attempts, [gl, any]);
    }
    assert_eq!(plan(Some(Api::OpenGl), None, false).attempts, [gl, any]);
    assert_eq!(
        plan(Some(Api::OpenGl), Some("D3D"), true).attempts,
        [d3d, gl]
    );
    assert_eq!(plan(None, Some("warp"), false).attempts, [warp, gl]);
    assert_eq!(plan(None, Some("vulkan"), false).attempts[0], d3d);
    // Its files keep their names.
    if let Some(f) = file(FAILED) {
        assert!(f.ends_with("direct3d-failed.txt"));
    }
    assert_eq!(
        Attempt::Gpu(Adapters::Software).name(),
        "Direct3D 12 (WARP)"
    );
}

#[test]
fn override_from_the_command_line() {
    let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(overridden(&a("/renderer d3d")).as_deref(), Some("d3d"));
    assert_eq!(
        overridden(&a("--renderer warp /n")).as_deref(),
        Some("warp")
    );
}

#[test]
fn settings_names() {
    for (api, name) in [
        (Api::OpenGl, "opengl"),
        (Api::Direct3D, "direct3d"),
        (Api::Vulkan, "vulkan"),
        (Api::Metal, "metal"),
    ] {
        let json = format!("\"{name}\"");
        assert_eq!(serde_json::to_string(&api).unwrap(), json);
        assert_eq!(serde_json::from_str::<Api>(&json).unwrap(), api);
    }
}

#[test]
fn failure_reasons_in_their_file() {
    for why in Why::ALL {
        let text = format!("{}\nsome details", why.key());
        assert_eq!(Why::read(&text), (why, "some details"));
    }
    // The files of test builds before 0.5.0 on Windows: one line of details.
    let old = "Direct3D drew no first frame within 10 s";
    assert_eq!(Why::read(old), (Why::Other, old));
    assert_eq!(Why::read("  \n"), (Why::Other, ""));
}

#[cfg(gpu)]
#[test]
fn adapters_in_the_systems_order() {
    use eframe::wgpu::DeviceType::*;
    // The main screen's card first; one that can't draw to the window is passed over.
    let l = [(IntegratedGpu, false), (DiscreteGpu, true), (Cpu, true)];
    assert_eq!(choose(&l, Adapters::Hardware, false), Some(1));
    assert_eq!(choose(&l, Adapters::Software, false), Some(2));
    assert_eq!(choose(&l, Adapters::Any, false), Some(1));
    // No card: a software renderer only when allowed.
    let warp = [(Cpu, true)];
    assert_eq!(choose(&warp, Adapters::Hardware, false), None);
    assert_eq!(choose(&warp, Adapters::Any, false), Some(0));
    assert_eq!(choose(&l, Adapters::Nothing, false), None);
    // macOS: the built-in card before a separate one, whatever the order; the separate one
    // when it is the only one that fits.
    let mac = [(DiscreteGpu, true), (IntegratedGpu, true)];
    assert_eq!(choose(&mac, Adapters::Hardware, true), Some(1));
    assert_eq!(choose(&mac, Adapters::Hardware, false), Some(0));
    assert_eq!(choose(&l, Adapters::Hardware, true), Some(1));
    assert_eq!(choose(&[(VirtualGpu, true)], Adapters::Any, true), Some(0));
}

/// The first frame's clock counts the API's time only: DDM's own work (making the app, its
/// passes) is left out, so a slow start of DDM's isn't taken for Direct3D failing (#280: 10.7
/// s from OpenGL's context to the first frame on the reporter's computer, at the 10 s limit).
#[test]
fn the_first_frame_clock_leaves_out_mdms_own_work() {
    use std::time::{Duration, Instant};
    let s = |n: u64| Duration::from_secs(n);
    let t0 = Instant::now();
    let mut c = FirstFrameClock::started(t0);
    // The window and the device: 2 s, the API's.
    assert_eq!(c.counted(t0 + s(2)), s(2));
    // The app made in 12 s: not counted, however long.
    c.pause(t0 + s(2));
    assert_eq!(c.counted(t0 + s(14)), s(2));
    c.resume(t0 + s(14));
    // Its first pass, 3 s of DDM's, then 1 s of painting and presenting.
    c.pause(t0 + s(14));
    c.resume(t0 + s(17));
    assert_eq!(c.counted(t0 + s(18)), s(3));
    assert!(c.counted(t0 + s(18)) < FIRST_FRAME_WITHIN);
    // A driver stuck in its first present is still caught: only its time runs.
    assert!(c.counted(t0 + s(25)) >= FIRST_FRAME_WITHIN);
    // Pausing twice, or resuming a running clock, changes nothing.
    let mut d = FirstFrameClock::started(t0);
    d.pause(t0 + s(1));
    d.pause(t0 + s(5));
    d.resume(t0 + s(6));
    d.resume(t0 + s(8));
    assert_eq!(d.counted(t0 + s(9)), s(4));
}

/// Why the first way is tried, for the log and the crash reports (#280).
#[test]
fn a_plan_says_why() {
    let Some(api) = GPU else {
        assert_eq!(
            plan(Some(Api::OpenGl), None, false).because,
            Because::Chosen
        );
        return;
    };
    assert_eq!(plan(None, None, false).because, Because::Default);
    assert_eq!(plan(Some(api), None, false).because, Because::Chosen);
    assert_eq!(
        plan(Some(Api::OpenGl), None, false).because,
        Because::Chosen
    );
    assert_eq!(plan(Some(Api::OpenGl), None, true).because, Because::Chosen);
    assert_eq!(plan(Some(api), None, true).because, Because::FailedBefore);
    assert_eq!(
        plan(Some(api), Some("opengl"), true).because,
        Because::Override
    );
    // The default fails like a choice where the default is the system's API (Windows).
    let failed_default = plan(None, None, true).because;
    if DEFAULT == api {
        assert_eq!(failed_default, Because::FailedBefore);
    } else {
        assert_eq!(failed_default, Because::Default);
    }
    assert_eq!(
        Because::Chosen.words("Direct3D 12"),
        "chosen in View → Draw with"
    );
    assert!(
        Because::FailedBefore
            .words("Direct3D 12")
            .starts_with("Direct3D 12 failed here before: ")
    );
}
