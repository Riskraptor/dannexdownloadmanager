//! Options → Remote → Files and reach...: reach this computer from anywhere (crates/reach), where
//! files from phones go (the download folder by category, a folder per phone, one folder with
//! Browse..., or ask each time; each phone's own folder), whether to ask before a very large file
//! or a nearly full drive, and what was sent to the phones (waiting for the phone, sending,
//! delivered, saved on the phone), with Send again, a file or a link to send. Tasks → Send to
//! phone... opens it too.

use super::*;

use crate::app::{PHONE_ASK as ASK, PHONE_PER_PHONE as PER_PHONE};

impl OptionsDialog {
    /// With Remote → Files and reach... open (`/show options:phones`, Tasks → Send to phone...).
    pub fn with_phones(mut self) -> Self {
        self.page = REMOTE_PAGE;
        self.sub = Some(Sub::Phones);
        self
    }

    /// The Files and reach window. False when it closes.
    pub(super) fn phones_window(&mut self, ctx: &egui::Context) -> bool {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let remote = self.remote.clone();
        // A folder picked (for every phone, or one phone's own).
        if let Some(dir) = winui::picked(ctx, "opt-phone-files") {
            let dir = dir.to_string_lossy().into_owned();
            match self.phone_folder_for.take() {
                Some(device) => {
                    self.s.phone_folders.insert(device, dir.clone());
                }
                None => self.s.phone_files = dir.clone(),
            }
            self.phone_folder_problem =
                crate::app::phone_folder_writable(std::path::Path::new(&dir))
                    .err()
                    .map(|e| (dir, e));
        }
        if let Some(file) = winui::picked(ctx, "opt-phone-send")
            && let (Some(r), Some(d)) = (&remote, self.phone_send_to.clone())
            && let Err(e) = r.offer_to(&file, &d)
        {
            self.phone_folder_problem = Some((file.to_string_lossy().into_owned(), e));
        }
        let out = window(
            ctx,
            "opt-phones",
            // i18n: window title: Options → Remote → Files and reach... (phones reaching this computer from anywhere, files sent both ways)
            "Files and reach",
            [440.0, 452.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 14.0),
                    &mut self.s.remote_anywhere,
                    // i18n: Options → Remote → Files and reach: check box (on by default): paired phones reach DDM from any network
                    "Reach this computer from anywhere",
                    true,
                );
                winui::paragraph(
                    &p,
                    o.x + 32.0,
                    o.y + 34.0,
                    // i18n: Options → Remote → Files and reach: what reach from anywhere does, and what the relays see
                    crate::i18n::t(
                        "Paired phones reach DDM on any network. They connect directly when they can, else through a relay, which only passes encrypted data along.",
                    ),
                    LIGHT_DISABLED(),
                    o.x + 426.0,
                    13.0,
                );
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 84.0,
                    // i18n: Options → Remote → Files and reach: label before where files sent from phones are saved
                    crate::i18n::t("Files from phones go to:"),
                    LIGHT_TEXT(),
                );
                let folder = self.s.phone_files.trim().to_owned();
                let labels = [
                    // i18n: Options → Remote → Files and reach → Files from phones go to: the default, the download folder sorted into category folders as a download is
                    crate::i18n::t("The download folder, by category").to_owned(),
                    // i18n: Options → Remote → Files and reach → Files from phones go to: DDM asks where to save each file when it came
                    crate::i18n::t("Ask each time").to_owned(),
                    // i18n: Options → Remote → Files and reach → Files from phones go to: the download folder, in a folder named after each phone
                    crate::i18n::t("The download folder, a folder per phone").to_owned(),
                    if folder.is_empty() || folder == ASK || folder == PER_PHONE {
                        // i18n: Options → Remote → Files and reach → Files from phones go to: one folder (chosen with Browse...)
                        crate::i18n::t("One folder...").to_owned()
                    } else {
                        folder.clone()
                    },
                ];
                let at = match folder.as_str() {
                    "" => 0,
                    ASK => 1,
                    PER_PHONE => 2,
                    _ => 3,
                };
                let shown: Vec<&str> = labels.iter().map(String::as_str).collect();
                if let Some(i) = winui::combo_light(
                    ui,
                    r(o, 14.0, 92.0, 320.0, 21.0),
                    &shown,
                    at,
                    true,
                    "opt-phone-files-at",
                ) {
                    match i {
                        0 => self.s.phone_files.clear(),
                        1 => self.s.phone_files = ASK.into(),
                        2 => self.s.phone_files = PER_PHONE.into(),
                        _ if at != 3 => self.pick_phone_folder(ui.ctx(), None),
                        _ => {}
                    }
                }
                // i18n: Options → Remote → Files and reach: button: choose a folder with the system's folder picker
                if winui::button_light(
                    ui,
                    r(o, 342.0, 92.0, 84.0, 21.0),
                    "Browse...",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    self.pick_phone_folder(ui.ctx(), None);
                }
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 120.0),
                    &mut self.s.phone_ask_big,
                    // i18n: Options → Remote → Files and reach: check box (on by default): DDM asks before taking a very large file from a phone, or one that would nearly fill the drive
                    "Ask before a file over 4 GB or one that nearly fills the drive",
                    true,
                );
                if let Some((f, e)) = &self.phone_folder_problem {
                    let line = crate::i18n::fmt(
                        // i18n: Options → Remote → Files and reach: a folder chosen can't take files (missing, read-only, no room); {folder} = it, {error} = why
                        crate::i18n::t(
                            "{folder} can't take files ({error}): choose another, or the download folder.",
                        ),
                        &[("folder", &crate::i18n::ltr(f)), ("error", e)],
                    );
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 154.0,
                        &line,
                        crate::theme::colors().error_strong,
                        o.x + 426.0,
                        13.0,
                    );
                }
                // Each phone: its own folder, or the one above.
                let devices = remote.as_ref().map(|r| r.devices()).unwrap_or_default();
                for (k, d) in devices.iter().take(4).enumerate() {
                    let y = 172.0 + 26.0 * k as f32;
                    let own = self
                        .s
                        .phone_folders
                        .get(&d.id)
                        .filter(|f| !f.is_empty())
                        .cloned();
                    let line = match &own {
                        Some(f) => format!(
                            "{} \u{2014} {}",
                            crate::i18n::isolate(&d.name),
                            crate::i18n::ltr(f)
                        ),
                        None => crate::i18n::fmt(
                            // i18n: Options → Remote → Files and reach: a phone whose files go where the choice above says; {device} = its name
                            crate::i18n::t("{device}: as above"),
                            &[("device", &crate::i18n::isolate(&d.name))],
                        ),
                    };
                    let (rect, cut) = winui::label_into(
                        &p,
                        o.x + 14.0,
                        o.y + y + 14.0,
                        &line,
                        LIGHT_TEXT(),
                        o.x + 240.0,
                        o.x + 14.0,
                    );
                    if cut {
                        winui::full_on_hover(ui, rect, ("opt-phone-dev", k), &line);
                    }
                    // i18n: Options → Remote → Files and reach: button: choose this phone's own folder for its files
                    if winui::button_light(
                        ui,
                        r(o, 248.0, y, 84.0, 21.0),
                        "Folder...",
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        self.pick_phone_folder(ui.ctx(), Some(d.id.clone()));
                    }
                    if own.is_some()
                        && winui::button_light(
                            ui,
                            r(o, 340.0, y, 86.0, 21.0),
                            // i18n: Options → Remote → Files and reach: button: this phone's files go where the choice above says
                            "As above",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                    {
                        self.s.phone_folders.remove(&d.id);
                    }
                }
                // What was sent, and how it is going.
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 290.0,
                    // i18n: Options → Remote → Files and reach: label above what was sent to the phones
                    crate::i18n::t("Sent to phones:"),
                    LIGHT_TEXT(),
                );
                let sends = remote.as_ref().map(|r| r.sends()).unwrap_or_default();
                if sends.is_empty() {
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 306.0,
                        crate::i18n::t(
                            // i18n: Options → Remote → Files and reach: nothing was sent to a phone (how to: a download's right-click, Send to)
                            "Nothing yet: right-click a download, Send to, or send a file here.",
                        ),
                        LIGHT_DISABLED(),
                        o.x + 426.0,
                        13.0,
                    );
                }
                for (k, s) in sends.iter().take(4).enumerate() {
                    let y = 298.0 + 24.0 * k as f32;
                    let who = devices
                        .iter()
                        .find(|d| d.id == s.device)
                        .map(|d| d.name.clone())
                        .unwrap_or_default();
                    let state = crate::phones::send_stage(&s.going, &who);
                    let line = format!(
                        "{} \u{2192} {}: {state}",
                        crate::i18n::isolate(&s.name),
                        crate::i18n::isolate(&who)
                    );
                    let (rect, cut) = winui::label_into(
                        &p,
                        o.x + 14.0,
                        o.y + y + 14.0,
                        &line,
                        LIGHT_TEXT(),
                        o.x + 330.0,
                        o.x + 14.0,
                    );
                    if cut {
                        winui::full_on_hover(ui, rect, ("opt-phone-sent", k), &line);
                    }
                    // How far it went, under its line: the bar glides to each new step.
                    if let mdm_remote::sent::Going::Sending(done, size) = s.going {
                        let f = crate::loading::glide(
                            ui,
                            egui::Id::unique(("opt-phone-send", &s.id)),
                            done as f32 / size.max(1) as f32,
                        );
                        winui::progress_bar(
                            &p,
                            Rect::from_min_size(o + vec2(14.0, y + 18.0), vec2(316.0, 2.0)),
                            Some(f),
                            0.0,
                        );
                    }
                    if let Some(rc) = &remote
                        && s.going != mdm_remote::sent::Going::Received
                        && winui::button_light(
                            ui,
                            r(o, 340.0, y, 86.0, 21.0),
                            // i18n: Options → Remote → Files and reach: button: send this again (it failed on the phone)
                            "Send again",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                    {
                        rc.send_again(&s.id);
                    }
                }
                // Send a file to a phone.
                if let Some(first) = devices.first() {
                    let to = self
                        .phone_send_to
                        .clone()
                        .filter(|d| devices.iter().any(|x| x.id == *d))
                        .unwrap_or(first.id.clone());
                    self.phone_send_to = Some(to.clone());
                    let names: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
                    let shown: Vec<&str> = names.iter().map(String::as_str).collect();
                    let at = devices.iter().position(|d| d.id == to).unwrap_or(0);
                    if let Some(i) = winui::combo_light(
                        ui,
                        r(o, 14.0, 394.0, 200.0, 21.0),
                        &shown,
                        at,
                        true,
                        "opt-phone-to",
                    ) {
                        self.phone_send_to = Some(devices[i].id.clone());
                    }
                    // i18n: Options → Remote → Files and reach: button: choose a file to send to the phone chosen beside it
                    if winui::button_light(
                        ui,
                        r(o, 222.0, 394.0, 110.0, 21.0),
                        "Send a file...",
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        winui::start_pick(ctx, "opt-phone-send", || {
                            rfd::FileDialog::new().pick_file()
                        });
                    }
                }
                let close = winui::button_light(
                    ui,
                    r(o, 354.0, 422.0, 73.0, 21.0),
                    "Close",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::<()>::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }

    /// The system's folder picker, for every phone's files or one phone's (`device`).
    fn pick_phone_folder(&mut self, ctx: &egui::Context, device: Option<String>) {
        self.phone_folder_for = device;
        winui::start_pick(ctx, "opt-phone-files", || {
            rfd::FileDialog::new().pick_folder()
        });
    }
}
