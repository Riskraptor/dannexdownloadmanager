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
                memory: None,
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
        early: None,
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
                memory: None,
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

/// #14: the freeze's own dump shows the wait for the next event; the sample taken while the
/// window still didn't answer shows what held it, and the report is read from it.
#[test]
fn a_freeze_over_before_its_snapshot_is_read_from_its_sample() {
    let mut back = frozen();
    back.threads[0].frames = vec![
        frame(
            "winit::platform_impl::windows::event_loop::EventLoop::wait_for_messages<enum2$<eframe::native::winit_integration::UserEvent> >",
        ),
        frame("dannexdownloadmanager::main"),
    ];
    let held = frozen();
    let base = freeze_with(&held, 10).notes;
    let main = std::path::Path::new("freeze.dmp");
    let sample = std::path::PathBuf::from("freeze-sample.dmp");
    let read = |p: &std::path::Path| {
        Some(if p == main {
            back.clone()
        } else {
            held.clone()
        })
    };

    let mut notes = base.clone();
    notes.sample = Some(crate::protocol::SampleDump {
        path: sample.clone(),
        seconds: 6,
    });
    let got = stacks(Kind::Freeze, &notes, Some(main), read);
    assert_eq!(got.shown.as_deref(), Some(sample.as_path()));
    assert_eq!(got.early, Some(6));
    let a = got.analysis.expect("the sample's");
    let input = Input {
        analysis: Some(&a),
        early: got.early,
        ..freeze_with(&held, 10)
    };
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::winui::combo_edit"
    );
    let t = text(&input, None);
    assert!(
        t.contains("the one taken 6 s in, while it still did not answer"),
        "{t}"
    );
    assert!(t.contains("a deadlock"), "{t}");

    // Its own dump still frozen: that one, the newer.
    let read_held = |_: &std::path::Path| Some(held.clone());
    let got = stacks(Kind::Freeze, &notes, Some(main), read_held);
    assert_eq!(got.shown.as_deref(), Some(main));
    assert_eq!(got.early, None);
    // The sample back in the wait too: nothing better, the freeze's own.
    let read_back = |_: &std::path::Path| Some(back.clone());
    let got = stacks(Kind::Freeze, &notes, Some(main), read_back);
    assert_eq!(got.shown.as_deref(), Some(main));
    // No sample (a freeze before 4 s can't be), or a crash: the dump's.
    let got = stacks(Kind::Freeze, &base, Some(main), read);
    assert_eq!(got.shown.as_deref(), Some(main));
    let got = stacks(Kind::Crash, &notes, Some(main), read);
    assert_eq!(got.shown.as_deref(), Some(main));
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

const GB: u64 = 1 << 30;
const MB: u64 = 1 << 20;

/// The laptop on 2026-12-05: 15.8 GB, 380 MB free, the commit limit nearly reached.
fn short_of_memory() -> crate::protocol::Memory {
    crate::protocol::Memory {
        total: 15_800 * MB,
        available: 380 * MB,
        committed: Some(23_000 * MB),
        commit_limit: Some(23_600 * MB),
        private: Some(410 * MB),
    }
}

fn windows() -> Option<Session> {
    Some(Session {
        os: "Windows".into(),
        ..Default::default()
    })
}

/// The freeze of 2026-12-05: the window thread ran 94 of 8008 ms (4317 page faults) while
/// Windows was out of memory. The report leads with that, names it so, and isn't "on us".
#[test]
fn a_freeze_while_out_of_memory_leads_with_it() {
    let a = stopped_in_own_code();
    let mut input = freeze_with(&a, 94);
    input.notes.session = windows();
    let f = input.notes.freeze.as_mut().unwrap();
    f.busy = Some(crate::protocol::Busy {
        wall_ms: 8_008,
        cpu_ms: 94,
        faults: Some(4_317),
    });
    f.memory = Some(short_of_memory());
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze while out of memory"
    );
    assert!(out_of_memory(Kind::Freeze, &input));
    for minute in 0..20 {
        input.time = format!("2026-12-05T21:{minute:02}:44Z");
        let t = text(&input, None);
        // The head, the time and signature, then what went wrong.
        let what = t.split("\n\n").nth(2).unwrap();
        assert!(
            what.starts_with("Windows was out of memory: programs had asked for 22.5 GB of the 23.0 GB its memory and page file can hold"),
            "{t}"
        );
        assert!(what.contains("(4317 page faults meanwhile)"), "{t}");
        assert!(t.contains("Memory: 97% in use, 380 MB of 15.4 GB free; 22.5 GB of 23.0 GB committed (memory and page file); DDM's own 410 MB"), "{t}");
        assert!(!t.contains("on us"), "{t}");
        if minute == 0 {
            // Shown with --nocapture: the report as it reads.
            println!("{t}");
        }
    }
    // #11's shape: the window waited in a thread's start, using no processor time.
    let mut waited = frozen();
    waited.threads[0].frames = vec![
        Frame {
            function: None,
            module: Some("ntdll.dll".into()),
            offset: 0x9ee24,
            ..Default::default()
        },
        frame("std::sys::thread::windows::Thread::new"),
        frame("dannexdownloadmanager::app::state::App::poll"),
    ];
    let mut input = freeze_with(&waited, 0);
    input.notes.freeze.as_mut().unwrap().memory = Some(short_of_memory());
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze while out of memory"
    );
    // With memory to spare it stays a wait in DDM's own function.
    input.notes.freeze.as_mut().unwrap().memory = Some(crate::protocol::Memory {
        available: 6 * GB,
        committed: Some(12 * GB),
        ..short_of_memory()
    });
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::app::state::App::poll"
    );
    assert!(!text(&input, None).contains("out of memory"));
}

/// A loop that ran all along wasn't held up by memory, however short it was.
#[test]
fn a_loop_is_a_loop_whatever_the_memory() {
    let a = stopped_in_own_code();
    let mut input = freeze_with(&a, 7_300);
    input.notes.freeze.as_mut().unwrap().memory = Some(short_of_memory());
    assert_eq!(
        signature(Kind::Freeze, &input),
        "freeze in dannexdownloadmanager::app::App::dialogs"
    );
    let t = text(&input, None);
    assert!(!t.contains("was out of memory"), "{t}");
    // Its memory is still in the details.
    assert!(t.contains("Memory: 97% in use"), "{t}");
}

/// The abort of 2026-12-05 (0xc0000409, fail-fast code 7) six seconds after Windows warned of
/// low virtual memory: no crash handler sees a fast fail, so it is an exit with that code, and
/// with Windows out of memory it is named so. Without the shortage, only the code is said.
#[test]
fn an_abort_while_out_of_memory_is_named_so() {
    let mut input = Input {
        kind: Some(Kind::Exit),
        time: "2026-12-05T21:02:11Z".into(),
        notes: Notes {
            session: windows(),
            memory: Some(short_of_memory()),
            exit_code: Some(crate::memory::FAST_FAIL),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(signature(Kind::Exit, &input), "exit while out of memory");
    let t = text(&input, None);
    assert!(t.contains("Windows was out of memory"), "{t}");
    assert!(
        t.contains("DDM asked for memory and got none, so it had to stop at once."),
        "{t}"
    );
    assert!(t.contains("It ended with code 0xc0000409: it stopped itself at once (a fast fail)"));
    assert!(t.contains("Exit code: 0xc0000409"));
    input.notes.memory = Some(crate::protocol::Memory {
        available: 6 * GB,
        committed: Some(12 * GB),
        ..short_of_memory()
    });
    assert_eq!(signature(Kind::Exit, &input), "exit in unknown");
    let t = text(&input, None);
    assert!(!t.contains("was out of memory"), "{t}");
    assert!(t.contains("It ended with code 0xc0000409"));
}

/// A thread that couldn't start for want of memory (std's spawn panics): out of memory, not a
/// bug of the function that asked.
#[test]
fn a_thread_that_could_not_start_for_want_of_memory() {
    let input = Input {
        kind: Some(Kind::Panic),
        notes: Notes {
            panic: Some(Panic {
                message: "failed to spawn thread: Os { code: 1455, kind: OutOfMemory, message: \"The paging file is too small for this operation to complete.\" }".into(),
                location: "library/std/src/thread/mod.rs:729:29".into(),
                thread: "main".into(),
                backtrace: String::new(),
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(signature(Kind::Panic, &input), "panic while out of memory");
    assert!(text(&input, None).contains(
        "The system was out of memory. DDM asked for memory and got none, so it had to stop at once."
    ));
}

/// A crash reading a page back from a disk that stopped answering is the disk's.
#[test]
fn an_in_page_error_is_the_disks() {
    let mut a = frozen();
    a.requesting = Some(1);
    a.reason = Some("EXCEPTION_IN_PAGE_ERROR_READ / STATUS_IO_DEVICE_ERROR".into());
    let input = Input {
        kind: Some(Kind::Crash),
        notes: Notes {
            session: windows(),
            ..Default::default()
        },
        analysis: Some(&a),
        ..Default::default()
    };
    let t = text(&input, None);
    assert!(
        t.contains("Windows couldn't read a page of DDM's memory or program back from the disk"),
        "{t}"
    );
}
