//! The safety checks of finished downloads as the window runs them (crate::safety): started as a
//! download completes and its file is in place, their answers taken into its facts (saved with
//! the list), the files that warn handed to the Open gate, and the warning before Open.

use super::*;
use crate::safety::{self, Facts, Job, Update};

impl App {
    /// Download `id` completed, its file in place (after a deferred rename, with its virus
    /// check): its mark looked at again, its content and its hash checked beside the window, and
    /// VirusTotal asked once the hash is known (when that is on). Its facts start anew.
    pub(super) fn safety_finished(&mut self, id: u64) {
        let ctx = self.ui_ctx.clone();
        let Some(i) = self.item(id) else { return };
        if i.status != Status::Complete {
            return;
        }
        // A file DDM's engine downloaded: marked on its part file, looked at again now (videos,
        // galleries and torrents are marked their own way, as their files are made).
        let plain = i.video.is_none() && i.torrent.is_none() && i.gallery.is_none();
        let referrer = i.context.referer.clone().or_else(|| i.page.clone());
        let mark = plain.then(|| (i.url.clone(), referrer));
        // The hash the engine verified before the file was put in place.
        let known = i
            .checksum
            .as_ref()
            .filter(|h| plain && h.algo == mdm_engine::verify::Algo::Sha256)
            .map(|h| hex::encode(&h.value));
        i.safety = Some(Facts::default());
        let path = i.dest.clone();
        safety::gate_set(id, Vec::new());
        self.safety.push(
            Job {
                id,
                path,
                mark,
                known,
                resume: None,
                cancel: Default::default(),
            },
            &ctx,
        );
        self.dirty = true;
    }

    /// At every pass: Options' settings applied, the checks' answers taken in, File Properties'
    /// asks and the files held at Open.
    pub(super) fn poll_safety(&mut self) {
        let ctx = self.ui_ctx.clone();
        self.safety.configure(&self.settings, &ctx);
        safety::downloads_running(self.items.iter().any(|i| i.live.is_some()));
        if !self.safety.resumed {
            self.safety.resumed = true;
            self.safety_resume();
        }
        for id in safety::take_wanted() {
            self.safety_again(id);
        }
        for u in self.safety.take_updates() {
            self.safety_update(u);
        }
        for f in self.safety.take_found() {
            self.safety_found(f.id, &f.sha256, f.vt);
        }
        // Checks of downloads gone from the list, or started again, stop.
        let stale: Vec<u64> = self
            .safety
            .running
            .keys()
            .copied()
            .filter(|id| {
                !self
                    .items
                    .iter()
                    .any(|i| i.id == *id && i.status == Status::Complete)
            })
            .collect();
        for id in stale {
            self.safety.cancel(id);
        }
        // The files that warn follow their download (moved, renamed, removed, trusted).
        for (id, paths) in safety::gate_flagged() {
            let now = self
                .items
                .iter()
                .find(|i| i.id == id && i.status == Status::Complete)
                .map(safety::warnings)
                .unwrap_or_default();
            if now.iter().map(|(p, _)| p).ne(paths.iter()) {
                safety::gate_set(id, now);
            }
        }
        for held in safety::take_held() {
            if !self.safety.waiting.contains(&held)
                && self.safety.warning.as_ref().is_none_or(|w| w.held != held)
            {
                self.safety.waiting.push_back(held);
            }
        }
    }

    /// Once, at start: the warnings of the files saved with facts, the hashes DDM's exit cut
    /// short taken up again, and the lookups that hadn't been made.
    fn safety_resume(&mut self) {
        let mut again = Vec::new();
        for i in self.items.iter().filter(|i| i.status == Status::Complete) {
            let Some(f) = &i.safety else { continue };
            let w = safety::warnings(i);
            if !w.is_empty() {
                safety::gate_set(i.id, w);
            }
            if f.sha256.is_none() && f.partial.is_some() {
                again.push(i.id);
            } else if let Some(h) = &f.sha256
                && f.vt.is_none()
                && safety::vt_wanted(&i.file_name, f)
            {
                self.safety.ask(i.id, h);
            }
            for inner in f.inner.iter().filter(|x| x.vt.is_none()) {
                if safety::vt_on() {
                    self.safety.ask(i.id, &inner.sha256);
                }
            }
        }
        for id in again {
            self.safety_again(id);
        }
    }

    /// Check a finished download that has no hash (File Properties asked, or its hash was cut
    /// short): going on from where it was when the file is the same.
    fn safety_again(&mut self, id: u64) {
        let ctx = self.ui_ctx.clone();
        if self.safety.running.contains_key(&id) {
            return;
        }
        let Some(i) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if i.status != Status::Complete || i.missing {
            return;
        }
        let resume = i
            .safety
            .as_ref()
            .and_then(|f| Some((f.partial.clone()?, f.stamp?)));
        let job = Job {
            id,
            path: i.dest.clone(),
            mark: None,
            known: None,
            resume,
            cancel: Default::default(),
        };
        self.safety.push(job, &ctx);
    }

    fn safety_update(&mut self, u: Update) {
        let id = match &u {
            Update::Sniffed { id, .. }
            | Update::Partial { id, .. }
            | Update::Hashed { id, .. }
            | Update::Folder { id, .. }
            | Update::Ended { id } => *id,
        };
        if matches!(
            u,
            Update::Hashed { .. } | Update::Folder { .. } | Update::Ended { .. }
        ) {
            self.safety.running.remove(&id);
        }
        let vt = safety::vt_on();
        let Some(item) = self.item(id) else { return };
        if item.status != Status::Complete {
            return;
        }
        let name = item.file_name.clone();
        let f = item.safety.get_or_insert_with(Facts::default);
        let mut ask = Vec::new();
        match u {
            Update::Sniffed {
                content, mismatch, ..
            } => {
                f.content = content;
                f.mismatch = mismatch;
            }
            Update::Partial { state, stamp, .. } => {
                f.partial = Some(state);
                f.stamp = Some(stamp);
            }
            Update::Hashed { sha256, stamp, .. } => {
                f.sha256 = Some(sha256.clone());
                f.stamp = Some(stamp);
                f.partial = None;
                if f.vt.is_none() && safety::vt_wanted(&name, f) {
                    ask.push(sha256);
                }
            }
            Update::Folder {
                inner, mismatch, ..
            } => {
                f.folder = true;
                f.mismatch = mismatch;
                f.inner = inner;
                if vt {
                    ask.extend(f.inner.iter().map(|i| i.sha256.clone()));
                }
            }
            Update::Ended { .. } => return,
        }
        let warns = safety::warnings(item);
        let tell = item
            .safety
            .as_ref()
            .and_then(|f| f.mismatch.as_ref())
            .filter(|m| m.is_danger())
            .map(|m| safety::disguise_text(m.real, &m.ext));
        if let Some(text) = &tell
            && !item.log.iter().any(|(_, t)| t == text)
        {
            item.note(text.clone());
        }
        safety::gate_set(id, warns);
        for h in ask {
            self.safety.ask(id, &h);
        }
        self.dirty = true;
    }

    /// VirusTotal's answer about download `id`'s hash `sha256`: kept, and a flagged file said
    /// in its log and its Download complete window (or a message when that isn't open).
    fn safety_found(&mut self, id: u64, sha256: &str, vt: safety::Vt) {
        let Some(item) = self.item(id) else { return };
        let Some(f) = item.safety.as_mut() else {
            return;
        };
        let mut file = None;
        if f.sha256.as_deref() == Some(sha256) {
            f.vt = Some(vt);
        }
        for inner in f.inner.iter_mut().filter(|i| i.sha256 == sha256) {
            inner.vt = Some(vt);
            file = Some(inner.path.clone());
        }
        let text = if vt.flagged() {
            let w = safety::Warning::Flagged {
                malicious: vt.malicious,
                of: vt.of,
            };
            let t = safety::warning_text(&w);
            Some(match &file {
                Some(file) => format!("{}: {t}", crate::i18n::isolate(&file.to_string_lossy())),
                None => t,
            })
        } else {
            None
        };
        let name = item.file_name.clone();
        if let Some(t) = &text {
            item.note(t.clone());
        }
        let warns = safety::warnings(item);
        safety::gate_set(id, warns);
        self.dirty = true;
        if let Some(t) = text {
            match self.complete.iter_mut().find(|c| c.id == id) {
                Some(c) => c.notices.push(t),
                // i18n: window title: the warning before a downloaded program opens (flagged by VirusTotal, a program in disguise, or from an unusual source)
                None => dialogs::tell(crate::i18n::mark("Safety warning"), format!("{name}\n{t}")),
            }
        }
    }

    /// The warning before Open, one at a time: Open anyway opens the file and isn't asked again
    /// for its download; Don't open leaves it.
    pub(super) fn safety_dialogs(&mut self, ctx: &egui::Context) {
        if self.safety.warning.is_none()
            && let Some(held) = self.safety.waiting.pop_front()
        {
            let from = self
                .items
                .iter()
                .find(|i| i.id == held.id)
                .filter(|i| i.torrent.is_none())
                .and_then(|i| {
                    i.url
                        .host_str()
                        .map(|h| h.trim_start_matches("www.").to_owned())
                });
            self.safety.warning = Some(safety::WarnDialog::new(held, from));
        }
        let Some(d) = &mut self.safety.warning else {
            return;
        };
        match d.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => {
                tracing::info!("safety: not opened (download {})", d.held.id);
                self.safety.warning = None;
            }
            Outcome::Done(()) => {
                let held = d.held.clone();
                self.safety.warning = None;
                tracing::info!("safety: opened anyway (download {})", held.id);
                if let Some(item) = self.item(held.id) {
                    if let Some(f) = item.safety.as_mut() {
                        f.trusted = true;
                    }
                    // i18n: a download's log: its file was opened though DDM warned about it
                    item.note(crate::i18n::t("Opened anyway after a safety warning").to_owned());
                }
                safety::gate_set(held.id, Vec::new());
                self.dirty = true;
                crate::dialogs::open_file(&held.path);
            }
        }
    }
}
