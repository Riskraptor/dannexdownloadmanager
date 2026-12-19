//! When Explorer starts again, the new taskbar tells every window so, and winit answers for DDM's
//! (vendor/winit). Windows hands a window other programs' messages while that answer waits for
//! Explorer; one of them hung the window for good, all of DDM's windows with it, until DDM was
//! ended. Here a window of winit's, hidden and kept off the taskbar, hears of a new taskbar over
//! and over while a second thread asks it for its size limits, as a window manager does.
#![cfg(windows)]
// Two plain messages to a window of our own.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use egui_winit::winit;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use windows_sys::Win32::UI::WindowsAndMessaging::{
    MINMAXINFO, RegisterWindowMessageW, SMTO_NORMAL, SendMessageTimeoutW, WM_GETMINMAXINFO,
};

/// How often the taskbar starts again.
const TIMES: usize = 400;

struct Hidden {
    window: Option<Window>,
    made: mpsc::Sender<isize>,
}

impl ApplicationHandler for Hidden {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let hidden = Window::default_attributes()
            .with_visible(false)
            .with_active(false)
            .with_skip_taskbar(true);
        let window = event_loop.create_window(hidden).unwrap();
        if let RawWindowHandle::Win32(h) = window.window_handle().unwrap().as_raw() {
            self.made.send(h.hwnd.get()).unwrap();
        }
        self.window = Some(window);
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        event_loop.exit();
    }
}

/// Sends `message` to `window` and waits for its answer, 5 s at most: false when none came.
fn answered(window: isize, message: u32) -> bool {
    // Filled in by the window; large enough for what WM_GETMINMAXINFO writes.
    let mut limits = MINMAXINFO::default();
    let mut result = 0;
    // SAFETY: a message to this process's own window, its data on this stack until it is answered
    // (the window's thread lives as long as the test).
    let sent = unsafe {
        SendMessageTimeoutW(
            window as _,
            message,
            0,
            if message == WM_GETMINMAXINFO {
                (&raw mut limits) as isize
            } else {
                0
            },
            SMTO_NORMAL,
            5_000,
            &mut result,
        )
    };
    sent != 0
}

#[test]
fn a_new_taskbar_does_not_hang_the_window() {
    let (made, window) = mpsc::channel();
    let (over, ended) = mpsc::channel();
    let (proxy, quit) = mpsc::channel();
    std::thread::spawn(move || {
        let event_loop = EventLoop::<()>::with_user_event()
            .with_any_thread(true)
            .build()
            .unwrap();
        proxy.send(event_loop.create_proxy()).unwrap();
        let mut app = Hidden { window: None, made };
        event_loop.run_app(&mut app).unwrap();
        over.send(()).unwrap();
    });
    let window = window.recv_timeout(Duration::from_secs(20)).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let asking = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) && answered(window, WM_GETMINMAXINFO) {}
        })
    };
    let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated name, read during the call.
    let taskbar_created = unsafe { RegisterWindowMessageW(name.as_ptr()) };
    let answers = (0..TIMES)
        .take_while(|_| answered(window, taskbar_created))
        .count();
    stop.store(true, Ordering::Relaxed);
    assert_eq!(answers, TIMES, "the window hung");
    asking.join().unwrap();
    quit.recv().unwrap().send_event(()).unwrap();
    ended.recv_timeout(Duration::from_secs(20)).unwrap();
}
