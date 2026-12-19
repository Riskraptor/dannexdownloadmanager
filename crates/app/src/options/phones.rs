//! Options → Remote → Files and reach...: reach this computer from anywhere (crates/reach) and the
//! relay server it falls back on (iroh's public ones, or the user's own), where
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
        if let Some((dir, problem)) =
            winui::picked_for::<(std::path::PathBuf, Option<String>)>(ctx, "opt-phone-files")
        {
            let dir = dir.to_string_lossy().into_owned();
            match self.phone_folder_for.take() {
                Some(device) => {
                    self.s.phone_folders.insert(device, dir.clone());
                }
                None => self.s.phone_files = dir.clone(),
            }
            self.phone_folder_problem = problem.map(|e| (dir, e));
        }
        if let Some(problem) = winui::picked_for::<(String, String)>(ctx, "opt-phone-send") {
            self.phone_folder_problem = Some(problem);
        }
        let out = window(
            ctx,
            "opt-phones",
            // i18n: window title: Options → Remote → Files and reach... (phones reaching this computer from anywhere, files sent both ways)
            "Files and reach",
            [440.0, 482.0],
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
                // With a network adapter chosen it stays off (crate::remote::reach): said here,
                // in the text's own colour, where it would be turned on.
                let held = self.s.remote_anywhere && !self.s.net_adapter.trim().is_empty();
                let (says, color) = if held {
                    (
                        // i18n: Options → Remote → Files and reach, under "Reach this computer from anywhere": it is off while a network adapter is chosen in Options → Proxy / Socks ("Any" is that list's first choice)
                        crate::i18n::t(
                            "Off while a network adapter is chosen under Proxy / Socks: this can't be held to it. Paired phones still reach DDM on the local network.",
                        ),
                        LIGHT_TEXT(),
                    )
                } else {
                    (
                        // i18n: Options → Remote → Files and reach: what reach from anywhere does, and what the relays see
                        crate::i18n::t(
                            "Paired phones reach DDM on any network. They connect directly when they can, else through a relay, which only passes encrypted data along.",
                        ),
                        LIGHT_DISABLED(),
                    )
                };
                let lines =
                    winui::paragraph(&p, o.x + 32.0, o.y + 34.0, says, color, o.x + 426.0, 13.0);
                // Below it, a line lower for each line past two (a longer translation).
                let ob = o + vec2(0.0, 13.0 * lines.saturating_sub(2) as f32);
                self.relay_row(ui, ob);
                text(
                    &p,
                    ob.x + 14.0,
                    ob.y + 114.0,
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
                    r(ob, 14.0, 122.0, 320.0, 21.0),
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
                    r(ob, 342.0, 122.0, 84.0, 21.0),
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
                    ob + vec2(14.0, 150.0),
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
                        ob.x + 14.0,
                        ob.y + 184.0,
                        &line,
                        crate::theme::colors().error_strong,
                        ob.x + 426.0,
                        13.0,
                    );
                }
                // Each phone: its own folder, or the one above.
                let devices = remote.as_ref().map(|r| r.devices()).unwrap_or_default();
                for (k, d) in devices.iter().take(4).enumerate() {
                    // 24 apart, as the sends below: four still clear Sent to phones a line lower.
                    let y = 202.0 + 24.0 * k as f32;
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
                        ob.x + 14.0,
                        ob.y + y + 14.0,
                        &line,
                        LIGHT_TEXT(),
                        ob.x + 240.0,
                        ob.x + 14.0,
                    );
                    if cut {
                        winui::full_on_hover(ui, rect, ("opt-phone-dev", k), &line);
                    }
                    // i18n: Options → Remote → Files and reach: button: choose this phone's own folder for its files
                    if winui::button_light(
                        ui,
                        r(ob, 248.0, y, 84.0, 21.0),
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
                            r(ob, 340.0, y, 86.0, 21.0),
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
                    o.y + 320.0,
                    // i18n: Options → Remote → Files and reach: label above what was sent to the phones
                    crate::i18n::t("Sent to phones:"),
                    LIGHT_TEXT(),
                );
                let sends = remote.as_ref().map(|r| r.sends()).unwrap_or_default();
                if sends.is_empty() {
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 336.0,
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
                    let y = 328.0 + 24.0 * k as f32;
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
                        r(o, 14.0, 424.0, 200.0, 21.0),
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
                        r(o, 222.0, 424.0, 110.0, 21.0),
                        "Send a file...",
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked()
                    {
                        let (remote, to) = (remote.clone(), self.phone_send_to.clone());
                        winui::start_pick_for(ctx, "opt-phone-send", move || {
                            let file = rfd::FileDialog::new().pick_file()?;
                            // Offered here: the file is looked at on this thread. Only why it
                            // wasn't is left to say.
                            let why = remote?.offer_to(&file, &to?).err()?;
                            Some((file.to_string_lossy().into_owned(), why))
                        });
                    }
                }
                let close = winui::button_light(
                    ui,
                    r(o, 354.0, 452.0, 73.0, 21.0),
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

    /// Files and reach → Relay server, under Reach this computer from anywhere: the relay a
    /// paired phone goes through when no direct path works (`remote_relay`,
    /// `crate::remote::own_relay`). Empty, iroh's public relays; OK applies a new one at once
    /// (`Remote::set_reach` starts reach from anywhere again with it).
    fn relay_row(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let anywhere = self.s.remote_anywhere;
        // i18n: Options → Remote → Files and reach: label before the box for the address of a relay server of the user's own (a relay passes the phone's encrypted data along when no direct path works)
        disabled_label(&p, o.x + 32.0, o.y + 81.0, "Relay server:", anywhere, false);
        let at = r(o, 140.0, 66.0, 286.0, 21.0);
        let typed = winui::edit_light(ui, at, &mut self.s.remote_relay, anywhere, false);
        let relay = self.s.remote_relay.trim();
        if relay.is_empty() && !typed.has_focus() {
            text(
                &p,
                o.x + 146.0,
                o.y + 81.0,
                // i18n: Options → Remote → Files and reach: grey hint in the empty Relay server box: the relays used while no address is typed; keep "iroh" (the library DDM connects with) as it is
                crate::i18n::t("iroh's public relays"),
                LIGHT_DISABLED(),
            );
        }
        let wrong = !relay.is_empty() && crate::remote::own_relay(relay).is_none();
        if anywhere && wrong {
            winui::error_frame(&p, at);
        }
        let tip = if wrong {
            // i18n: tooltip of Options → Remote → Files and reach → Relay server when what is typed isn't a web address; keep "https" and "iroh" (the library DDM connects with) as they are
            crate::i18n::t(
                "Not a relay's address: type its web address, starting with https. Until then, iroh's public relays are used.",
            )
        } else {
            // i18n: tooltip of Options → Remote → Files and reach → Relay server; keep "iroh-relay" (the relay server's program) and "iroh" (the library DDM connects with) as they are
            crate::i18n::t(
                "A relay server of your own (iroh-relay), by its web address. Empty, iroh's public relays are used. A relay only passes encrypted data along.",
            )
        };
        typed.on_hover_text(tip).on_disabled_hover_text(tip);
    }

    /// The system's folder picker, for every phone's files or one phone's (`device`).
    fn pick_phone_folder(&mut self, ctx: &egui::Context, device: Option<String>) {
        self.phone_folder_for = device;
        winui::start_pick_for(ctx, "opt-phone-files", || {
            let dir = rfd::FileDialog::new().pick_folder()?;
            // Tried here: its drive may sleep, or be a network's.
            let problem = crate::app::phone_folder_writable(&dir).err();
            Some((dir, problem))
        });
    }
}
