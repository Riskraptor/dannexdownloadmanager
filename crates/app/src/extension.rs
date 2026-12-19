//! The browser extension and this computer's browsers: where it is added and how it does there.
//!
//! - The offer ([`Extension`]): at each start, until a browser's extension has reached the app
//!   (the native host notes it: mdm_ipc::extension::seen), a window lists the browsers
//!   installed and opens the extension's page in the one picked (addons.mozilla.org for Firefox
//!   and its family, the Chrome Web Store for Chrome, Edge, Brave, Opera and Vivaldi), with the
//!   tutorial that adds it by hand as the fallback. "Don't ask again" stops the offer; `/show
//!   extension` brings it back. A browser installed later is offered it once ([`found`]).
//! - Options → General → Test browser integration ([`TestWindow`]): the same rows, under the
//!   checks of what a browser needs to reach DDM at all.
//! - Chrome and Edge ask by themselves too: registering the host names the store's extension to
//!   them, as their makers document it (crates/nmhost), unless the switch there has it off.
//!
//! What is said of a browser is what its own files, the last connections and the open lines say
//! ([`status`]), read off the window's thread ([`found`]). Safari (macOS) has its extension in
//! the app already (tools/safari): its row says "How to Add", which opens the steps that turn on
//! an extension Apple hasn't notarized ([`safari`]).

mod found;
mod list;
mod safari;
mod setup;
mod status;
mod test_window;
mod words;

use egui::{Pos2, Ui};

pub use self::found::{look_at_start, looked_at_start};
#[cfg(unix)]
pub use self::setup::Offers;
pub use self::setup::{Registration, offer};
pub use self::test_window::{Asked, TestWindow};

use self::found::Watch;
use self::safari::SafariSteps;
use self::setup::set_up;
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

const W: f32 = 580.0;
const BANNER: f32 = 84.0;
const ROWS: &str = "extension-rows";
/// Safari's row (macOS), as Options and the native host name it.
const SAFARI: &str = "Apple Safari";

/// Whether to offer the extension at this start: browser integration on and registered (not a
/// portable copy, nor one in a passing folder, which register nothing), no browser's extension
/// seen yet, not refused.
pub fn worth_asking(settings: &crate::settings::Settings) -> bool {
    may_ask(settings) && !mdm_ipc::extension::seen()
}

/// Whether the extension may be offered at a start at all.
pub fn may_ask(settings: &crate::settings::Settings) -> bool {
    !settings.extension_never_ask
        && settings.advanced_integration
        && mdm_ipc::portable_dir().is_none()
        && mdm_ipc::place::passing().is_none()
}

pub struct Extension {
    /// The browsers, looked at again each second while the window is open.
    watch: Option<Watch>,
    /// The browsers can find the app (the native host is registered), as far as is known.
    registered: bool,
    /// The steps that add Safari's extension, while that window is open.
    steps: Option<SafariSteps>,
}

impl Extension {
    pub fn new() -> Self {
        Extension {
            watch: None,
            registered: true,
            steps: None,
        }
    }

    /// The Safari steps, open at once (`/show safari-steps`: screenshots).
    pub fn open_safari_steps(&mut self) {
        self.steps = Some(SafariSteps);
    }

    /// Open until closed; Done when "Don't ask again" was pressed.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let watch = self.watch.get_or_insert_with(|| Watch::start(ctx));
        let rows = watch.rows();
        self.registered = watch
            .stands()
            .is_none_or(|s| s.registration == Registration::Ready);
        let h = BANNER + 8.0 + list::PLANNED + list::extra(ctx, ROWS) + 100.0;
        // A long translation's subline makes the banner taller (winui::banner).
        let extra = crate::dialogs::grow_extra(ctx, "extension-banner");
        let mut answer = None;
        let mut open_steps = false;
        let outcome = window(
            ctx,
            "extension",
            // i18n: title of the window that offers the browser extension
            "Add Dannex Download Manager to your browser",
            [W, h + extra],
            false,
            winui::BG(),
            |ui, o| {
                self.body(ui, o, h, rows.as_deref(), &mut answer, &mut open_steps);
                match answer.take() {
                    Some(true) => Outcome::Done(()),
                    Some(false) => Outcome::Closed,
                    // Escape closes the steps first, when they are open.
                    None if self.steps.is_none() && winui::escape_pressed(ui) => Outcome::Closed,
                    None => Outcome::Open,
                }
            },
        );
        if open_steps && self.steps.is_none() {
            self.steps = Some(SafariSteps);
        }
        if let Some(steps) = &mut self.steps
            && !matches!(steps.show(ctx), Outcome::Open)
        {
            self.steps = None;
        }
        outcome
    }

    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        h: f32,
        rows: Option<&[status::Row]>,
        answer: &mut Option<bool>,
        open_steps: &mut bool,
    ) {
        let p = ui.painter().clone();
        let muted = winui::MUTED();
        // The banner: the logo, what the extension does, in one line, and how.
        let extra = winui::banner(
            ui,
            &p,
            o,
            W,
            "extension-banner",
            // i18n: the headline of the window that offers the browser extension
            crate::i18n::t("Catch downloads from your browser"),
            crate::i18n::t(
                "Add the free extension: files you download in your browser come here, and videos get a Download button.",
            ),
        );
        // Everything below it moves down with a taller banner.
        let o = o + egui::vec2(0.0, extra);
        let at = o + egui::vec2(18.0, BANNER + 8.0);
        if let Some(row) = list::rows(ui, ROWS, rows, at, o.x + W - 18.0, winui::BG()) {
            *open_steps = list::act(row);
        }
        // Not known yet (the first look): nothing is said, and nothing to refuse.
        let connected = rows.is_none_or(|r| r.iter().any(status::Row::has_it));

        // Where it stands, then the answer. Not set up at all (the setup's box unticked): no
        // extension could reach the app, so that comes first, with the fix.
        let y = h - 80.0;
        if let Some(passing) = mdm_ipc::place::passing() {
            // Set it up would point the browsers at a folder about to go.
            winui::paragraph(
                &p,
                o.x + 18.0,
                o.y + y,
                setup::move_first(passing),
                winui::ERROR(),
                o.x + W - 18.0,
                14.0,
            );
        } else if !self.registered {
            // As wide as its label in this language (#192); the paragraph ends 10 px before it.
            let (fix_x, fix_w) =
                winui::buttons_to_right(&p, W - 18.0, 8.0, &[("Set it up", 110.0)], 180.0)[0];
            winui::paragraph(
                &p,
                o.x + 18.0,
                o.y + y,
                crate::i18n::t(
                    "Browser integration isn't set up on this computer, so no browser can reach Dannex Download Manager yet.",
                ),
                winui::ERROR(),
                o.x + fix_x - 10.0,
                14.0,
            );
            let fix = winui::button(
                ui,
                r(o, fix_x, y - 4.0, fix_w, 25.0),
                // i18n: button in the browser extension's window: register DDM's helper with the browsers
                "Set it up",
                ButtonKind::Accent,
                false,
                None,
            );
            if fix.clicked() {
                set_up();
            }
        } else if rows.is_some() {
            let (line, color) = if rows.is_some_and(|r| r.iter().any(status::Row::reached)) {
                (
                    crate::i18n::t("Extension added: downloads from your browser now come here."),
                    winui::SUCCESS(),
                )
            } else if connected {
                (
                    // i18n: the browser extension's window: the extension is in a browser, which hasn't run since
                    crate::i18n::t(
                        "Extension added. Open the browser once: from then on its downloads come here.",
                    ),
                    muted,
                )
            } else {
                (
                    crate::i18n::t(
                        "Once it is added, this window says so. Chrome and Edge may also ask by themselves at their next start.",
                    ),
                    muted,
                )
            };
            winui::paragraph(&p, o.x + 18.0, o.y + y, line, color, o.x + W - 18.0, 14.0);
        }
        winui::etched_h(&p, o.x + 16.0, o.y + h - 46.0, W - 32.0);
        self.buttons(ui, o, h - 36.0, connected, answer);
    }

    fn buttons(&self, ui: &mut Ui, o: Pos2, y: f32, connected: bool, answer: &mut Option<bool>) {
        let p = ui.painter().clone();
        // The fallback, when a store can't be used (a managed browser, a store turned off): the
        // tutorial, which adds it by hand.
        if mdm_ipc::extension::store_page().is_some()
            && winui::link(
                ui,
                &p,
                o.x + 18.0,
                o.y + y + 17.0,
                // i18n: link in the browser extension's window: the tutorial that adds it without the browser's store
                "Install it by hand",
                "by-hand",
            )
        {
            crate::help::open_page(mdm_ipc::extension::GUIDE_DOC);
        }
        // As wide as their labels in this language (#192), Don't ask again only while no
        // browser has the extension.
        let row: Vec<(&str, f32)> = if connected {
            vec![("Close", 90.0)]
        } else {
            vec![("Don't ask again", 130.0), ("Close", 90.0)]
        };
        let placed = winui::buttons_to_right(&p, W - 18.0, 8.0, &row, 200.0);
        let close_at = placed[placed.len() - 1];
        let close = winui::button(
            ui,
            r(o, close_at.0, y, close_at.1, 25.0),
            "Close",
            ButtonKind::Default,
            false,
            None,
        );
        if close.clicked() || winui::enter_pressed(ui) {
            *answer = Some(false);
        }
        if !connected {
            // i18n: button in the browser extension's window: stop offering it at each start
            let never = winui::button(
                ui,
                r(o, placed[0].0, y, placed[0].1, 25.0),
                "Don't ask again",
                ButtonKind::Normal,
                false,
                None,
            );
            if never.clicked() {
                *answer = Some(true);
            }
        }
    }
}
