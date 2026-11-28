//! What's new: the note a new version shows once after an update.

use egui::pos2;

use super::{
    Block, CHANGELOG, changelog_section, joined_notes, latest_section, parse, sections_between,
    view,
};
use crate::dialogs::{Outcome, notice};
use crate::winui::{self, ButtonKind, r};

/// The window's title.
// i18n: title of the window a new version shows once after an update, with what changed in it
pub const WHATS_NEW: &str = crate::i18n::mark("What's new");

/// What's new in this version, shown once at its first start after an update (app.rs decides
/// when: [`whats_new_due`]), from the CHANGELOG it was built with: this version's notes, and
/// those of every release since the version whose notes were last shown (releases skipped over
/// included), newest first.
pub struct WhatsNew {
    version: String,
    /// The version this one replaced, when known (the one whose notes were last shown).
    from: String,
    blocks: Vec<Block>,
}

/// The What's new window's size (as the update window's, Help → Check for updates).
const NOTE_SIZE: [f32; 2] = [480.0, 360.0];

impl WhatsNew {
    /// This version's notes with those of every release after `seen` (the version whose notes
    /// were last shown; empty: this version's alone). None when the CHANGELOG has no notes for
    /// them (a build between releases).
    pub fn since(seen: &str) -> Option<Self> {
        Self::between(CHANGELOG, seen, crate::help::VERSION)
    }

    fn between(changelog: &str, seen: &str, version: &str) -> Option<Self> {
        let mut sections = if !seen.is_empty() && crate::help::newer(version, seen) {
            sections_between(changelog, seen, version)
        } else {
            Vec::new()
        };
        if sections.is_empty() {
            let notes = changelog_section(changelog, version)?;
            sections.push((version.to_owned(), String::new(), notes));
        }
        Some(WhatsNew {
            version: version.to_owned(),
            from: seen.to_owned(),
            blocks: parse(&joined_notes(&sections)?),
        })
    }

    /// The newest release's notes, for the window's pictures (`/show whats-new` in a build
    /// between releases); `from` (`/show whats-new:1.1.5`): as after an update from it.
    pub fn latest(from: &str) -> Option<Self> {
        let version = changelog_section(CHANGELOG, crate::help::VERSION)
            .map(|_| crate::help::VERSION.to_owned())
            .or_else(|| latest_section(CHANGELOG).map(|(v, _)| v))?;
        Self::between(CHANGELOG, from, &version)
    }

    /// `Closed` once read (OK, Esc, the window's ×). Shown without taking the keyboard from the
    /// program in front: it comes by itself.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let (version, from, blocks) = (self.version.clone(), self.from.clone(), &self.blocks);
        let [w, h] = NOTE_SIZE;
        notice(
            ctx,
            "whats-new",
            WHATS_NEW,
            NOTE_SIZE,
            false,
            winui::BG(),
            false,
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (left, right) = (o.x + 12.0, o.x + w - 12.0);
                let headline = crate::i18n::fmt(
                    // i18n: headline of the window a new version shows once after an update; {version} like "1.2.0"
                    crate::i18n::t("What's new in Dannex Download Manager {version}"),
                    &[("version", &version)],
                );
                let shown = winui::ellipsize(&p, &winui::tahoma_bold(), &headline, right - left);
                let drawn =
                    winui::text_font(&p, winui::tahoma_bold(), left, o.y + 22.0, &shown, ink);
                if shown != headline {
                    winui::full_on_hover(ui, drawn, "whats-new-headline", &headline);
                }
                // The version it replaced, when known; the notes start higher without it.
                let mut top = o.y + 32.0;
                if !from.is_empty() && from != version {
                    let sub = crate::i18n::fmt(
                        // i18n: under the headline of What's new (shown once after an update); {from} the version it replaced, like "2.0.1"
                        crate::i18n::t("Updated from {from}"),
                        &[("from", &crate::i18n::ltr(&from))],
                    );
                    winui::fit(
                        ui,
                        &p,
                        left,
                        o.y + 40.0,
                        &sub,
                        winui::MUTED(),
                        right,
                        "whats-new-sub",
                    );
                    top = o.y + 50.0;
                }
                let area = egui::Rect::from_min_max(pos2(left, top), pos2(right, o.y + h - 46.0));
                winui::field_frame(&p, winui::rect(area), winui::FieldLook::ReadOnly);
                view(
                    ui,
                    egui::Id::unique("whats-new-notes"),
                    area,
                    blocks,
                    ink,
                    true,
                );
                let placed = winui::buttons_to_right(&p, w - 12.0, 9.0, &[("OK", 73.0)], 150.0);
                let bottom = h - 33.0;
                // Every release's notes, on the website's repository (the releases page).
                if winui::link(
                    ui,
                    &p,
                    left,
                    o.y + bottom + 14.0,
                    // i18n: link in What's new (shown once after an update): opens the page with the notes of every release
                    "All release notes",
                    "all-release-notes",
                ) && !crate::offscreen()
                {
                    crate::launch::open(format!("{}/releases", crate::help::REPO));
                }
                let ok = winui::button(
                    ui,
                    r(o, placed[0].0, bottom, placed[0].1, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                if ok || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::{section_date, to_plain};

    /// What's new after an update over several releases shows each one's notes, newest first,
    /// each under its version; after one release, its notes alone.
    #[test]
    fn notes_cover_every_release_since_the_last_seen() {
        let log = "# Changelog\n\n## [Unreleased]\n\n- Soon\n\n## [2.0.2] - 2026-12-01\n\n- Two\n\n## [2.0.1] - 2026-11-28\n\n- One\n\n## [2.0.0] - 2026-11-27\n\n- Zero\n";
        let versions = |after: &str, upto: &str| -> Vec<String> {
            sections_between(log, after, upto)
                .into_iter()
                .map(|(v, d, _)| format!("{v} {d}"))
                .collect()
        };
        assert_eq!(
            versions("2.0.0", "2.0.2"),
            ["2.0.2 2026-12-01", "2.0.1 2026-11-28"]
        );
        assert_eq!(versions("2.0.1", "2.0.2"), ["2.0.2 2026-12-01"]);
        assert!(versions("2.0.2", "2.0.2").is_empty());
        assert_eq!(section_date(log, "2.0.1").as_deref(), Some("2026-11-28"));
        assert_eq!(section_date(log, "9.9.9"), None);
        // One version: its notes as they are; several: each under its heading.
        assert_eq!(
            joined_notes(&sections_between(log, "2.0.1", "2.0.2")).as_deref(),
            Some("- Two")
        );
        let both = joined_notes(&sections_between(log, "2.0.0", "2.0.2")).unwrap();
        assert!(
            both.starts_with("## Version 2.0.2 (2026-12-01)\n\n- Two\n\n## Version 2.0.1"),
            "{both}"
        );
        assert_eq!(joined_notes(&[]), None);
        // The window: from the version seen; nothing seen (or the same), this version alone.
        let w = WhatsNew::between(log, "2.0.0", "2.0.2").unwrap();
        assert_eq!(w.from, "2.0.0");
        assert_eq!(
            to_plain(&w.blocks),
            "Version 2.0.2 (2026-12-01)\n\n• Two\n\nVersion 2.0.1 (2026-11-28)\n\n• One"
        );
        assert_eq!(
            to_plain(&WhatsNew::between(log, "", "2.0.2").unwrap().blocks),
            "• Two"
        );
        assert_eq!(
            to_plain(&WhatsNew::between(log, "2.0.2", "2.0.2").unwrap().blocks),
            "• Two"
        );
        // A version the CHANGELOG has no notes for: no window (unless releases since the one
        // seen have some).
        assert!(WhatsNew::between(log, "2.0.0", "3.0.0").is_some());
        assert!(WhatsNew::between(log, "", "3.0.0").is_none());
        // The program's own CHANGELOG has the newest release's notes for the pictures.
        assert!(WhatsNew::latest("").is_some());
    }
}
