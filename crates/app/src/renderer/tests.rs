use super::*;

const NONE: Failed = Failed {
    gpu: false,
    opengl: false,
};
const GPU_FAILED: Failed = Failed {
    gpu: true,
    opengl: false,
};
const GL_FAILED: Failed = Failed {
    gpu: false,
    opengl: true,
};
const BOTH: Failed = Failed {
    gpu: true,
    opengl: true,
};

#[test]
fn the_setting_or_an_override_then_the_other_way() {
    let gpu = Attempt::Gpu(Adapters::Hardware);
    let any = Attempt::Gpu(Adapters::Any);
    let soft = Attempt::Gpu(Adapters::Software);
    let gl = Attempt::OpenGl;
    let Some(api) = GPU else {
        // No wgpu here: OpenGL whatever was asked.
        for p in [
            plan(None, None, NONE),
            plan(Some(Api::Vulkan), None, NONE),
            plan(None, Some("gpu"), NONE),
        ] {
            assert_eq!(p.attempts, [gl]);
            assert!(!p.watches(gl));
        }
        return;
    };
    // The system's API chosen: OpenGL behind it, then a software renderer.
    assert_eq!(plan(Some(api), None, NONE).attempts, [gpu, gl, soft]);
    // OpenGL chosen: kept, the system's API only if OpenGL can't start.
    assert_eq!(plan(Some(Api::OpenGl), None, NONE).attempts, [gl, any]);
    // Nothing chosen: Direct3D on Windows (#89), OpenGL on Linux and macOS (#206).
    assert_eq!(plan(None, None, NONE).attempts[0].api(), DEFAULT);
    // Another system's API chosen (a settings file from another computer): the default.
    for other in [Api::Direct3D, Api::Vulkan, Api::Metal]
        .into_iter()
        .filter(|&a| a != api)
    {
        assert_eq!(plan(Some(other), None, NONE), plan(None, None, NONE));
        assert_eq!(chosen(Some(other)), DEFAULT);
    }
    // Overrides win, failure or not, and aren't watched: by the API's own name or `gpu`.
    for name in [api.key(), "gpu", "GPU"] {
        let p = plan(Some(Api::OpenGl), Some(name), BOTH);
        assert_eq!(p.attempts, [gpu, gl]);
        assert!(!p.watches(gpu) && !p.watches(gl));
    }
    assert_eq!(plan(Some(api), Some("gl"), NONE).attempts, [gl, any]);
    assert_eq!(plan(None, Some("software"), NONE).attempts, [soft, gl]);
    // An unknown name, or another system's API, is ignored.
    let default = plan(None, None, NONE).attempts[0];
    assert_eq!(plan(None, Some("glide"), NONE).attempts[0], default);
    for other in ["direct3d", "vulkan", "metal"]
        .into_iter()
        .filter(|&n| n != api.key())
    {
        assert_eq!(plan(None, Some(other), NONE).attempts[0], default);
    }
    // Each system's own names.
    let names: &[(&str, Attempt)] = match api {
        Api::Direct3D => &[("d3d", gpu), ("dx12", gpu), ("warp", soft)],
        Api::Vulkan => &[("vk", gpu), ("lavapipe", soft), ("vulkan-software", soft)],
        _ => &[("metal", gpu)],
    };
    for &(name, want) in names {
        assert_eq!(plan(None, Some(name), NONE).attempts[0], want, "{name}");
    }
}

/// A way that failed here is passed over, OpenGL as the system's API, and with both failing the
/// software renderer draws. OpenGL's failures changed nothing before: a driver that crashed at
/// each start was started at each start.
#[cfg(gpu)]
#[test]
fn every_way_that_failed_is_passed_over() {
    let gpu = Attempt::Gpu(Adapters::Hardware);
    let soft = Attempt::Gpu(Adapters::Software);
    let gl = Attempt::OpenGl;
    for setting in [GPU, Some(Api::OpenGl), None] {
        for (failed, first) in [(GPU_FAILED, gl), (GL_FAILED, gpu), (BOTH, soft)] {
            let p = plan(setting, None, failed);
            assert_eq!(p.attempts[0], first, "{setting:?} {failed:?}");
            // The windows always open: every way is still there, behind.
            for way in [gpu, soft, gl] {
                assert!(p.attempts.contains(&way), "{setting:?} {failed:?} {way:?}");
            }
        }
    }
}

/// Every way's start is watched, but for one known to fail (tried as the last left) and the
/// software renderer's: DDM would start again and again.
#[cfg(gpu)]
#[test]
fn starts_are_watched_unless_that_changes_nothing() {
    let gpu = Attempt::Gpu(Adapters::Hardware);
    let soft = Attempt::Gpu(Adapters::Software);
    let gl = Attempt::OpenGl;
    let p = plan(None, None, NONE);
    assert!(p.watches(gpu) && p.watches(gl) && !p.watches(soft));
    let p = plan(None, None, GPU_FAILED);
    assert!(!p.watches(gpu) && p.watches(gl));
    let p = plan(None, None, GL_FAILED);
    assert!(p.watches(gpu) && !p.watches(gl));
    let p = plan(None, None, BOTH);
    assert!(p.attempts.iter().all(|&a| !p.watches(a)));
    let p = plan(None, None, NONE).for_the_report();
    assert!(p.attempts.iter().all(|&a| !p.watches(a)) && !p.restarts);
}

/// The files keep the names DDM 2.4 gave them.
#[cfg(windows)]
#[test]
fn the_files_keep_their_names() {
    for (api, name) in [
        (Api::Direct3D, "direct3d-failed.txt"),
        (Api::OpenGl, "opengl-failed.txt"),
    ] {
        if let Some(f) = file(api, FAILED) {
            assert!(f.ends_with(name));
        }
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

const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

fn failure(why: Why, tries: u32) -> Failure {
    Failure {
        why,
        details: "some details".into(),
        when: NOW,
        tries,
        drivers: "32.0.15.6094".into(),
        told: false,
    }
}

#[test]
fn failure_reasons_in_their_file() {
    for why in Why::ALL {
        let mut f = failure(why, 3);
        f.told = true;
        assert_eq!(Failure::read(&f.text(), 5), f);
    }
    // DDM 2.4's, read with the file's own time.
    let f = Failure::read("no-first-frame\nDirect3D 12 drew no first frame", NOW);
    assert_eq!(
        (f.why, f.details.as_str(), f.when, f.tries),
        (Why::NoFirstFrame, "Direct3D 12 drew no first frame", NOW, 1)
    );
    // The files of test builds before 0.5.0 on Windows: one line of details.
    let old = "Direct3D drew no first frame within 10 s";
    let f = Failure::read(old, NOW);
    assert_eq!((f.why, f.details.as_str()), (Why::Other, old));
    assert_eq!(Failure::read("  \n", NOW).why, Why::Other);
}

/// One slow start made DDM draw another way for good: a way that failed is tried again after a
/// while, longer each time, and at once when the graphics drivers changed.
#[test]
fn a_way_that_failed_is_tried_again() {
    let same = "32.0.15.6094";
    let late = failure(Why::NoFirstFrame, 1);
    assert!(late.waits(NOW + 6 * DAY, same));
    assert!(!late.waits(NOW + 7 * DAY, same));
    assert!(!late.waits(NOW + 60, "32.0.15.7000"), "a driver update");
    assert!(late.waits(NOW + 60, ""), "drivers unknown");
    // Again and again: two weeks, four... up to three months.
    assert!(failure(Why::NoFirstFrame, 2).waits(NOW + 13 * DAY, same));
    assert!(!failure(Why::NoFirstFrame, 2).waits(NOW + 14 * DAY, same));
    assert_eq!(wait(Why::NoFirstFrame, u32::MAX), Some(90 * DAY));
    // Inside the driver: a month.
    assert!(failure(Why::FrozeInDriver, 1).waits(NOW + 29 * DAY, same));
    assert!(!failure(Why::FrozeInDriver, 1).waits(NOW + 30 * DAY, same));
    // An OpenGL too old: only another driver changes that.
    assert!(failure(Why::TooOld, 1).waits(NOW + 3650 * DAY, same));
    assert!(!failure(Why::TooOld, 1).waits(NOW, "other"));
    // A clock that was years ahead when it failed keeps nothing back for years.
    assert!(!late.waits(NOW - 365 * DAY, same));
}

/// A computer busy with other programs' work for a minute made DDM draw without the graphics card
/// for a week: that says nothing against the card, so it is tried again after an hour.
#[test]
fn a_busy_computer_is_no_fault_of_the_way() {
    const HOUR: u64 = 3600;
    let same = "32.0.15.6094";
    assert!(failure(Why::Busy, 1).waits(NOW + HOUR - 1, same));
    assert!(!failure(Why::Busy, 1).waits(NOW + HOUR, same));
    assert!(!failure(Why::Busy, 2).waits(NOW + 2 * HOUR, same));
    assert!(wait(Why::Busy, u32::MAX).is_some_and(|w| w <= 7 * DAY));
    // In a row among themselves only: a frame late for no such reason begins its own count.
    let busy = failure(Why::Busy, 4);
    assert_eq!(busy.tries_after(Why::Busy, NOW + DAY, same), 5);
    assert_eq!(busy.tries_after(Why::NoFirstFrame, NOW + DAY, same), 1);
    let late = failure(Why::NoFirstFrame, 2);
    assert_eq!(late.tries_after(Why::EndedEarly, NOW + 20 * DAY, same), 3);
    // A start ended by hand while it waited for the busy computer.
    assert_eq!(ended_early("busy").0, Why::Busy);
    assert_eq!(ended_early("").0, Why::EndedEarly);
}

/// Just after the graphics card was lost its driver is still coming back: a start that finds no
/// card then isn't remembered (DDM drew without it for a month). A crash there is.
#[test]
fn no_card_just_after_a_loss_is_no_failure() {
    assert!(after_a_loss(Why::NoAdapter, NOW, [NOW - 20]));
    assert!(after_a_loss(Why::Other, NOW, [NOW - 5000, NOW - 20]));
    assert!(!after_a_loss(Why::NoAdapter, NOW, [NOW - 600]));
    assert!(!after_a_loss(Why::NoAdapter, NOW, []));
    assert!(!after_a_loss(Why::EndedEarly, NOW, [NOW - 20]));
    assert!(lost_again(Some(NOW - 599), NOW));
    assert!(!lost_again(Some(NOW - 600), NOW) && !lost_again(None, NOW));
}

/// wgpu's own panic about a device that is gone is a lost card, and DDM starts again; any other
/// panic is reported as before.
#[test]
fn a_panic_about_a_lost_card_is_told_from_the_others() {
    let lost = "called `Result::unwrap()` on an `Err` value: Lost";
    let unix = "/home/u/.cargo/registry/src/i/wgpu-core-30.0.1/src/device/queue.rs:1290:14";
    let windows = r"C:\x\registry\src\i\wgpu-hal-30.0.1\src\dx12\device.rs:88:9";
    assert!(says_lost(lost, unix) && says_lost(lost, windows));
    assert!(says_lost("Parent device is lost", unix));
    assert!(!says_lost(lost, r"crates\app\src\app.rs:12:3"));
    assert!(!says_lost("index out of bounds", unix));
}

/// A paint OpenGL couldn't do now and then passes; the main window's failing for 2 s, or another
/// window's for 5, is OpenGL gone.
#[test]
fn opengl_stops_when_its_paints_keep_failing() {
    let ms = std::time::Duration::from_millis;
    assert!(!gl_stopped(true, 1, ms(0)));
    assert!(!gl_stopped(true, 15, ms(1900)), "often, not for long");
    assert!(!gl_stopped(true, 4, ms(60_000)), "a window seldom painted");
    assert!(gl_stopped(true, 5, ms(2000)));
    assert!(!gl_stopped(false, 10, ms(4900)));
    assert!(gl_stopped(false, 10, ms(5000)));
}

/// Where DDM stopped, from the session's own words: the way to pass over next.
#[cfg(gpu)]
#[test]
fn a_stop_in_the_driver_is_put_down_to_what_drew() {
    let api = GPU.map_or("", Api::name);
    let of = |drew: &str, crashed| DriverStop::of(drew, crashed, "driver.dll");
    let said = format!("{api} on A Card (driver 1.2) — the default here");
    assert!(of(&said, false).is_some());
    assert_ne!(of(&said, false), of(&said, true));
    let gl = "OpenGL on A Card (4.6.0) — Vulkan didn't start: none among [X [software]]";
    assert!(of(gl, true).is_some());
    assert_ne!(of(gl, true), of(&said, true));
    // The software renderer runs on the processor: nothing of the card's.
    assert!(of(&format!("{api} on WARP [software] — {api} failed"), true).is_none());
    assert!(of("", true).is_none());
}

/// A new window waits for a busy graphics card, ten seconds at most.
#[test]
fn a_new_window_waits_for_a_busy_card() {
    let s = std::time::Duration::from_secs;
    assert!(hooks::may_open(false, None));
    assert!(!hooks::may_open(true, None) && !hooks::may_open(true, Some(s(9))));
    assert!(hooks::may_open(true, Some(s(10))));
}

/// Which windows' frames wait for the screen: on X11 the main one alone while it is shown, under
/// XWayland none.
#[test]
fn one_window_at_most_waits_for_the_screen_on_x11() {
    use hooks::{Swaps, swap_waits};
    assert!(swap_waits(Swaps::AsMade, false, false));
    assert!(swap_waits(Swaps::MainOnly, true, true));
    assert!(!swap_waits(Swaps::MainOnly, true, false));
    assert!(!swap_waits(Swaps::MainOnly, false, true));
    assert!(!swap_waits(Swaps::NoneWaits, true, true));
}

#[test]
fn how_busy_the_computer_was_between_two_readings() {
    let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
    assert!(near(busy_share(Some((100, 1000)), Some((150, 2000))), 0.95));
    assert!(near(busy_share(Some((100, 1000)), Some((1000, 2000))), 0.1));
    // No time passed, or a reading missing: unknown.
    assert_eq!(busy_share(Some((100, 1000)), Some((100, 1000))), None);
    assert_eq!(busy_share(None, Some((1, 2))), None);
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
    let because = |setting, forced, failed| plan(setting, forced, failed).because;
    assert_eq!(
        because(Some(Api::OpenGl), None, GPU_FAILED),
        Because::Chosen
    );
    let Some(api) = GPU else { return };
    assert_eq!(because(None, None, NONE), Because::Default);
    assert_eq!(because(Some(api), None, NONE), Because::Chosen);
    assert_eq!(
        because(Some(api), None, GPU_FAILED),
        Because::FailedBefore(api)
    );
    assert_eq!(
        because(Some(Api::OpenGl), None, GL_FAILED),
        Because::FailedBefore(Api::OpenGl)
    );
    assert_eq!(because(Some(api), Some("opengl"), BOTH), Because::Override);
    // The default fails like a choice.
    assert_eq!(because(None, None, BOTH), Because::FailedBefore(DEFAULT));
    assert_eq!(Because::Chosen.words(), "chosen in View → Draw with");
    assert!(
        Because::FailedBefore(Api::OpenGl)
            .words()
            .starts_with("OpenGL failed here before: ")
    );
}
