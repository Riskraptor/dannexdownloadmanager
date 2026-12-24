//! "Download list": what a start says about the list it read, when it isn't simply the one saved
//! last (`store::Trouble`): which copy is open, from when, where the damaged file is, and the
//! downloads an older DDM had put aside, to be brought back.

use super::*;
use crate::store::Trouble;

pub struct ListTrouble {
    trouble: Trouble,
    text: String,
}

/// A moment as the list's columns show it, left to right in any language.
fn at(t: std::time::SystemTime) -> String {
    let t: chrono::DateTime<chrono::Local> = t.into();
    crate::i18n::ltr(&crate::regional::short_date_time(t.naive_local()))
}

fn name_of(file: &Path) -> String {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    crate::i18n::ltr(&name)
}

fn said(trouble: &Trouble) -> String {
    use crate::i18n::{fmt, t};
    match trouble {
        Trouble::Damaged {
            kept,
            copy: Some(when),
        } => fmt(
            // i18n: at start: the file with the download list was damaged; {date} is when the copy now open was saved, {file} the damaged file's name
            t(
                "The download list was damaged. A copy of it saved on {date} is open; downloads added after that may be missing. The damaged list is kept as {file}.",
            ),
            &[("date", &at(*when)), ("file", &name_of(kept))],
        ),
        Trouble::Damaged { kept, copy: None } => fmt(
            // i18n: at start: the file with the download list was damaged and no copy of it could be read; {file} the damaged file's name
            t(
                "The download list was damaged, and no copy of it could be read: DDM starts with an empty list. The damaged list is kept as {file}.",
            ),
            &[("file", &name_of(kept))],
        ),
        Trouble::Unreadable {
            copy: Some(when), ..
        } => fmt(
            // i18n: at start: the file with the download list can't be read (permissions, another program holds it); {date} is when the copy now open was saved
            t(
                "The download list can't be read. A copy of it saved on {date} is open; changes aren't saved until DDM can read the list at its next start.",
            ),
            &[("date", &at(*when))],
        ),
        // i18n: at start: the file with the download list can't be read (permissions, another program holds it), and there is no copy
        Trouble::Unreadable { copy: None, .. } => t(
            "The download list can't be read: DDM starts with an empty list and doesn't save over the real one.",
        )
        .to_owned(),
        // i18n: at start, after going back to an older DDM: {n} downloads in the list were saved by a newer DDM in a way this one doesn't know
        Trouble::Newer { downloads } => crate::i18n::tn(
            *downloads as u64,
            "{n} download was saved by a newer DDM and can't be shown here. It stays in the list for that version.",
            "{n} downloads were saved by a newer DDM and can't be shown here. They stay in the list for that version.",
        ),
        Trouble::Aside { when, items, .. } => fmt(
            // i18n: at start, after an older DDM had been used: it couldn't read the list, put it aside on {date} and began another; {n} downloads of it are missing now
            &crate::i18n::tn(
                items.len() as u64,
                "An older DDM couldn't read the download list on {date} and began another. {n} download of it isn't in the list now. Bring it back?",
                "An older DDM couldn't read the download list on {date} and began another. {n} downloads of it aren't in the list now. Bring them back?",
            ),
            &[("date", &at(*when))],
        ),
    }
}

impl ListTrouble {
    pub fn new(trouble: Trouble) -> Self {
        let text = said(&trouble);
        ListTrouble { trouble, text }
    }

    /// Where the file it is about is.
    fn file(&self) -> Option<&Path> {
        match &self.trouble {
            Trouble::Damaged { kept, .. } => Some(kept),
            Trouble::Unreadable { list, .. } => Some(list),
            Trouble::Aside { file, .. } => Some(file),
            Trouble::Newer { .. } => None,
        }
    }

    /// Closed: a list put aside isn't offered again.
    pub fn leave(self) {
        if let Trouble::Aside { file, .. } = self.trouble {
            crate::launch::spawn("list aside", move || crate::store::looked_at(&file));
        }
    }

    /// The downloads of the list put aside, which isn't offered again.
    pub fn bring_back(self) -> Vec<model::Item> {
        let Trouble::Aside { file, items, .. } = self.trouble else {
            return Vec::new();
        };
        crate::launch::spawn("list aside", move || crate::store::looked_at(&file));
        items
    }

    /// `Done`: bring them back.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        const WIDTH: f32 = 440.0;
        let extra = grow_extra(ctx, "list-trouble");
        // It comes up by itself: the keyboard stays where the person types.
        dialog_window(
            ctx,
            "list-trouble",
            // i18n: window title: what DDM says at start about the file that holds the download list
            "Download list",
            [WIDTH, 80.0 + extra],
            false,
            winui::LIGHT_BG(),
            Kind::Told,
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 16.0,
                    o.y + 24.0,
                    &self.text,
                    winui::LIGHT_TEXT(),
                    o.x + WIDTH - 16.0,
                    13.0,
                );
                grow_to(ui.ctx(), "list-trouble", lines, 1);
                let offer = matches!(self.trouble, Trouble::Aside { .. });
                let mut buttons = Vec::new();
                if self.file().is_some() {
                    // i18n: button: opens the folder the damaged (or put aside) download list is in
                    buttons.push(("Open folder", ButtonKind::Normal));
                }
                if offer {
                    // i18n: button: puts the downloads of a list put aside back in the download list
                    buttons.push((crate::i18n::mark("Bring back"), ButtonKind::Default));
                    buttons.push(("Not now", ButtonKind::Normal));
                } else {
                    buttons.push(("OK", ButtonKind::Default));
                }
                let pressed =
                    winui::buttons_light_right(ui, o, WIDTH - 16.0, 47.0 + extra, &buttons);
                let clicked = |label: &str| {
                    buttons
                        .iter()
                        .position(|(b, _)| *b == label)
                        .and_then(|i| pressed.get(i))
                        .is_some_and(|r| r.clicked())
                };
                if clicked("Open folder")
                    && let Some(file) = self.file()
                {
                    show_in_folder(file);
                }
                let enter = winui::enter_pressed(ui);
                if offer && (clicked("Bring back") || enter) {
                    Outcome::Done(())
                } else if clicked("OK") || clicked("Not now") || enter || winui::escape_pressed(ui)
                {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}
