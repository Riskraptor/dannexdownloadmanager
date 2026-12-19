//! Files between the paired phones and this computer, the main window's side of them, so none
//! ever looks stuck: a file starting to come is told in the tray and gets its window (a
//! download's progress window, dialogs/phone_file.rs), which follows it to "Saved in <folder>";
//! a window hidden while it comes opens again when it is saved; the questions about very large
//! files (dialogs/phone_ask.rs) are asked one at a time; and sending to a phone that can't take
//! it now (away, or the remote control off) asks first. The Phones view (app/phones_view.rs)
//! shows all of it.

use std::collections::HashSet;

use mdm_remote::receiving::{Stage, UploadView};

use super::*;

/// What the app keeps of the phones' transfers.
#[derive(Default)]
pub(crate) struct PhoneState {
    /// The windows of files coming in, one per group (a file, or the files sent with it).
    pub windows: Vec<dialogs::PhoneFile>,
    /// The uploads (their ids) told and shown this run.
    pub told: HashSet<String>,
    /// The groups whose window was hidden while they came (shown again once saved), and those
    /// whose window was closed once saved (not shown again).
    pub hidden: HashSet<String>,
    pub closed: HashSet<String>,
    /// The question shown about a file a phone wants to send, and those put off (Escape: the
    /// Phones view still asks them).
    pub asking: Option<dialogs::PhoneAsk>,
    pub put_off: HashSet<String>,
    /// The question before sending to a phone that can't take it now.
    pub send_ask: Option<dialogs::PhoneSendAsk>,
    /// The Phones view's own state.
    pub view: super::phones_view::ViewState,
}

/// The group a file from a phone is shown in: the files sent with it, else itself.
pub(super) fn group_key(v: &UploadView) -> String {
    match &v.batch {
        Some(b) => format!("{}:{b}", v.device),
        None => v.id.clone(),
    }
}

impl App {
    /// At every pass: the files coming from the phones told and shown, their windows' and the
    /// questions' answers acted on.
    pub(super) fn phone_transfers(&mut self, ctx: &egui::Context) {
        let Some(r) = self.remote.clone() else {
            return;
        };
        let views = r.receiving();
        let coming = views.iter().any(|v| v.stage != Stage::Saved);
        if coming || !self.phones.windows.is_empty() || self.view == View::Phones {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.tell_new_files(&views);
        self.phone_windows(ctx, &r, &views);
        self.phone_questions(ctx, &r);
        self.phone_send_question(ctx);
    }

    /// A file starting to come (or coming again after a stall): told once, in the tray, and its
    /// group's window opened; a group whose window was hidden opens again once saved.
    fn tell_new_files(&mut self, views: &[UploadView]) {
        for v in views {
            let key = group_key(v);
            let has_window = self.phones.windows.iter().any(|w| w.key == key);
            let group_done = views
                .iter()
                .filter(|x| group_key(x) == key)
                .collect::<Vec<_>>();
            let done = dialogs::group(&group_done).is_some_and(|g| g.done);
            if done && self.phones.hidden.remove(&key) && !has_window {
                self.phones
                    .windows
                    .push(dialogs::PhoneFile::new(&key, &v.device_name));
                continue;
            }
            let active = matches!(v.stage, Stage::Waiting | Stage::Receiving | Stage::Checking);
            if !active || !self.phones.told.insert(v.id.clone()) {
                continue;
            }
            if has_window || self.phones.hidden.contains(&key) || self.phones.closed.contains(&key)
            {
                continue;
            }
            self.phones
                .windows
                .push(dialogs::PhoneFile::new(&key, &v.device_name));
            let title = crate::i18n::fmt(
                // i18n: a notification's title when a paired phone starts sending a file; {device} = the phone's name
                crate::i18n::t("{device} is sending you a file"),
                &[("device", &v.device_name)],
            );
            let body = match v.batch_files.filter(|n| *n > 1) {
                Some(n) => crate::i18n::fmt(
                    // i18n: a notification's text when a paired phone starts sending several files at once; {files} = how many
                    crate::i18n::t("{files} files"),
                    &[("files", &n.to_string())],
                ),
                None => format!("{} ({})", v.name, crate::model::size(v.size)),
            };
            tracing::info!("notification: a paired phone started sending a file");
            self.phone_notify(&title, &body);
        }
    }

    /// A notification in the tray (Linux and macOS: the system's).
    pub(super) fn phone_notify(&self, title: &str, body: &str) {
        match &self.tray {
            Some(t) => t.notify(title, body),
            // Linux and macOS notify without the icon; Windows' come from it.
            #[cfg(not(windows))]
            None => crate::unix::notify(title, body),
            #[cfg(windows)]
            None => {}
        }
    }

    /// The windows of the files coming in, and what their buttons do.
    fn phone_windows(&mut self, ctx: &egui::Context, r: &mdm_remote::Remote, views: &[UploadView]) {
        let mut k = 0;
        while k < self.phones.windows.len() {
            let key = self.phones.windows[k].key.clone();
            let group: Vec<&UploadView> = views.iter().filter(|v| group_key(v) == key).collect();
            let done = dialogs::group(&group).is_some_and(|g| g.done);
            match self.phones.windows[k].show(ctx, &group) {
                Outcome::Open => k += 1,
                Outcome::Closed => {
                    self.phones.windows.remove(k);
                    // Gone from the list (cancelled on the phone, or a day old): nothing more.
                    if done || group.is_empty() {
                        self.phones.closed.insert(key);
                    } else {
                        self.phones.hidden.insert(key);
                    }
                }
                Outcome::Done(answer) => {
                    self.phones.windows.remove(k);
                    self.phones.closed.insert(key);
                    let shown = dialogs::group(&group).map(|g| g.shown.dest.clone());
                    let item = shown
                        .as_ref()
                        .and_then(|d| self.items.iter().find(|i| i.dest == *d).map(|i| i.id));
                    match answer {
                        dialogs::PhoneFileAnswer::Open => {
                            if let Some(d) = &shown {
                                dialogs::open_file(d);
                            }
                        }
                        dialogs::PhoneFileAnswer::ShowInFolder => match (item, &shown) {
                            (Some(id), _) => {
                                let _ = self.act("folder", &[id]);
                            }
                            (None, Some(d)) => crate::dialogs::show_in_folder(d),
                            _ => {}
                        },
                        dialogs::PhoneFileAnswer::ChangeFolder => {
                            if let Some(id) = item {
                                self.phone_file_asks.push(id);
                            }
                        }
                        dialogs::PhoneFileAnswer::Cancel => {
                            for v in group.iter().filter(|v| v.stage != Stage::Saved) {
                                r.cancel_upload(&v.id);
                            }
                            tracing::info!("phones: a file coming from a phone was cancelled");
                        }
                    }
                }
            }
        }
    }

    /// The questions about very large files, one at a time; the first one also told in the tray.
    fn phone_questions(&mut self, ctx: &egui::Context, r: &mdm_remote::Remote) {
        if self.phones.asking.is_none()
            && let Some(a) = r
                .asks()
                .into_iter()
                .find(|a| !self.phones.put_off.contains(&a.id))
        {
            let (first, _) = crate::phones::ask_text(&a);
            // i18n: a notification's title: DDM asks whether to take a file a phone wants to send
            self.phone_notify(crate::i18n::t("Take this file?"), &first);
            self.phones.asking = Some(dialogs::PhoneAsk::new(a));
        }
        let Some(q) = &mut self.phones.asking else {
            return;
        };
        // Answered elsewhere (the Phones view), or gone (the phone gave up).
        if !r.asks().iter().any(|a| a.id == q.ask.id) {
            self.phones.asking = None;
            return;
        }
        match q.show(ctx) {
            Outcome::Open => {}
            Outcome::Done(ok) => {
                r.answer(&q.ask.id, ok);
                tracing::info!(
                    "phones: a file a phone wants to send was {}",
                    if ok { "taken" } else { "refused" }
                );
                self.phones.asking = None;
            }
            Outcome::Closed => {
                self.phones.put_off.insert(q.ask.id.clone());
                self.phones.asking = None;
            }
        }
    }

    /// Send the files at `paths` (downloads `ids`, whose logs say so) to paired device
    /// `device`: at once while it is here; else asked first (away, or the remote control off).
    pub(super) fn send_to_phone(&mut self, device: &str, paths: Vec<PathBuf>, ids: Vec<u64>) {
        let Some(r) = self.remote.clone() else { return };
        let Some(d) = r.devices().into_iter().find(|d| d.id == device) else {
            return;
        };
        let why = if !self.settings.remote_on {
            Some(dialogs::SendWhy::Off)
        } else {
            r.presence(device)
                .filter(|p| !p.here(mdm_remote::devices::now()))
                .map(|p| dialogs::SendWhy::Away(p.seen))
        };
        match why {
            Some(why) => {
                tracing::info!("phones: asked before sending ({why:?})");
                self.phones.send_ask = Some(dialogs::PhoneSendAsk {
                    device_id: d.id,
                    device: d.name,
                    paths,
                    ids,
                    why,
                });
            }
            None => self.phone_send_now(&d.id, &d.name, &paths, &ids),
        }
    }

    /// Off the screens (`/show phones:send`): the files `MDM_TEST_SEND_FILES` names (separated by
    /// `;`) sent to the first phone that is away (else the first), as Send to does.
    pub(super) fn phones_test_send(&mut self) {
        let Some(r) = self.remote.clone() else { return };
        let now = mdm_remote::devices::now();
        let devices = r.devices();
        let away = devices
            .iter()
            .find(|d| r.presence(&d.id).is_some_and(|p| !p.here(now)))
            .or(devices.first());
        let paths: Vec<PathBuf> = std::env::var("MDM_TEST_SEND_FILES")
            .unwrap_or_default()
            .split(';')
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        if let Some(d) = away {
            self.send_to_phone(&d.id.clone(), paths, Vec::new());
        }
    }

    /// The question before sending, and its answer.
    fn phone_send_question(&mut self, ctx: &egui::Context) {
        let Some(q) = &mut self.phones.send_ask else {
            return;
        };
        match q.show(ctx) {
            Outcome::Open => {}
            Outcome::Closed => self.phones.send_ask = None,
            Outcome::Done(()) => {
                let Some(q) = self.phones.send_ask.take() else {
                    return;
                };
                if q.why == dialogs::SendWhy::Off {
                    self.settings.remote_on = true;
                    self.dirty = true;
                    if let Some(r) = &self.remote {
                        crate::remote::listen(r, crate::remote::config(&self.settings));
                    }
                }
                self.phone_send_now(&q.device_id, &q.device, &q.paths, &q.ids);
            }
        }
    }

    /// Send now: each file in the phone's outbox (a folder as a folder). The files are looked at
    /// beside the window (a thousand of them, or a drive that sleeps, take a while); the
    /// downloads' logs are told once they are in (`phone_sent`).
    fn phone_send_now(&mut self, device: &str, name: &str, paths: &[PathBuf], ids: &[u64]) {
        let Some(r) = self.remote.clone() else { return };
        let (device, name) = (device.to_owned(), name.to_owned());
        let (paths, ids) = (paths.to_vec(), ids.to_vec());
        self.ask_beside(move || {
            let (sent, why) = r.offer_many_to(&paths, &device);
            tracing::info!("phones: {sent} file(s) sent to a phone");
            super::beside::Beside::PhoneSent { name, ids, why }
        });
    }

    /// Files are in a phone's outbox (or why some aren't): the downloads' logs say so.
    pub(super) fn phone_sent(&mut self, name: &str, ids: &[u64], why: &[String]) {
        let note = if why.is_empty() {
            crate::i18n::fmt(
                // i18n: a download's log: its file waits for one paired phone, which takes it when it can; {device} = the phone's name
                crate::i18n::t("Sent to {device}: it takes it when it can"),
                &[("device", name)],
            )
        } else {
            crate::i18n::fmt(
                // i18n: a download's log: Send to a phone failed; {why} = the reason
                crate::i18n::t("Not sent: {why}"),
                &[("why", &why.join("; "))],
            )
        };
        for id in ids {
            if let Some(item) = self.item(*id) {
                item.note(note.clone());
            }
        }
        self.dirty = true;
    }

    /// A finished file from a phone (`upload_landed`) whose start no pass saw (a small file,
    /// come whole between two passes): its window, saved, unless its group has one or was
    /// closed.
    pub(super) fn phone_landed_window(&mut self, dest: &std::path::Path) {
        let Some(r) = self.remote.clone() else { return };
        let Some(v) = r.receiving().into_iter().find(|v| v.dest == dest) else {
            return;
        };
        let key = group_key(&v);
        self.phones.told.insert(v.id.clone());
        if self.phones.windows.iter().any(|w| w.key == key)
            || self.phones.closed.contains(&key)
            || self.phones.hidden.contains(&key)
        {
            return;
        }
        self.phones
            .windows
            .push(dialogs::PhoneFile::new(&key, &v.device_name));
    }
}
