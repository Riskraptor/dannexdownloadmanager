//! The checks' threads as the window holds them: the worker (marks, content, hashes) and
//! VirusTotal's checker, their answers, and the settings applied to them.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{Held, Job, Update, VT_ON, WarnDialog, motw, vt, worker};

/// The checks of finished downloads: their thread, VirusTotal's, and the answers coming back.
#[derive(Default)]
pub struct Hub {
    worker: Option<worker::Worker>,
    checker: Option<vt::Checker>,
    updates: Option<std::sync::mpsc::Receiver<Update>>,
    found: Option<std::sync::mpsc::Receiver<vt::Found>>,
    /// Running or waiting checks: their cancel flags.
    pub(crate) running: std::collections::HashMap<u64, std::sync::Arc<AtomicBool>>,
    /// The settings last applied: (mark files, VirusTotal on, its key).
    applied: Option<(bool, bool, String)>,
    /// The list's facts taken in at start (warnings, hashes to go on with, lookups).
    pub(crate) resumed: bool,
    /// The warning shown, and those waiting their turn.
    pub(crate) warning: Option<WarnDialog>,
    pub(crate) waiting: std::collections::VecDeque<Held>,
}

impl Hub {
    /// The threads, once (their answers wake the window through `ctx`).
    fn start(&mut self, ctx: &egui::Context) {
        if self.worker.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        self.worker = Some(worker::Worker::start(tx, move || c.request_repaint()));
        self.updates = Some(rx);
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        let api = std::env::var("MDM_TEST_VT_API")
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .unwrap_or_else(|| vt::API.to_owned());
        self.checker = Some(vt::Checker::start(&api, tx, move || c.request_repaint()));
        self.found = Some(rx);
    }

    /// The settings that concern it, applied when they changed: whether files are marked, and
    /// VirusTotal's switch and key.
    pub fn configure(&mut self, s: &crate::settings::Settings, ctx: &egui::Context) {
        let now = (s.mark_of_web, s.vt_auto, s.vt_key.trim());
        if self
            .applied
            .as_ref()
            .is_some_and(|(m, v, k)| (*m, *v, k.as_str()) == now)
        {
            return;
        }
        self.start(ctx);
        motw::set_on(s.mark_of_web);
        let on = s.vt_auto && vt::key_ok(&s.vt_key);
        VT_ON.store(on, Ordering::Relaxed);
        if let Some(c) = &self.checker {
            c.configure(on, &s.vt_key);
        }
        self.applied = Some((s.mark_of_web, s.vt_auto, s.vt_key.trim().to_owned()));
    }

    /// Check a finished download (`job.cancel` is set when it goes or starts again).
    pub fn push(&mut self, mut job: Job, ctx: &egui::Context) {
        self.start(ctx);
        if let Some(old) = self.running.remove(&job.id) {
            old.store(true, Ordering::Relaxed);
        }
        job.cancel = std::sync::Arc::default();
        self.running.insert(job.id, job.cancel.clone());
        if let Some(w) = &self.worker {
            w.push(job);
        }
    }

    /// Stop download `id`'s check, if one runs or waits.
    pub fn cancel(&mut self, id: u64) {
        if let Some(c) = self.running.remove(&id) {
            c.store(true, Ordering::Relaxed);
        }
        if let Some(c) = &self.checker {
            c.forget(id);
        }
    }

    /// Ask VirusTotal about download `id`'s hash.
    pub fn ask(&self, id: u64, sha256: &str) {
        if let Some(c) = &self.checker {
            c.ask(id, sha256);
        }
    }

    pub fn take_updates(&mut self) -> Vec<Update> {
        self.updates
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }

    pub fn take_found(&mut self) -> Vec<vt::Found> {
        self.found
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }
}
