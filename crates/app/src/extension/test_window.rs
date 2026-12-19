//! Options → General → Test browser integration: whether the browsers can reach DDM at all, then
//! each browser here with its copy of the extension, and what to do next in each.

use egui::{Pos2, Ui};

use super::found::Watch;
use super::safari::SafariSteps;
use super::setup::{Registration, Stands, set_up};
use super::{list, setup};
use crate::dialogs::{Outcome, window};
use crate::settings::Settings;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r};

const W: f32 = 580.0;
const ROWS: &str = "opt-test-rows";
const NOTE: &str = "opt-test-note";

/// One line of the window's top: what was checked, whether it holds, and the help page's section
/// when it doesn't.
struct Check {
    /// None: not known yet.
    ok: Option<bool>,
    text: String,
    why: Option<&'static str>,
}

/// The checks in the order a connection needs them, with what is known of the browsers so far
/// (`stands`); the first failing one is what to fix.
fn checks(settings: &Settings, stands: Option<&Stands>) -> Vec<Check> {
    let check = |ok: bool, text: &str, why: &'static str| Check {
        ok: Some(ok),
        text: crate::i18n::t(text).to_owned(),
        why: (!ok).then_some(why),
    };
    let mut out = vec![
        check(
            settings.advanced_integration,
            // i18n: a check of Test browser integration: Options → General → Take downloads from web browsers is ticked
            "DDM takes downloads from web browsers",
            "options",
        ),
        check(
            mdm_ipc::portable_dir().is_none(),
            // i18n: a check of Test browser integration: a portable copy can't be connected
            "This is the installed copy, not a portable one",
            "not-installed",
        ),
    ];
    // Nothing to set up yet: the browsers would be pointed at a folder about to go.
    if let Some(passing) = mdm_ipc::place::passing() {
        out.push(Check {
            ok: Some(false),
            text: setup::move_first(passing).to_owned(),
            why: Some("not-installed"),
        });
        return out;
    }
    // i18n: a check of Test browser integration: the browsers find DDM's helper program
    let find = crate::i18n::mark("The browsers can find Dannex Download Manager");
    let Some(stands) = stands else {
        out.push(Check {
            ok: None,
            text: crate::i18n::t(find).to_owned(),
            why: None,
        });
        return out;
    };
    let registration = &stands.registration;
    out.push(match registration {
        Registration::Ready | Registration::Missing => {
            check(*registration == Registration::Ready, find, "not-installed")
        }
        Registration::NoBrowser => check(
            false,
            // i18n: a check of Test browser integration (Linux, macOS): DDM found no browser it can connect to (one installed as a Flatpak isn't found)
            "No browser DDM can connect to was found",
            "not-installed",
        ),
        Registration::HelperMissing(path) => {
            tracing::warn!("browser integration: {} is missing", path.display());
            check(
                false,
                // i18n: a check of Test browser integration: the browsers are set up, but the small helper program they start (dannexdownloadmanager-nmhost) is gone
                "The helper program the browsers start is missing",
                "not-installed",
            )
        }
    });
    if *registration != Registration::Ready
        && let Some(error) = &stands.error
    {
        out.push(Check {
            ok: Some(false),
            text: crate::i18n::fmt(
                // i18n: a check of Test browser integration: setting it up failed; {error} is the system's own message, in English
                crate::i18n::t("Setting it up failed: {error}"),
                &[("error", error)],
            ),
            why: Some("not-installed"),
        });
    }
    out
}

pub struct TestWindow {
    checks: Vec<Check>,
    /// The browsers, looked at again each second while the window is open.
    watch: Option<Watch>,
    /// Where the integration stands with them; None until the first look is done.
    stands: Option<Stands>,
    steps: Option<SafariSteps>,
}

/// What the window's buttons ask of Options.
#[derive(Default)]
pub struct Asked {
    /// Add to your browser...: the window each start offers until its "Don't ask again".
    pub offer: bool,
}

impl TestWindow {
    pub fn new(settings: &Settings) -> TestWindow {
        TestWindow {
            checks: checks(settings, None),
            watch: None,
            stands: None,
            steps: None,
        }
    }

    /// Open until closed; its switch changes `settings` (Options' draft: applied with its OK).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        settings: &mut Settings,
        asked: &mut Asked,
    ) -> Outcome<()> {
        let watch = self.watch.get_or_insert_with(|| Watch::start(ctx));
        let rows = watch.rows();
        let stands = watch.stands();
        if stands != self.stands {
            self.checks = checks(settings, stands.as_ref());
            self.stands = stands;
        }
        let h = 22.0
            + self.checks.len() as f32 * 22.0
            + list::PLANNED
            + list::extra(ctx, ROWS)
            + self.offers_h(ctx)
            + 56.0;
        let mut safari = false;
        let out = window(
            ctx,
            "opt-test",
            // i18n: window title: Options → General → Test browser integration
            "Test browser integration",
            [W, h],
            false,
            LIGHT_BG(),
            |ui, o| {
                let y = self.draw_checks(ui, o);
                let p = ui.painter().clone();
                winui::etched_h(&p, o.x + 14.0, o.y + y, W - 28.0);
                let at = o + egui::vec2(14.0, y + 2.0);
                if let Some(row) =
                    list::rows(ui, ROWS, rows.as_deref(), at, o.x + W - 14.0, LIGHT_BG())
                {
                    safari = list::act(row);
                }
                self.draw_offers(ui, o, h - 50.0 - self.offers_h(ctx), settings);
                self.buttons(ui, o, h - 40.0, asked)
            },
        );
        if safari && self.steps.is_none() {
            self.steps = Some(SafariSteps);
        }
        if let Some(steps) = &mut self.steps
            && !matches!(steps.show(ctx), Outcome::Open)
        {
            self.steps = None;
        }
        out
    }

    fn draw_checks(&self, ui: &mut Ui, o: Pos2) -> f32 {
        let p = ui.painter().clone();
        for (k, c) in self.checks.iter().enumerate() {
            let y = o.y + 22.0 + k as f32 * 22.0;
            let (mark, color) = match c.ok {
                Some(true) => ("\u{2714}", winui::SUCCESS()),
                Some(false) => ("\u{2716}", winui::ERROR()),
                None => ("\u{2026}", winui::MUTED()),
            };
            winui::text_in_window(ui, &p, o.x + 14.0, y, mark, color);
            winui::text_in_window(ui, &p, o.x + 34.0, y, &c.text, LIGHT_TEXT());
        }
        14.0 + self.checks.len() as f32 * 22.0
    }

    /// Who the browsers' own offers are set up for; until it is known, what is usual here, so
    /// that the window opens as tall as it stays.
    fn offers(&self) -> setup::Offers {
        match &self.stands {
            Some(s) => s.offers,
            None if cfg!(target_os = "linux") || mdm_ipc::portable_dir().is_some() => {
                setup::Offers::None
            }
            None => setup::Offers::Mine,
        }
    }

    /// The height of the switch and its note (none where no browser takes such offers).
    fn offers_h(&self, ctx: &egui::Context) -> f32 {
        if self.offers() == setup::Offers::None {
            0.0
        } else {
            60.0 + crate::dialogs::grow_extra(ctx, NOTE)
        }
    }

    /// The switch for the browsers' own offers.
    fn draw_offers(&self, ui: &mut Ui, o: Pos2, y: f32, settings: &mut Settings) {
        let offers = self.offers();
        if offers == setup::Offers::None {
            return;
        }
        let everyone = offers == setup::Offers::Everyone;
        let mine = !everyone && self.stands.is_some();
        let p = ui.painter().clone();
        winui::etched_h(&p, o.x + 14.0, o.y + y, W - 28.0);
        let mut on = everyone || settings.extension_offers;
        winui::checkbox_light(
            ui,
            o + egui::vec2(16.0, y + 10.0),
            &mut on,
            // i18n: a check box in Test browser integration: Chrome and Edge offer DDM's extension by themselves at their next start (the person still has to accept it there)
            "Let Chrome and Edge offer the extension by themselves",
            mine,
        );
        if mine {
            settings.extension_offers = on;
        }
        let note = if everyone {
            // i18n: Test browser integration, under "Let Chrome and Edge offer the extension by themselves", which can't be changed here: DDM was installed for all users of this computer
            "Set up for everyone who uses this computer, when DDM was installed."
        } else {
            // i18n: Test browser integration, under "Let Chrome and Edge offer the extension by themselves"
            "The browser asks you first, at its next start. Turned off, a browser that added the extension from this offer takes it away again."
        };
        let lines = winui::paragraph(
            &p,
            o.x + 34.0,
            o.y + y + 36.0,
            crate::i18n::t(note),
            winui::MUTED(),
            o.x + W - 14.0,
            14.0,
        );
        crate::dialogs::grow_px(ui.ctx(), NOTE, 14.0 * (lines.max(1) as f32 - 1.0));
    }

    fn buttons(&self, ui: &mut Ui, o: Pos2, y: f32, asked: &mut Asked) -> Outcome<()> {
        let p = ui.painter().clone();
        let close_x = W - 14.0 - 73.0;
        let failing = self.checks.iter().find(|c| c.ok == Some(false));
        // i18n: button in Test browser integration: open the help page's section for the problem
        let fix = crate::i18n::mark("How to fix it");
        // i18n: button in Test browser integration: register DDM's helper with the browsers
        let set = crate::i18n::mark("Set it up");
        // i18n: button in Test browser integration: opens the window that adds DDM's extension to the browsers installed
        let add = crate::i18n::mark("Add to your browser...");
        let can_set_up = failing.is_some_and(|c| c.why == Some("not-installed"))
            && mdm_ipc::portable_dir().is_none()
            && mdm_ipc::place::passing().is_none();
        let row: Vec<(&str, f32, f32)> = match failing {
            Some(_) if can_set_up => vec![(fix, 14.0, 110.0), (set, 132.0, 110.0)],
            Some(_) => vec![(fix, 14.0, 110.0)],
            None => vec![(add, 14.0, 160.0)],
        };
        // As wide as their labels in this language (#192), short of Close.
        let placed = winui::button_row_from_left(&p, &row, 8.0, close_x - 8.0, 280.0);
        for ((label, ..), (x, w)) in row.iter().zip(placed) {
            let rc = r(o, x, y, w, 25.0);
            if !winui::button_light(ui, rc, label, ButtonKind::Normal, false).clicked() {
                continue;
            }
            if *label == set {
                set_up();
            } else if *label == add {
                asked.offer = true;
            } else if let Some(why) = failing.and_then(|c| c.why) {
                crate::help::open_page(&mdm_ipc::extension::help_doc(why));
            }
        }
        let close = winui::button_light(
            ui,
            r(o, close_x, y, 73.0, 25.0),
            "Close",
            ButtonKind::Default,
            false,
        );
        // Escape closes Safari's steps first, when they are open.
        let left = self.steps.is_none() && winui::escape_pressed(ui);
        if close.clicked() || winui::enter_pressed(ui) || left {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }
}
