//! The update window's pieces: its round marks, the row of steps, and a failed update's words.

use egui::{pos2, vec2};

use super::VERSION;
use crate::winui;

/// A round mark beside a line: done (a tick), a problem (!), or a step to come (empty).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Badge {
    Done,
    Problem,
    Now,
    Later,
}

/// Draw `mark` (a [`Badge`]) centred at English (`x`, `y`), radius `r`.
pub(super) fn badge(p: &egui::Painter, x: f32, y: f32, r: f32, mark: Badge, t: f64) {
    let c = pos2(winui::mx(x), y);
    let white = egui::Color32::WHITE;
    match mark {
        Badge::Done => {
            p.circle_filled(c, r, winui::SUCCESS());
            let s = egui::Stroke::new(1.6, white);
            p.line_segment([c + vec2(-r * 0.45, 0.0), c + vec2(-r * 0.1, r * 0.38)], s);
            p.line_segment(
                [c + vec2(-r * 0.1, r * 0.38), c + vec2(r * 0.5, -r * 0.4)],
                s,
            );
        }
        Badge::Problem => {
            p.circle_filled(c, r, winui::ERROR());
            let s = egui::Stroke::new(1.8, white);
            p.line_segment([c + vec2(0.0, -r * 0.5), c + vec2(0.0, r * 0.12)], s);
            p.circle_filled(c + vec2(0.0, r * 0.48), 1.1, white);
        }
        Badge::Now => {
            // A ring with a dot that breathes: it is working.
            let pulse = 0.65 + 0.35 * ((t * 3.0).sin() as f32 * 0.5 + 0.5);
            p.circle_stroke(c, r, egui::Stroke::new(1.5, winui::accent()));
            p.circle_filled(c, r * 0.5 * pulse, winui::accent());
        }
        Badge::Later => {
            p.circle_stroke(c, r, egui::Stroke::new(1.0, winui::MUTED()));
        }
    }
}

/// The step labels, as the update window shows them.
fn step_label(step: crate::update::Step) -> &'static str {
    use crate::update::Step;
    match step {
        // i18n: a step of an update, shown in a row with the others (Download, Check, Install, Restart): getting the new version's file
        Step::Download => crate::i18n::tc("update step", "Download"),
        // i18n: a step of an update, shown in a row with the others: making sure the downloaded file is the genuine one
        Step::Check => crate::i18n::tc("update step", "Check"),
        // i18n: a step of an update, shown in a row with the others: putting the new version in place
        Step::Install => crate::i18n::tc("update step", "Install"),
        // i18n: a step of an update, shown in a row with the others: DDM closes and the new version starts
        Step::Restart => crate::i18n::tc("update step", "Restart"),
    }
}

/// The row of steps from English `left` to `right` at `y` (their marks' centres), `now` the one
/// in progress (those before it done).
pub(super) fn steps_row(
    p: &egui::Painter,
    left: f32,
    right: f32,
    y: f32,
    now: crate::update::Step,
    t: f64,
) {
    use crate::update::Step;
    let labels: Vec<(&str, f32)> = Step::ALL
        .iter()
        .map(|s| {
            let l = step_label(*s);
            (l, winui::text_width(p, l))
        })
        .collect();
    let used: f32 = labels.iter().map(|(_, w)| 12.0 + 6.0 + w).sum();
    // The lines between them share what is left (at least 8 px each).
    let line = ((right - left - used) / 3.0).clamp(8.0, 48.0);
    let mut x = left;
    for (i, (step, (label, w))) in Step::ALL.iter().zip(&labels).enumerate() {
        let m = match step.cmp(&now) {
            std::cmp::Ordering::Less => Badge::Done,
            std::cmp::Ordering::Equal => Badge::Now,
            std::cmp::Ordering::Greater => Badge::Later,
        };
        badge(p, x + 6.0, y, 6.0, m, t);
        let ink = if m == Badge::Later {
            winui::MUTED()
        } else {
            winui::TEXT()
        };
        winui::text(p, x + 18.0, y + 4.0, label, ink);
        x += 18.0 + w;
        if i < 3 {
            let (a, b) = (winui::mx(x + 6.0), winui::mx(x + line - 6.0));
            let c = if *step < now {
                winui::SUCCESS()
            } else {
                winui::MUTED().gamma_multiply(0.6)
            };
            p.line_segment([pos2(a, y), pos2(b, y)], egui::Stroke::new(1.0, c));
            x += line;
        }
    }
}

/// A failed update in plain words: what happened, and what to do.
pub(super) fn failure_words(f: &crate::update::Failure) -> (String, String) {
    use crate::i18n::{fmt, ltr, t};
    use crate::update::Failure as F;
    let path = |p: &std::path::Path| ltr(&p.display().to_string());
    match f {
        F::Offline(_) => (
            // i18n: Update now failed: the download kept being cut off (headline)
            t("Connection lost.").to_owned(),
            // i18n: Update now failed: what to do (under the headline)
            t("Try again: the download resumes.").to_owned(),
        ),
        F::Server(_) => (
            // i18n: Update now failed: the server didn't send the file (headline)
            t("The update server didn't send the update.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Try again later, or use Download page.").to_owned(),
        ),
        F::NoSpace { needed, free } => (
            match (needed, free) {
                (Some(n), Some(f)) => fmt(
                    // i18n: Update now failed (headline); {needed} and {free} are sizes like "120.00 MB"
                    t("Not enough disk space ({needed} needed, {free} free)."),
                    &[
                        ("needed", &crate::model::size(*n)),
                        ("free", &crate::model::size(*f)),
                    ],
                ),
                // i18n: Update now failed (headline): the disk is full
                _ => t("Not enough disk space.").to_owned(),
            },
            // i18n: Update now failed: what to do (under the headline)
            t("Free some space and try again.").to_owned(),
        ),
        F::Disk(_) => (
            // i18n: Update now failed (headline): the disk refused to write the update's files
            t("Couldn't write the update to the disk.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Try again, or use Download page.").to_owned(),
        ),
        F::NotGenuine => (
            // i18n: Update now failed (headline): the downloaded file isn't the one DDM's publisher signed
            t("The update failed its safety check and wasn't installed.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Try again, or use Download page.").to_owned(),
        ),
        F::Incomplete(_) => (
            // i18n: Update now failed (headline): the new version's release lacks this copy's file
            t("This release has no file for your copy of DDM.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Use Download page.").to_owned(),
        ),
        F::NoAccess(dir) => (
            fmt(
                // i18n: Update now failed (headline); {folder} is DDM's folder, like "C:\Program Files\Dannex Download Manager"
                t("DDM can't change its folder ({folder})."),
                &[("folder", &path(dir))],
            ),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Install it from Download page.").to_owned(),
        ),
        F::InUse(file) => (
            fmt(
                // i18n: Update now failed (headline); {file} is one of DDM's files
                t("{file} is in use by another program. Nothing changed."),
                &[("file", &path(file))],
            ),
            // i18n: Update now failed: what to do (under the headline)
            t("Close it and try again.").to_owned(),
        ),
        F::Declined => (
            // i18n: Update now failed (headline): the person closed the system's password prompt
            t("Password prompt closed. Nothing installed.").to_owned(),
            // i18n: Update now failed: what to do (under the headline)
            t("Try again and enter your password.").to_owned(),
        ),
        F::ToolFailed(_) | F::Other(_) => (
            // i18n: Update now failed (headline), for a reason not named here (the detail shows on hover)
            t("The update couldn't be installed. Nothing changed.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Try again, or use Download page.").to_owned(),
        ),
        F::TooSlow => (
            // i18n: Update now failed (headline): a step went past its time limit
            t("Installing took too long. Nothing changed.").to_owned(),
            // i18n: Update now failed: what to do (under the headline)
            t("Try again shortly.").to_owned(),
        ),
        F::Broken(_) => (
            // i18n: Update now failed (headline): it stopped half-way and couldn't put every old file back
            t("The update stopped halfway.").to_owned(),
            // i18n: Update now failed: what to do (under the headline); "Download page" is the name of the button beside it
            t("Reinstall from Download page. Your downloads and settings are kept.").to_owned(),
        ),
        F::NotInstalled { to } => (
            fmt(
                // i18n: after a restart for an update that didn't install (headline); {to} the new version, {version} this one, like "2.0.2" and "2.0.1"
                t("The update to {to} didn't finish. You still have {version}."),
                &[("to", &ltr(to)), ("version", &ltr(VERSION))],
            ),
            // i18n: after a restart for an update that didn't install: what to do (under the headline); "Download page" is the name of the button beside it
            t("Try again, or use Download page.").to_owned(),
        ),
        F::Cancelled => (String::new(), String::new()),
    }
}

/// The technical detail of a failure, on hover.
pub(super) fn failure_detail(f: &crate::update::Failure) -> Option<String> {
    use crate::update::Failure as F;
    match f {
        F::Offline(d) | F::Server(d) | F::Disk(d) | F::ToolFailed(d) | F::Other(d) => {
            Some(d.clone())
        }
        F::Incomplete(what) => Some(what.clone()),
        F::Broken(p) => Some(p.display().to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every failure an update can end with has its sentence and what to do, and the ones that
    /// keep the old files say so.
    #[test]
    fn every_update_failure_says_what_to_do() {
        use crate::update::Failure as F;
        let all = [
            F::Offline("x".into()),
            F::Server("404".into()),
            F::NoSpace {
                needed: Some(100 << 20),
                free: Some(10 << 20),
            },
            F::NoSpace {
                needed: None,
                free: None,
            },
            F::Disk("x".into()),
            F::NotGenuine,
            F::Incomplete("x".into()),
            F::NoAccess("C:/Program Files/DDM".into()),
            F::InUse("C:/DDM/a.exe".into()),
            F::Declined,
            F::ToolFailed("x".into()),
            F::TooSlow,
            F::Broken("C:/DDM/a.exe".into()),
            F::NotInstalled { to: "9.9.9".into() },
            F::Other("x".into()),
        ];
        for f in &all {
            let (head, hint) = failure_words(f);
            assert!(!head.is_empty() && !hint.is_empty(), "{f:?}");
        }
        assert!(
            failure_words(&F::InUse("C:/DDM/a.exe".into()))
                .0
                .contains("Nothing changed")
        );
        assert!(
            failure_words(&F::NotInstalled { to: "9.9.9".into() })
                .0
                .contains("9.9.9")
        );
        assert_eq!(failure_words(&F::Cancelled), (String::new(), String::new()));
    }
}
