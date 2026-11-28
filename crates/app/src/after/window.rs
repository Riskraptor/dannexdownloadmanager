//! Convert to / Send to → Automatically...: for each category, what its downloads are
//! converted to and where they are sent once finished; and how (the original kept, cloud
//! folders moved into, the graphics card). It edits a copy of the rules: OK applies it.

use egui::Ui;
use mdm_tools::convert::Target;

use super::cloud::{Finder, Service};
use super::rules::{Dest, Rules, Then};
use crate::dialogs::{Outcome, window};
use crate::model::Category;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r, text};

const W: f32 = 540.0;
const ROW: f32 = 30.0;
const TOP: f32 = 64.0;

pub struct RulesWindow {
    rules: Rules,
    /// The categories shown (a torrent's files aren't converted one by one).
    categories: Vec<Category>,
}

/// A category's Send to choices: nothing, the phone, each cloud service found, its own folder
/// (when it has one), another folder.
enum Choice {
    Nothing,
    Dest(Dest),
    PickFolder,
}

impl RulesWindow {
    pub fn new(rules: &Rules) -> RulesWindow {
        RulesWindow {
            rules: rules.clone(),
            categories: Category::all()
                .into_iter()
                .filter(|c| *c != Category::Torrents && !c.deleted())
                .collect(),
        }
    }

    fn then(&mut self, c: Category) -> &mut Then {
        self.rules
            .categories
            .entry(c.key().into_owned())
            .or_default()
    }

    pub fn show(&mut self, ctx: &egui::Context, clouds: &Finder) -> Outcome<Rules> {
        let h = TOP + ROW * self.categories.len() as f32 + 128.0;
        let services: Vec<Service> = clouds.places().iter().map(|p| p.service).collect();
        let outcome = window(
            ctx,
            "after-rules",
            // i18n: title of the window choosing, per category, what happens to a download's file once it finishes (converted, sent to a phone or a cloud folder)
            "Convert and send",
            [W, h],
            false,
            LIGHT_BG(),
            |ui, o| self.body(ui, o, &services),
        );
        match outcome {
            Outcome::Done(()) => {
                let mut rules = self.rules.clone();
                rules.categories.retain(|_, t| !t.is_empty());
                Outcome::Done(rules)
            }
            Outcome::Closed => Outcome::Closed,
            Outcome::Open => Outcome::Open,
        }
    }

    fn body(&mut self, ui: &mut Ui, o: egui::Pos2, services: &[Service]) -> Outcome<()> {
        let p = ui.painter().clone();
        let ink = LIGHT_TEXT();
        text(
            &p,
            o.x + 12.0,
            o.y + 22.0,
            // i18n: Convert and send: the line above the categories
            crate::i18n::t("When a download of these categories finishes:"),
            ink,
        );
        // i18n: Convert and send: column heading (a download's category: Video, Music…)
        text(&p, o.x + 12.0, o.y + 50.0, crate::i18n::t("Category"), ink);
        // i18n: Convert and send: column heading: what the file is converted to
        text(
            &p,
            o.x + 168.0,
            o.y + 50.0,
            crate::i18n::t("Convert to"),
            ink,
        );
        // i18n: Convert and send: column heading: where the file is sent
        text(&p, o.x + 356.0, o.y + 50.0, crate::i18n::t("Send to"), ink);
        let targets: Vec<Option<Target>> = std::iter::once(None)
            .chain(Target::all().into_iter().map(Some))
            .collect();
        // i18n: Convert and send: the choice "nothing happens" in Convert to and Send to
        let nothing = crate::i18n::mark("Nothing");
        for (k, c) in self.categories.clone().into_iter().enumerate() {
            let y = TOP + ROW * k as f32;
            text(&p, o.x + 12.0, o.y + y + 15.0, &c.shown(), ink);
            // Convert to.
            let labels: Vec<&str> = targets
                .iter()
                .map(|t| t.map_or(nothing, super::target_label))
                .collect();
            let now = targets
                .iter()
                .position(|t| *t == self.then(c).convert)
                .unwrap_or(0);
            if let Some(i) = winui::combo_light(
                ui,
                r(o, 168.0, y, 176.0, 21.0),
                &labels,
                now,
                true,
                &format!("after-convert-{k}"),
            ) {
                self.then(c).convert = targets[i];
            }
            // Send to.
            let mut choices = vec![(nothing.to_owned(), Choice::Nothing)];
            // i18n: Send to: the phones paired with DDM (Options → Remote), whose page offers the file
            choices.push((
                crate::i18n::t("Phone").to_owned(),
                Choice::Dest(Dest::Phone),
            ));
            let current = self.then(c).send.clone();
            let mut listed: Vec<Service> = services.to_vec();
            if let Some(Dest::Cloud { service }) = &current
                && !listed.contains(service)
            {
                listed.push(*service);
            }
            for s in listed {
                choices.push((
                    crate::i18n::t(s.name()).to_owned(),
                    Choice::Dest(Dest::Cloud { service: s }),
                ));
            }
            if let Some(Dest::Folder { path }) = &current {
                choices.push((
                    crate::i18n::ltr(&path.display().to_string()),
                    Choice::Dest(current.clone().expect("a folder")),
                ));
            }
            // i18n: Send to: choose a folder on this computer (a shared folder, a USB drive…)
            choices.push((
                crate::i18n::t("Other folder...").to_owned(),
                Choice::PickFolder,
            ));
            let now = choices
                .iter()
                .position(|(_, ch)| match (ch, &current) {
                    (Choice::Nothing, None) => true,
                    (Choice::Dest(d), Some(cur)) => d == cur,
                    _ => false,
                })
                .unwrap_or(0);
            let shown: Vec<&str> = choices.iter().map(|(l, _)| l.as_str()).collect();
            let key = format!("after-send-{k}");
            if let Some(i) =
                winui::combo_light(ui, r(o, 356.0, y, 172.0, 21.0), &shown, now, true, &key)
            {
                match &choices[i].1 {
                    Choice::Nothing => self.then(c).send = None,
                    Choice::Dest(d) => self.then(c).send = Some(d.clone()),
                    Choice::PickFolder => {
                        // i18n: title of the folder picker
                        let title = crate::i18n::t("Select a folder").to_owned();
                        winui::start_pick(ui.ctx(), &key, move || {
                            rfd::FileDialog::new().set_title(title).pick_folder()
                        });
                    }
                }
            }
            if let Some(dir) = winui::picked(ui.ctx(), &key) {
                self.then(c).send = Some(Dest::Folder { path: dir });
            }
        }
        let y = TOP + ROW * self.categories.len() as f32 + 6.0;
        winui::etched_h(&p, o.x + 12.0, o.y + y, W - 24.0);
        winui::checkbox_light(
            ui,
            o + egui::vec2(12.0, y + 12.0),
            &mut self.rules.keep_original,
            KEEP_ORIGINAL,
            true,
        );
        winui::checkbox_light(
            ui,
            o + egui::vec2(12.0, y + 36.0),
            &mut self.rules.cloud_move,
            CLOUD_MOVE,
            true,
        );
        winui::checkbox_light(
            ui,
            o + egui::vec2(12.0, y + 60.0),
            &mut self.rules.hardware,
            // i18n: Convert and send: checkbox; video is converted by the graphics card (NVIDIA, Intel, AMD, Apple) when it can, else by the processor
            "Use the graphics card for video (faster)",
            true,
        );
        let by = y + 90.0;
        let ok = winui::button_light(
            ui,
            r(o, W - 170.0, by, 75.0, 23.0),
            "OK",
            ButtonKind::Default,
            false,
        )
        .clicked();
        let cancel = winui::button_light(
            ui,
            r(o, W - 87.0, by, 75.0, 23.0),
            "Cancel",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if ok {
            Outcome::Done(())
        } else {
            Outcome::Open
        }
    }
}

// i18n: checkbox (Convert to menu, Convert and send window): after converting, the original file stays beside the new one (unticked: it goes to the Recycle Bin)
pub const KEEP_ORIGINAL: &str = crate::i18n::mark("Keep the original");
// i18n: checkbox (Send to menu, Convert and send window): a file sent to OneDrive, Google Drive, Dropbox or iCloud Drive is moved there, not copied
pub const CLOUD_MOVE: &str = crate::i18n::mark("Move to cloud folders instead of copying");
