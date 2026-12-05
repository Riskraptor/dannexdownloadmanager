use super::*;
use crate::protocol::{Freeze, Panic, Session};

fn frame(f: &str) -> Frame {
    Frame {
        function: Some(f.to_owned()),
        file: Some(r"D:\build\mdm\crates\app\src\winui.rs".to_owned()),
        line: Some(2088),
        module: Some("dannexdownloadmanager.exe".to_owned()),
        offset: 0x1234,
    }
}

fn frozen() -> Analysis {
    Analysis {
        requesting: Some(2),
        threads: vec![
            Thread {
                id: 1,
                name: Some("main".into()),
                frames: vec![
                    frame("parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow"),
                    frame("egui::context::Context::write<egui::memory::Memory>"),
                    frame("dannexdownloadmanager::winui::combo_edit::{{closure}}"),
                    frame("dannexdownloadmanager::dialogs::AddUrl::show"),
                ],
            },
            Thread {
                id: 2,
                name: Some("watchdog".into()),
                frames: vec![frame("mdm_crash::client::dump")],
            },
        ],
        ..Default::default()
    }
}

#[test]
fn a_freeze_names_the_window_threads_own_frame() {
    let a = frozen();
    let input = Input {
        kind: Some(Kind::Freeze),
        time: "2026-11-01T04:00:00+00:00".into(),
        notes: Notes {
            freeze: Some(Freeze {
                ui_thread: 1,
                main: false,
                seconds: 9,
                busy: None,
            }),
            session: Some(Session {
                version: "0.2.3".into(),
                exe: r"C:\Users\Someone\AppData\Local\DDM\mdm.exe".into(),
                started: 1_793_505_000,
                ..Default::default()
            }),
            ..Default::default()
        },
        analysis: Some(&a),
        ..Default::default()
    };
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::winui::combo_edit"
    );
    let t = text(&input, Some(Path::new(r"C:\Users\Someone")));
    assert!(t.contains("-- Window thread (frozen): main (1) --"));
    assert!(t.contains("at crates/app/src/winui.rs:2088"));
    assert!(t.contains(r"Program: ~\AppData\Local\DDM\mdm.exe"));
    assert!(!t.contains("Someone"));
    // The watchdog's thread is listed among the others.
    assert!(t.contains("-- Thread watchdog (2) --"));
}

/// What drew, and why, is in the report's head, before the stack and the log: a report cut
/// to fit an issue still says it (#280, a freeze inside Intel's OpenGL driver).
#[test]
fn the_renderer_is_named_at_the_top() {
    let a = frozen();
    let drawing = "OpenGL on Intel(R) UHD Graphics 620 (4.6.0 - Build 31.0.101.2125)                        — Direct3D 12 failed here before: Direct3D 12 drew no first frame within 10 s";
    let input = Input {
        kind: Some(Kind::Freeze),
        time: "2026-11-07T15:13:03Z".into(),
        notes: Notes {
            session: Some(Session {
                renderer: drawing.into(),
                ..Default::default()
            }),
            ..Default::default()
        },
        analysis: Some(&a),
        log_tail: vec!["a log line".into()],
        dump: Some("x-freeze.dmp".into()),
    };
    let t = text(&input, None);
    let line = format!("Drawing with: {drawing}");
    let at = t.find(&line).expect("named");
    assert_eq!(t.matches(&line).count(), 1, "once");
    assert!(at < t.find("a log line").unwrap());
    assert!(at < t.find("-- System details --").unwrap());
    // Nothing to say when the window never started.
    let mut none = input.clone();
    none.notes.session = Some(Session::default());
    assert!(!text(&none, None).contains("Drawing with"));
}

fn freeze_with(a: &Analysis, cpu_ms: u64) -> Input<'_> {
    Input {
        kind: Some(Kind::Freeze),
        notes: Notes {
            freeze: Some(Freeze {
                ui_thread: 1,
                main: false,
                seconds: 8,
                busy: Some(crate::protocol::Busy {
                    wall_ms: 7_500,
                    cpu_ms,
                    faults: Some(12_000),
                }),
            }),
            ..Default::default()
        },
        analysis: Some(a),
        ..Default::default()
    }
}

/// The window thread stopped in ordinary code of DDM's (#57: App::dialogs, 0 downloads).
fn stopped_in_own_code() -> Analysis {
    let mut a = frozen();
    a.threads[0].frames = vec![
        frame("dannexdownloadmanager::app::App::dialogs"),
        frame("dannexdownloadmanager::app::impl$2::ui"),
    ];
    a
}

#[test]
fn a_freeze_that_hardly_ran_in_own_code_is_a_busy_computer() {
    let a = stopped_in_own_code();
    let input = freeze_with(&a, 400);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze while the computer was busy"
    );
    let t = text(&input, None);
    assert!(t.contains("Its thread ran only 0.4 of 7.5 s, and not in a wait"));
    assert!(t.contains("(12000 page faults meanwhile)"));
    assert!(t.contains("Most likely not a bug in DDM."));
    // Without symbols, DDM's own module counts as ordinary code, a system one as a wait.
    let mut bare = stopped_in_own_code();
    bare.modules = vec![crate::analyze::ModuleInfo {
        name: "dannexdownloadmanager.exe".into(),
        ..Default::default()
    }];
    bare.threads[0].frames[0].function = None;
    let f = freeze_with(&bare, 400).notes.freeze.unwrap();
    let main = Some("dannexdownloadmanager.exe");
    assert_eq!(
        stuck(&f, bare.threads[0].frames.first(), main),
        Some(Stuck::Starved)
    );
    bare.threads[0].frames[0].module = Some("ntdll.dll".into());
    assert_eq!(
        stuck(&f, bare.threads[0].frames.first(), main),
        Some(Stuck::Waiting)
    );
    // #663: in the C runtime's memcmp, under DDM's own code: no wait there, so starved.
    bare.threads[0].frames[0].module = Some("VCRUNTIME140.dll".into());
    assert_eq!(
        stuck(&f, bare.threads[0].frames.first(), main),
        Some(Stuck::Starved)
    );
    assert_eq!(
        signature(Kind::Freeze, &freeze_with(&bare, 100)),
        "freeze while the computer was busy"
    );
}

/// #355, as reported: the dump was written 7 s after it was asked for, when the window thread
/// was back in the event loop. Not a deadlock, not "in dannexdownloadmanager::app".
#[test]
fn a_freeze_over_before_the_snapshot_says_so() {
    let mut a = frozen();
    a.threads[0].frames = vec![
        Frame {
            function: None,
            file: None,
            line: None,
            module: Some("win32u.dll".into()),
            offset: 0xa124,
        },
        frame(
            "winit::platform_impl::windows::event_loop::EventLoop::wait_for_messages<enum2$<eframe::native::winit_integration::UserEvent> >",
        ),
        frame("eframe::run_native"),
        frame("dannexdownloadmanager::app"),
        frame("dannexdownloadmanager::main"),
    ];
    let input = freeze_with(&a, 0);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze over before the snapshot"
    );
    let t = text(&input, None);
    assert!(
        t.contains("back to waiting for events when this snapshot was taken"),
        "{t}"
    );
    assert!(t.contains("Its thread ran 0.0 of 7.5 s"), "{t}");
    assert!(!t.contains("deadlock"), "{t}");
    assert!(!t.contains("one frame never finished"), "{t}");
}

#[test]
fn a_freeze_in_a_lock_is_a_wait_and_keeps_its_place() {
    let a = frozen();
    let input = freeze_with(&a, 10);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::winui::combo_edit"
    );
    assert!(
        text(&input, None).contains("Its thread was waiting (it ran 0.0 of 7.5 s): a deadlock")
    );
}

#[test]
fn a_freeze_that_ran_all_along_is_a_loop() {
    let a = stopped_in_own_code();
    let input = freeze_with(&a, 7_300);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::app::App::dialogs"
    );
    assert!(
        text(&input, None).contains("ran all along (7.3 of 7.5 s): an endless or very long loop")
    );
    // In between: no verdict, just the numbers.
    let input = freeze_with(&a, 3_500);
    let t = text(&input, None);
    assert!(
        t.contains("finished. Its thread ran 3.5 of 7.5 s.\n"),
        "{t}"
    );
    // Not measured (an older DDM, macOS): the old sentence.
    let mut input = freeze_with(&a, 0);
    input.notes.freeze.as_mut().unwrap().busy = None;
    assert!(text(&input, None).contains("never finished (a deadlock or an endless loop)."));
}

#[test]
fn a_panic_without_symbols_still_says_where() {
    let input = Input {
        kind: Some(Kind::Panic),
        notes: Notes {
            panic: Some(Panic {
                message: "index out of bounds".into(),
                location: "crates/app/src/list.rs:120:9".into(),
                thread: "main".into(),
                backtrace: String::new(),
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        signature(Kind::Panic, &input),
        "panic in crates/app/src/list.rs:120"
    );
}

#[test]
fn function_names_lose_generics_and_closures() {
    assert_eq!(
        trim_function("dannexdownloadmanager::winui::combo_edit::{{closure}}"),
        "dannexdownloadmanager::winui::combo_edit"
    );
    assert_eq!(
        trim_function("mdm_engine::job::Job<alloc::string::String>::run"),
        "mdm_engine::job::Job::run"
    );
}

/// 2.2.0's report: the window thread waited 8 s in NVIDIA's Direct3D 12 driver, under wgpu's
/// buffer request from egui's painter, under DDM's window procedure that passed the paint
/// message on. Named after the driver, not after DDM's window procedure, and never "on us".
fn in_the_driver() -> Analysis {
    let exe = "dannexdownloadmanager.exe";
    let sys = |m: &str| Frame {
        module: Some(m.to_owned()),
        offset: 0x1c8250,
        ..Default::default()
    };
    let mut a = frozen();
    a.modules = vec![crate::analyze::ModuleInfo {
        name: exe.into(),
        ..Default::default()
    }];
    a.threads[0].frames = vec![
        sys("nvwgf2umx.dll"),
        sys("nvwgf2umx.dll"),
        sys("D3D12Core.dll"),
        frame(
            "wgpu_hal::dx12::suballocation::DeviceAllocationContext::error_if_would_oom_on_resource_allocation",
        ),
        frame("egui_wgpu::winit::Painter::paint_and_update_textures"),
        frame("eframe::native::wgpu_integration::impl$3::run_ui_and_paint"),
        frame("winit::platform_impl::windows::event_loop::public_window_callback"),
        sys("comctl32.dll"),
        frame("dannexdownloadmanager::win32::frame::main_minimize_proc"),
        frame("eframe::run_native"),
        frame("dannexdownloadmanager::main"),
    ];
    a
}

#[test]
fn a_freeze_inside_the_graphics_driver_is_the_drivers() {
    let a = in_the_driver();
    let mut input = freeze_with(&a, 0);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in the graphics driver (nvwgf2umx.dll)"
    );
    // Every report of it, whatever its time.
    for minute in 0..20 {
        input.time = format!("2026-12-05T03:{minute:02}:21Z");
        let t = text(&input, None);
        assert!(
            t.contains("Its thread was inside the graphics driver, nvwgf2umx.dll (it ran 0.0 of 7.5 s): the driver didn't finish what DDM asked of it"),
            "{t}"
        );
        assert!(t.contains("Most likely not a bug in DDM"));
        assert!(!t.contains("a deadlock, or a wait on the disk"));
        assert!(!t.contains("on us"), "{t}");
    }
    // A crash in it too; a panic never is the driver's.
    let mut crash = input.clone();
    crash.kind = Some(Kind::Crash);
    let mut c = a.clone();
    c.requesting = Some(1);
    c.reason = Some("EXCEPTION_ACCESS_VIOLATION_READ".into());
    crash.analysis = Some(&c);
    assert_eq!(
        signature(Kind::Crash, &crash),
        "crash in the graphics driver (nvwgf2umx.dll)"
    );
    assert!(text(&crash, None).contains("It happened inside the graphics driver, nvwgf2umx.dll."));
}

/// With no driver on top, DDM's window procedure under the stack isn't the place either: it only
/// passed a message on. The first function above it is (here egui's painter).
#[test]
fn a_window_procedure_only_passes_messages_on() {
    let mut a = in_the_driver();
    a.threads[0].frames.drain(..3);
    let input = freeze_with(&a, 7_400);
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in wgpu_hal::dx12::suballocation::DeviceAllocationContext::error_if_would_oom_on_resource_allocation"
    );
}
