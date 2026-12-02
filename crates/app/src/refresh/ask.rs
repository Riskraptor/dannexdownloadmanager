//! Refresh download address's two windows: the question a new link of another size asks, and
//! "Paste a link instead..." for a download that waits.

use egui::vec2;

use crate::dialogs::{Outcome, grow_extra, grow_to, question};
use crate::winui::{self, ButtonKind, r};

/// What the size question answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeAnswer {
    /// Use the new link and download the file again from its start.
    UseIt,
    /// Keep waiting for another link.
    KeepWaiting,
}

/// "This link's file is a different size (X vs Y). Use it and start again, or keep waiting?",
/// asked in DDM's window (a question: it comes up over the browser the link was clicked in).
pub struct SizeQuestion {
    pub file: String,
    pub theirs: u64,
    pub ours: u64,
}

/// Its window's id (the log says `window opened: refresh-size`).
pub const SIZE_ID: &str = "refresh-size";

impl SizeQuestion {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<SizeAnswer> {
        let text = crate::i18n::fmt(
            // i18n: Refresh download address: a new link reached DDM for a waiting download, its file has the same name but another size ({theirs}: the new link's file, {ours}: the size the download had); keep the question's two choices as the buttons name them
            crate::i18n::t(
                "This link's file is a different size ({theirs} vs {ours}). Use it and start again, or keep waiting?",
            ),
            &[
                ("theirs", &crate::model::size(self.theirs)),
                ("ours", &crate::model::size(self.ours)),
            ],
        );
        let file = self.file.clone();
        let extra = grow_extra(ctx, SIZE_ID);
        question(
            ctx,
            SIZE_ID,
            // i18n: title of a window that asks about a new link for a download: the same words as the right-click menu's item
            "Refresh download address",
            [420.0, 118.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let bold = winui::tahoma_title();
                let name = winui::ellipsize(&p, &bold, &file, 396.0);
                winui::text_font(&p, bold, o.x + 12.0, o.y + 24.0, &name, winui::TEXT());
                let lines = winui::paragraph(
                    &p,
                    o.x + 12.0,
                    o.y + 46.0,
                    &text,
                    winui::TEXT(),
                    o.x + 408.0,
                    14.0,
                );
                grow_to(ui.ctx(), SIZE_ID, lines, 2);
                let o = o + vec2(0.0, extra);
                // i18n: button of the question about a new link whose file has another size: take that link and download the file again from its start
                let use_it = crate::i18n::mark("Use it and start again");
                // i18n: button of the question about a new link whose file has another size: leave the download waiting for another link (the new link is then added as a download of its own)
                let keep = crate::i18n::mark("Keep waiting");
                let at = winui::buttons_to_right(
                    &p,
                    408.0,
                    8.0,
                    &[(use_it, 140.0), (keep, 90.0)],
                    240.0,
                );
                let used = winui::button(
                    ui,
                    r(o, at[0].0, 86.0, at[0].1, 23.0),
                    use_it,
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let kept = winui::button(
                    ui,
                    r(o, at[1].0, 86.0, at[1].1, 23.0),
                    keep,
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if used || winui::enter_pressed(ui) {
                    Outcome::Done(SizeAnswer::UseIt)
                } else if kept || winui::escape_pressed(ui) {
                    Outcome::Done(SizeAnswer::KeepWaiting)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "Paste a link instead...": the new address for one waiting download, typed or pasted (the
/// box filled from the clipboard as it opens, when that holds a web address).
pub struct PasteLink {
    pub id: u64,
    pub file: String,
    pub address: String,
    clip: crate::clipboard::Prefill,
}

/// Its window's id.
pub const PASTE_ID: &str = "refresh-paste";

impl PasteLink {
    pub fn new(id: u64, file: String) -> Self {
        PasteLink {
            id,
            file,
            address: String::new(),
            clip: crate::clipboard::Prefill::ask(),
        }
    }

    /// The address given (Done), or nothing (Closed).
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<url::Url> {
        if let Some(clip) = self.clip.take() {
            let clip = clip.trim();
            if self.address.is_empty()
                && url::Url::parse(clip).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
            {
                self.address = clip.to_owned();
            }
        }
        let caption = crate::i18n::fmt(
            // i18n: "Paste a link instead..." window of Refresh download address: the caption over the box where the new link to the file goes ({file}: the download's file name)
            crate::i18n::t("New address for {file}:"),
            &[("file", &crate::i18n::isolate(&self.file))],
        );
        question(
            ctx,
            PASTE_ID,
            "Refresh download address",
            [480.0, 104.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let shown = winui::ellipsize(&p, &winui::tahoma(), &caption, 456.0);
                winui::text(&p, o.x + 12.0, o.y + 24.0, &shown, winui::TEXT());
                let edit = winui::edit(
                    ui,
                    r(o, 12.0, 34.0, 456.0, 23.0),
                    &mut self.address,
                    true,
                    false,
                );
                if ui.memory(|m| m.focused().is_none()) {
                    edit.request_focus();
                }
                let parsed = url::Url::parse(self.address.trim())
                    .ok()
                    .filter(|u| matches!(u.scheme(), "http" | "https"));
                let at = winui::buttons_to_right(
                    &p,
                    468.0,
                    8.0,
                    &[("OK", 73.0), ("Cancel", 73.0)],
                    160.0,
                );
                let ok = winui::button(
                    ui,
                    r(o, at[0].0, 70.0, at[0].1, 23.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, at[1].0, 70.0, at[1].1, 23.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if (ok || winui::enter_pressed(ui))
                    && let Some(url) = parsed
                {
                    Outcome::Done(url)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
