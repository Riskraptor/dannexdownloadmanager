//! Safari (macOS): its extension is in the app already (tools/safari), and these are the steps
//! that turn it on while Apple hasn't notarized DDM.

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

use super::{BANNER, W};

/// The macOS the extension in the app is made for (tools/installer/build-macos.sh): an older one's
/// Safari never lists it.
const LEAST_MACOS: u32 = 14;

/// Whether the system `os` ("macOS 13.7.1", `unix::os_version`) can have the extension; one that
/// doesn't say its version is taken for a newer one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn takes_the_extension(os: &str) -> bool {
    os.strip_prefix("macOS ")
        .and_then(|v| v.split('.').next())
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_none_or(|v| v >= LEAST_MACOS)
}

/// Is Safari on this computer (macOS), with the extension in the app made for it? Asks the
/// system once: off the window's thread.
pub(super) fn safari_here() -> bool {
    #[cfg(target_os = "macos")]
    {
        static NEW_ENOUGH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !NEW_ENOUGH.get_or_init(|| takes_the_extension(&crate::unix::os_version())) {
            return false;
        }
    }
    cfg!(target_os = "macos")
        && [
            "/Applications/Safari.app",
            "/System/Cryptexes/App/System/Applications/Safari.app",
        ]
        .iter()
        .any(|p| std::path::Path::new(p).exists())
}

/// The steps that turn Safari's extension on. It is in the app, but an app Apple has not
/// notarized (a build of our own, the experimental downloads) has Safari list its extension only
/// while it allows unsigned ones, which it forgets each time it quits.
pub struct SafariSteps;

impl SafariSteps {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        // The banner and the steps are taller than planned in a language that wraps them.
        let extra = crate::dialogs::grow_extra(ctx, "safari-banner")
            + crate::dialogs::grow_extra(ctx, "safari-steps");
        let h = BANNER + 18.0 + STEPS.len() as f32 * STEP + 10.0 + NOTE + 54.0;
        window(
            ctx,
            "safari-steps",
            // i18n: title of the window that shows how to turn on the Safari extension
            "Add the extension to Safari",
            [W, h + extra],
            false,
            winui::BG(),
            |ui, o| {
                let h = h + extra;
                let p = ui.painter().clone();
                let banner_extra = winui::banner(
                    ui,
                    &p,
                    o,
                    W,
                    "safari-banner",
                    // i18n: the headline of the window that shows how to turn on the Safari extension
                    crate::i18n::t("Turn on the extension in Safari"),
                    crate::i18n::t(
                        "The extension is already in this app. Apple hasn't notarized this build, so Safari needs these steps to allow it.",
                    ),
                );
                let o = o + egui::vec2(0.0, banner_extra);
                let (ink, muted) = (winui::TEXT(), winui::MUTED());
                let mut y = BANNER + 18.0;
                let mut lines_extra = 0.0;
                for (k, step) in STEPS.iter().enumerate() {
                    winui::text(
                        &p,
                        o.x + 22.0,
                        o.y + y + 12.0,
                        &format!("{}.", k + 1),
                        muted,
                    );
                    let lines = winui::paragraph(
                        &p,
                        o.x + 48.0,
                        o.y + y + 12.0,
                        crate::i18n::t(step),
                        ink,
                        o.x + W - 18.0,
                        14.0,
                    );
                    let more = 14.0 * (lines.max(1) as f32 - 1.0);
                    y += STEP + more;
                    lines_extra += more;
                }
                // Safari forgets the unsigned setting when it quits.
                let note = winui::paragraph(
                    &p,
                    o.x + 22.0,
                    o.y + y + 14.0,
                    crate::i18n::t(
                        "Safari turns \"Allow unsigned extensions\" off each time it quits: do steps 1 to 6 again after restarting it.",
                    ),
                    muted,
                    o.x + W - 18.0,
                    14.0,
                );
                // NOTE plans two lines for it; a language that wraps it more grows the window.
                lines_extra += 14.0 * (note.max(2) as f32 - 2.0);
                crate::dialogs::grow_px(ui.ctx(), "safari-steps", lines_extra);
                // `o` moved down with the banner, which `h` already counts: the bottom row is
                // placed from the window's own top.
                winui::etched_h(&p, o.x + 16.0, o.y + h - 46.0 - banner_extra, W - 32.0);
                let placed = winui::buttons_to_right(&p, W - 18.0, 8.0, &[("Close", 90.0)], 200.0);
                let close = winui::button(
                    ui,
                    r(o, placed[0].0, h - 36.0 - banner_extra, placed[0].1, 25.0),
                    "Close",
                    ButtonKind::Default,
                    false,
                    None,
                );
                if close.clicked() || winui::enter_pressed(ui) || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A step's height when it fits one line, and the note's under them.
const STEP: f32 = 24.0;
const NOTE: f32 = 34.0;

/// The steps, in Safari's own words for its tabs and switches.
const STEPS: [&str; 8] = [
    // i18n: step 1 of turning on the Safari extension
    "Open Safari.",
    // i18n: step 2 of turning on the Safari extension; Cmd is the Command key
    "Open Safari's settings (Cmd+,).",
    // i18n: step 3 of turning on the Safari extension; the quoted tab name is what Safari's settings show in this language: use Apple's own word for it, or keep the English name when unsure
    "Switch to the \"Advanced\" tab (the cogwheels).",
    // i18n: step 4 of turning on the Safari extension; the quoted switch name is what Safari's settings show in this language: use Apple's own words for it, or keep the English name when unsure
    "Turn on \"Show features for web developers\".",
    // i18n: step 5 of turning on the Safari extension; the quoted tab name is what Safari's settings show in this language: use Apple's own word for it, or keep the English name when unsure
    "Switch to the \"Developer\" tab (the screwdriver and spanner).",
    // i18n: step 6 of turning on the Safari extension; the quoted switch name is what Safari's settings show in this language: use Apple's own words for it, or keep the English name when unsure
    "Turn on \"Allow unsigned extensions\".",
    // i18n: step 7 of turning on the Safari extension; the quoted tab name is what Safari's settings show in this language: use Apple's own word for it, or keep the English name when unsure
    "Switch to the \"Extensions\" tab (the puzzle piece).",
    // i18n: step 8 of turning on the Safari extension
    "Turn on \"Dannex Download Manager\" and allow it on all websites.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::SAFARI;

    /// Safari's steps: a sentence each, all there, and Safari is named as the native host and
    /// Options name it (the row reads its status by that name).
    #[test]
    fn safari_steps_are_complete() {
        assert_eq!(STEPS.len(), 8);
        assert!(STEPS.iter().all(|s| s.ends_with('.')));
        assert_eq!(SAFARI, "Apple Safari");
        assert_eq!(mdm_ipc::browsers::reported_name(SAFARI), SAFARI);
        assert!(
            mdm_ipc::capture::browser_of(
                "Mozilla/5.0 (Macintosh) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15"
            ) == SAFARI
        );
    }

    #[test]
    fn an_older_macos_is_not_offered_safaris() {
        for (os, takes) in [
            ("macOS 13.7.1", false),
            ("macOS 11.0", false),
            ("macOS 14.0", true),
            ("macOS 26", true),
            ("macOS", true),
        ] {
            assert_eq!(takes_the_extension(os), takes, "{os}");
        }
        let script = include_str!("../../../../tools/installer/build-macos.sh");
        assert!(script.contains(&format!("-apple-macos{LEAST_MACOS}.0\"")));
    }
}
