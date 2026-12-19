//! DDM ends with the session: Windows shutting down, restarting or signing out, a setup closing
//! the programs whose files it replaces, Linux's logout. The app saves and stops as at an Exit
//! (`App::end_session`), between two frames, and the process ends: it was ended in the middle of
//! its work, the list's last changes and the downloads' last seconds unsaved, and the crash
//! monitor took it for a crash.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

/// The end is asked of the next frame: by a signal (Linux, macOS), which is heard on another
/// thread, or by Windows in the middle of a frame.
static ASKED: AtomicBool = AtomicBool::new(false);

/// The app as eframe runs it, shared with what hears the session's end.
pub struct Shared(Rc<RefCell<App>>);

impl Shared {
    pub fn new(app: App) -> Shared {
        let app = Rc::new(RefCell::new(app));
        #[cfg(windows)]
        {
            // Not kept alive by it: eframe drops the app at an Exit, which saves.
            let app = Rc::downgrade(&app);
            crate::win32::on_session_end(move |why| {
                let Some(app) = app.upgrade() else {
                    return; // ending already
                };
                tracing::info!("Windows ends the session ({why:?})");
                match app.try_borrow_mut() {
                    Ok(mut app) => {
                        app.end_session();
                        // Signing out, the notification area goes as well.
                        if why == crate::win32::SessionEnd::Closed {
                            app.take_down_tray();
                        }
                        end()
                    }
                    // A frame is being made, a window of the system's open in it.
                    Err(_) => ASKED.store(true, Ordering::Release),
                };
            });
        }
        Shared(app)
    }
}

/// Ask for the end at the next frame, which `wake` brings.
#[cfg(unix)]
pub fn ask(wake: &dyn Fn()) {
    ASKED.store(true, Ordering::Release);
    wake();
}

/// All is saved: the process ends, the crash monitor told that it was meant to.
fn end() -> ! {
    crate::crash::clean_exit();
    #[cfg(unix)]
    crate::unix::end_process(0);
    #[cfg(windows)]
    std::process::exit(0)
}

impl eframe::App for Shared {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let mut app = self.0.borrow_mut();
        if ASKED.load(Ordering::Acquire) {
            app.end_session();
            end();
        }
        eframe::App::logic(&mut *app, ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut *self.0.borrow_mut(), ui, frame);
    }
}
