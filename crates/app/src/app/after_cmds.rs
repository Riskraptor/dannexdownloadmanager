//! After a download (crate::after): the list's Convert to and Send to menus, their commands,
//! what a finished download's rules start, what each finished step changes in the list, and a
//! video's page shared from a paired phone, downloaded in the quality it chose.

use super::*;
use crate::after::{Act, Dest, SendTo, jobs::Event, jobs::Work};
use mdm_tools::convert::Target;

/// The folder picker's key (Send to → Other folder...).
const PICK: &str = "after-send-folder";

impl App {
    /// Download `id` just finished: what its own choice or its category's rule says happens to
    /// its file.
    pub(super) fn after_finished(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let then = self.settings.after.then_for(id, &item.category.key());
        let whole_file = item.torrent.is_none() && item.gallery.is_none();
        if self.settings.after.forget(id) {
            self.dirty = true;
        }
        if then.is_empty() || !whole_file {
            return;
        }
        // A conversion only of what is video or sound; its sending of whatever it is.
        let convert = then
            .convert
            .filter(|_| crate::after::media_name(&item.file_name));
        self.after_work(id, convert, then.send);
    }

    /// Start `convert` and then `send` for download `id`'s file.
    fn after_work(&mut self, id: u64, convert: Option<Target>, send: Option<Dest>) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if convert.is_none() && send.is_none() {
            return;
        }
        let rules = &self.settings.after;
        self.after.jobs.add(Work {
            id,
            file: item.dest.clone(),
            convert,
            send,
            keep_original: rules.keep_original,
            cloud_move: rules.cloud_move,
            hardware: rules.hardware,
        });
    }

    /// At every frame: the work's progress and outcomes, the folder picked, the rules window.
    pub(super) fn after_poll(&mut self, ctx: &egui::Context) {
        if let Some(dir) = winui::picked(ctx, PICK) {
            for id in std::mem::take(&mut self.after.picking_for) {
                self.after_send_or_plan(id, Dest::Folder { path: dir.clone() });
            }
        }
        for event in self.after.jobs.poll() {
            self.after_event(event);
        }
        if self.after.jobs.busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        crate::after::publish(&self.after.jobs);
        if let Some(w) = &mut self.after.window {
            match w.show(ctx, &self.after.clouds) {
                Outcome::Open => {}
                Outcome::Closed => self.after.window = None,
                Outcome::Done(rules) => {
                    // The downloads' own choices aren't the window's: kept as they are now.
                    let downloads = std::mem::take(&mut self.settings.after.downloads);
                    self.settings.after = rules;
                    self.settings.after.downloads = downloads;
                    self.after.window = None;
                    self.dirty = true;
                }
            }
        }
    }

    /// What a finished step changes: the download's log, and its file when the new one took
    /// its place (the original converted away, or moved to a cloud folder).
    fn after_event(&mut self, event: Event) {
        match event {
            Event::Converted {
                id,
                from,
                to,
                target,
                keep_original,
            } => {
                let name = file_name_of(&to);
                // Moved to the Recycle Bin on the conversion's thread (jobs.rs).
                let trashed = !keep_original && !from.exists();
                let size = std::fs::metadata(&to).map(|m| m.len()).ok();
                let Some(item) = self.item(id) else { return };
                item.note(crate::i18n::fmt(
                    // i18n: a download's log: its file was converted; {target} what to ("MP3 · 320 kbps", "MP4 for phones"), {file} the new file's name
                    crate::i18n::t("Converted to {target}: {file}"),
                    &[
                        ("target", crate::i18n::t(crate::after::target_label(target))),
                        ("file", &name),
                    ],
                ));
                if trashed && item.dest == from {
                    super::moves::take_place(item, to);
                    if let Some(s) = size {
                        item.size = Some(s);
                        item.downloaded = s;
                    }
                    // i18n: a download's log: after its conversion, the original file went to the Recycle Bin (the Trash) and the download is the new file
                    item.note(crate::i18n::t(
                        "The original went to the Recycle Bin; the download is the new file",
                    ));
                }
                self.dirty = true;
            }
            Event::Sent {
                id,
                from,
                to,
                moved,
            } => {
                let Some(item) = self.item(id) else { return };
                let folder = to
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                item.note(crate::i18n::fmt(
                    // i18n: a download's log: its file was copied (or moved) into a folder (a cloud service's: OneDrive…); {folder} where
                    crate::i18n::t("Sent to {folder}"),
                    &[("folder", &crate::i18n::ltr(&folder))],
                ));
                if moved && item.dest == from {
                    super::moves::take_place(item, to);
                }
                self.dirty = true;
            }
            Event::Offer { id, file } => {
                // The file is looked at beside the window.
                let remote = self.remote.clone();
                self.ask_beside(move || super::beside::Beside::PhoneOffered {
                    id,
                    offered: remote.is_some_and(|r| r.offer(&file).is_ok()),
                });
            }
            Event::Failed {
                id,
                converting,
                why,
            } => {
                let Some(item) = self.item(id) else { return };
                let text = if converting {
                    // i18n: a download's log: its file couldn't be converted; {why} the reason
                    crate::i18n::t("Couldn't convert it: {why}")
                } else {
                    // i18n: a download's log: its file couldn't be sent to a folder; {why} the reason
                    crate::i18n::t("Couldn't send it: {why}")
                };
                item.note(crate::i18n::fmt(text, &[("why", &why)]));
                tracing::info!("after download {id}: {why}");
            }
        }
    }

    /// Download `id`'s file is offered to the paired phone, or can't be: its log says so.
    pub(super) fn phone_offered(&mut self, id: u64, offered: bool) {
        let Some(item) = self.item(id) else { return };
        item.note(if offered {
            // i18n: a download's log: its file is offered to the paired phone, whose DDM page saves it
            crate::i18n::t("Sent to the paired phone: its DDM page saves it")
        } else {
            // i18n: a download's log: Send to phone failed: no phone is paired; "Options" and "Remote" are DDM's window and tab
            crate::i18n::t("Not sent: pair a phone first (Options, Remote)")
        });
    }

    /// Download `id` sent to `dest` now (finished), or once it finishes (chosen again: not).
    fn after_send_or_plan(&mut self, id: u64, dest: Dest) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if item.status == Status::Complete {
            self.after_work(id, None, Some(dest));
        } else {
            self.settings.after.toggle_send(id, dest);
            self.dirty = true;
        }
    }

    /// Convert to / Send to's commands on the downloads chosen (`target`'s).
    pub(super) fn after_cmd(&mut self, act: Act, target: Option<u64>, ctx: &egui::Context) {
        let ids = self.targets(target);
        match act {
            Act::Convert(t) => {
                for id in ids {
                    let Some(item) = self.items.iter().find(|i| i.id == id) else {
                        continue;
                    };
                    if !crate::after::media_name(&item.file_name) {
                        continue;
                    }
                    if item.status == Status::Complete {
                        self.after_work(id, Some(t), None);
                    } else {
                        self.settings.after.toggle_convert(id, t);
                        self.dirty = true;
                    }
                }
            }
            Act::Send(SendTo::Phone) => {
                let paired = self
                    .remote
                    .as_ref()
                    .is_some_and(|r| !r.devices().is_empty())
                    && self.settings.remote_on;
                if !paired {
                    // Nobody to send to yet: Options → Remote, pairing.
                    self.run(Cmd::Options, None, ctx);
                    self.options = self.options.take().map(|o| o.with_pairing());
                    self.raise_options = true;
                    return;
                }
                for id in ids {
                    self.after_send_or_plan(id, Dest::Phone);
                }
            }
            // One phone alone (its outbox: it takes the file when it can, from anywhere); a
            // torrent's or a gallery's folder as a folder. Asked first when the phone can't take
            // it now (away, or the remote control off: app/phone_transfers.rs).
            Act::Send(SendTo::PhoneNo(k)) => {
                let Some(r) = self.remote.clone() else { return };
                let Some(device) = r.devices().into_iter().nth(usize::from(k)) else {
                    return;
                };
                let mut paths = Vec::new();
                let mut sent = Vec::new();
                for id in ids {
                    let Some(item) = self.item(id) else { continue };
                    if item.status != Status::Complete {
                        // i18n: a download's log: Send to a phone was chosen before it finished; send it once it has
                        item.note(crate::i18n::t("Not sent: it isn't finished yet").to_owned());
                        continue;
                    }
                    paths.push(item.dest.clone());
                    sent.push(id);
                }
                if !paths.is_empty() {
                    self.send_to_phone(&device.id, paths, sent);
                }
            }
            Act::Send(SendTo::Cloud(service)) => {
                for id in ids {
                    self.after_send_or_plan(id, Dest::Cloud { service });
                }
            }
            Act::Send(SendTo::Folder) => {
                self.after.picking_for = ids;
                // i18n: title of the folder picker
                let title = crate::i18n::t("Select a folder").to_owned();
                winui::start_pick(ctx, PICK, move || {
                    rfd::FileDialog::new().set_title(title).pick_folder()
                });
            }
            Act::KeepOriginal => {
                self.settings.after.keep_original = !self.settings.after.keep_original;
                self.dirty = true;
            }
            Act::CloudMove => {
                self.settings.after.cloud_move = !self.settings.after.cloud_move;
                self.dirty = true;
            }
            Act::Rules => {
                if self.after.window.is_none() {
                    self.after.window =
                        Some(crate::after::window::RulesWindow::new(&self.settings.after));
                }
            }
            Act::Stop => {
                for id in ids {
                    self.after.jobs.stop(id);
                }
            }
        }
    }

    /// Downloads `ids` left the list: their work stops, their choices go.
    pub(super) fn after_forget(&mut self, ids: &[u64]) {
        for id in ids {
            self.after.jobs.forget(*id);
            if self.settings.after.forget(*id) {
                self.dirty = true;
            }
        }
    }

    /// The list's right-click menu's Convert to and Send to, for the downloads `chosen`: on a
    /// finished one they act now; on one still downloading they are chosen for when it
    /// finishes (with a check mark), and chosen again, taken back.
    pub(super) fn after_entries(&self, chosen: &[&Item]) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Item as I, Sep, Sub};
        let files: Vec<&&Item> = chosen
            .iter()
            .filter(|i| i.torrent.is_none() && i.gallery.is_none())
            .collect();
        let media = files.iter().any(|i| crate::after::media_name(&i.file_name));
        let sound_only = files.iter().all(|i| crate::after::sound_name(&i.file_name));
        // One download still downloading: its choices show checked.
        let plan = match chosen {
            [one] if one.status != Status::Complete => {
                self.settings.after.downloads.get(&one.id).cloned()
            }
            _ => None,
        }
        .unwrap_or_default();
        let working = chosen.iter().any(|i| self.after.jobs.has(i.id));
        let rules = &self.settings.after;
        let mut convert: Vec<MenuEntry<Cmd>> = Vec::new();
        for t in Target::all() {
            if t == Target::Phone {
                convert.push(Sep);
            }
            convert.push(I(
                menu_label_of(crate::after::target_label(t)),
                Cmd::After(Act::Convert(t)),
                media && !(t.video() && sound_only),
                plan.convert == Some(t),
            ));
        }
        convert.extend([
            Sep,
            I(
                menu_label_of(crate::after::window::KEEP_ORIGINAL),
                Cmd::After(Act::KeepOriginal),
                true,
                rules.keep_original,
            ),
            Sep,
            // i18n: Convert to / Send to menus: opens the window choosing what happens to each category's downloads once finished
            I("Automatically...", Cmd::After(Act::Rules), true, false),
        ]);
        let mut send: Vec<MenuEntry<Cmd>> = vec![
            // i18n: Send to: the phones paired with DDM (Options → Remote), whose page offers the file to save
            I(
                "Phone",
                Cmd::After(Act::Send(SendTo::Phone)),
                !files.is_empty(),
                plan.send == Some(Dest::Phone),
            ),
        ];
        // Each paired phone alone, by its name (the list's order: `SendTo::PhoneNo`).
        let phones = self
            .remote
            .as_ref()
            .map(|r| r.devices())
            .unwrap_or_default();
        // A torrent's or a gallery's folder goes as a folder.
        for (k, d) in phones.iter().take(16).enumerate() {
            send.push(I(
                menu_label_of(&crate::i18n::isolate(&d.name)),
                Cmd::After(Act::Send(SendTo::PhoneNo(k as u8))),
                !chosen.is_empty(),
                false,
            ));
        }
        let places = self.after.clouds.places();
        if !places.is_empty() {
            send.push(Sep);
        }
        for p in &places {
            send.push(I(
                menu_label_of(p.service.name()),
                Cmd::After(Act::Send(SendTo::Cloud(p.service))),
                !files.is_empty(),
                plan.send == Some(Dest::Cloud { service: p.service }),
            ));
        }
        send.extend([
            I(
                // i18n: Send to: choose a folder on this computer (a shared folder, a USB drive…)
                "Other folder...",
                Cmd::After(Act::Send(SendTo::Folder)),
                !files.is_empty(),
                matches!(plan.send, Some(Dest::Folder { .. })),
            ),
            Sep,
            I(
                menu_label_of(crate::after::window::CLOUD_MOVE),
                Cmd::After(Act::CloudMove),
                !places.is_empty(),
                rules.cloud_move,
            ),
            Sep,
            I("Automatically...", Cmd::After(Act::Rules), true, false),
        ]);
        let mut entries = vec![
            // i18n: right-click menu of a download: the submenu converting its video or sound file (MP3, M4A, an MP4 for phones, a smaller video)
            Sub("Convert to", !files.is_empty(), convert),
            // i18n: right-click menu of a download: the submenu sending its file to the paired phone or a cloud folder (OneDrive, Google Drive…)
            Sub("Send to", !files.is_empty(), send),
        ];
        if working {
            // i18n: right-click menu: stops the conversion or the sending running (or waiting) for the download
            entries.push(I(
                "Stop converting and sending",
                Cmd::After(Act::Stop),
                true,
                false,
            ));
        }
        entries
    }

    /// A video's page shared from a paired device (#141): downloaded in the quality the phone
    /// chose, without a window; `ask` opens Download video on the computer. None when `cmd`
    /// isn't a video's page (it is added as any address). Not chosen yet: the phone is asked
    /// (`{"video": true}`).
    pub(super) fn remote_video(&mut self, cmd: &ipc::Command) -> Option<String> {
        let page = url::Url::parse(cmd.url.as_deref()?.trim()).ok()?;
        if !mdm_tools::pages::is_video_page(&page) {
            return None;
        }
        // A server's command line (`--headless`, no phone to ask): the default quality.
        let quality = match cmd.video_quality.as_deref() {
            None | Some("") if !cmd.remote => "1080",
            q => q.unwrap_or(""),
        };
        if quality.is_empty() {
            return Some(serde_json::json!({ "video": true }).to_string());
        }
        if quality == "ask" && !self.headless {
            let context = ipc::Command {
                video_page: Some(page.to_string()),
                video_title: cmd.video_title.clone(),
                ..Default::default()
            };
            self.open_video_page(page.to_string(), context);
            return Some(serde_json::json!({ "pending": true, "quality": quality }).to_string());
        }
        let crate::postdlg::VideoQuality {
            selector,
            ext,
            sound,
        } = crate::postdlg::VideoQuality::named(quality);
        let category = if sound && !Category::Music.deleted() {
            Category::Music
        } else {
            Category::Video
        };
        let dir = self.settings.category_dir(category, &self.downloads);
        // Its title as the phone's app shared it; none (Facebook's share sheet gives only the
        // address): the address's id until the real title is looked up beside it.
        let titled = shared_title(cmd.video_title.as_deref().unwrap_or(""), &page);
        let stem = titled
            .clone()
            .unwrap_or_else(|| mdm_engine::naming::sanitize(&address_id(&page)));
        if titled.is_none() {
            self.look_video_title(&page, stem.clone());
        }
        self.add_video(crate::videodlg::VideoAdd {
            page,
            selector,
            dest: dir.join(format!("{stem}.{ext}")),
            category,
            size: None,
            size_approx: false,
            start_now: !cmd.later,
            context: ipc::Command::default(),
            subs: Default::default(),
            remember: None,
            preloaded: None,
            direct: None,
            take: Default::default(),
        });
        self.dirty = true;
        // The phone shows the quality it is downloaded in.
        Some(serde_json::json!({ "pending": true, "quality": quality }).to_string())
    }
}

/// A label made elsewhere (a target's, a service's), translated, as a menu entry's.
fn menu_label_of(english: &str) -> &'static str {
    crate::chrome::label(crate::i18n::t(english))
}

fn file_name_of(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A shared video's name from the title the phone's app shared, as a video found in the browser
/// is named (`naming::title_stem`: the site's words off, safe on every system); None when it
/// names nothing (empty, an address, a bare id, only the site's name).
pub(super) fn shared_title(title: &str, page: &url::Url) -> Option<String> {
    let t = title.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        return None;
    }
    mdm_engine::naming::title_stem([t], Some(page.as_str()), &[])
}

/// What a shared video is called until its title is known: its address's id (`?v=`, else the
/// last part of its path).
pub(super) fn address_id(page: &url::Url) -> String {
    page.query_pairs()
        .find(|(k, _)| k == "v")
        .map(|(_, v)| v.into_owned())
        .or_else(|| {
            page.path_segments()
                .and_then(|mut s| s.rfind(|x| !x.is_empty()).map(str::to_owned))
        })
        .unwrap_or_else(|| "video".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shared video is named by the title its app shared, the site's words off; a title that
    /// names nothing (none, an address, a bare id, the site's name) leaves the address's id for
    /// now (its real title is looked up).
    #[test]
    fn a_shared_video_is_named_by_its_title() {
        let page = url::Url::parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(
            shared_title("Never Gonna - YouTube", &page).as_deref(),
            Some("Never Gonna")
        );
        assert_eq!(shared_title("", &page), None);
        assert_eq!(shared_title("https://youtu.be/x", &page), None);
        assert_eq!(address_id(&page), "dQw4w9WgXcQ");
        let short = url::Url::parse("https://youtu.be/abc123/").unwrap();
        assert_eq!(shared_title("  ", &short), None);
        assert_eq!(address_id(&short), "abc123");
        let fb = url::Url::parse("https://www.facebook.com/watch/?v=1459196862990387").unwrap();
        assert_eq!(shared_title("1459196862990387", &fb), None);
        assert_eq!(shared_title("(3) Facebook", &fb), None);
        assert_eq!(
            shared_title("Sunset over the lake | Facebook", &fb).as_deref(),
            Some("Sunset over the lake")
        );
        assert_eq!(address_id(&fb), "1459196862990387");
    }
}
