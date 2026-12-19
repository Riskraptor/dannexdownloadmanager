//! Help → About, Keyboard shortcuts and Tell a friend.

use egui::{pos2, vec2};

use super::{COMMIT, REPO, VERSION, home, open_page, sponsor};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

pub struct About;

impl About {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        // A long translation pushes the links and OK down; the window grows with them.
        let extra = crate::dialogs::grow_extra(ctx, "about");
        window(
            ctx,
            "about",
            "About Dannex Download Manager",
            [420.0, 236.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                egui::Image::new(crate::logo::source(48.0 * ui.ctx().pixels_per_point()))
                    .paint_at(ui, winui::r(o, 16.0, 16.0, 48.0, 48.0));
                winui::text(
                    &p,
                    o.x + 80.0,
                    o.y + 28.0,
                    crate::i18n::t("Dannex Download Manager"),
                    ink,
                );
                let version = crate::i18n::fmt(
                    crate::i18n::t("Version {version} ({commit})"),
                    &[("version", VERSION), ("commit", COMMIT)],
                );
                // Copyable: bug reports ask for it.
                let rect = winui::text(&p, o.x + 80.0, o.y + 46.0, &version, winui::MUTED());
                winui::copyable(ui, rect, "about-version", &version, false);
                let lines = winui::paragraph(
                    &p,
                    o.x + 80.0,
                    o.y + 72.0,
                    crate::i18n::t(
                        "Fast downloads with powerful control, automatic resume and browser integration. Free and open source under the GNU GPL, version 3 or later.",
                    ),
                    ink,
                    o.x + 404.0,
                    13.0,
                );
                // The links in a row, 18 px apart; one that would pass the paragraph's right
                // edge (a long translation) starts the next row.
                let (mut x, mut y) = (o.x + 80.0, o.y + 72.0 + 13.0 * lines as f32 + 14.0);
                let mut place = |label: &str| {
                    let w = winui::text_width(&p, crate::i18n::t(label));
                    if x > o.x + 80.0 && x + w > o.x + 404.0 {
                        (x, y) = (o.x + 80.0, y + 16.0);
                    }
                    let at = (x, y);
                    x += w + 18.0;
                    at
                };
                let (home, source, credits, give) = (
                    place("Home page"),
                    place("Source code"),
                    place("Licenses and credits"),
                    // i18n: About: link to Dannex's donation page (GitHub Sponsors); keep the short name DDM as it is
                    place("Support DDM"),
                );
                if winui::link(ui, &p, home.0, home.1, "Home page", "home") {
                    open_page("");
                }
                if winui::link(ui, &p, source.0, source.1, "Source code", "source") {
                    crate::launch::open(REPO);
                }
                if winui::link(
                    ui,
                    &p,
                    credits.0,
                    credits.1,
                    "Licenses and credits",
                    "credits",
                ) {
                    crate::launch::open(format!("{REPO}/blob/main/ATTRIBUTION.md"));
                }
                if winui::link(ui, &p, give.0, give.1, "Support DDM", "sponsor") {
                    sponsor();
                }
                // Its own row under them: the copyright notice (the GPL's "Appropriate Legal
                // Notices": the notice, the licence above, and Licenses and credits, which lists
                // every copyright in the code).
                // It wraps under the links, as wide as the paragraph above (a long name or
                // translation goes to a second line, never past the window's edge).
                y += 22.0;
                let lines = winui::paragraph(
                    &p,
                    o.x + 80.0,
                    y,
                    crate::i18n::t(
                        // i18n: About: the copyright notice; keep the name Riskraptor as it is (the owner's name)
                        "Copyright © 2026 Riskraptor",
                    ),
                    winui::MUTED(),
                    o.x + 404.0,
                    13.0,
                );
                y += 13.0 * lines.saturating_sub(1) as f32;
                // What TMDB asks of a program that shows its pictures and stories (never
                // translated), while this one does.
                if crate::films::ready() {
                    y += 18.0;
                    let muted = winui::MUTED();
                    let right = o.x + 404.0;
                    let lines =
                        winui::paragraph(&p, o.x + 80.0, y, mdm_films::NOTICE, muted, right, 13.0);
                    y += 13.0 * lines.saturating_sub(1) as f32;
                }
                // The last row ends above OK (at 204 when it fits as planned).
                crate::dialogs::grow_px(ui.ctx(), "about", y + 12.0 - (o.y + 194.0));
                let ok = winui::button(
                    ui,
                    r(o, 336.0, 204.0 + extra, 73.0, 21.0),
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

// ---------------------------------------------------------------------------------------------
// Keyboard shortcuts

/// Every shortcut the main window answers (keep in step with `app.rs` and `list.rs`).
const SHORTCUTS: [(&str, &str); 27] = [
    ("Ctrl+N", "Add a download (Add URL)"),
    ("Ctrl+F", "Find a download"),
    ("F3", "Find the next match"),
    (
        "Enter",
        "Open the selected download, or its Properties, as On Double click says",
    ),
    ("Alt+Enter", "Properties of the selected download"),
    ("Ctrl+M / F2", "Move or rename the selected download"),
    ("Delete", "Delete the selected downloads (asks first)"),
    (
        "Shift+Delete",
        "Delete the selected downloads and their files (asks first)",
    ),
    ("Ctrl+A", "Select all downloads"),
    ("Ctrl+click", "Select or unselect one more download"),
    ("Shift+click", "Select every download up to this one"),
    ("Drag on blank space", "Select the downloads in the box"),
    ("Up / Down", "Select the previous / next download"),
    (
        "Shift+Up / Shift+Down",
        "Make the selection longer or shorter",
    ),
    ("Ctrl+Up / Ctrl+Down", "Move without changing the selection"),
    (
        "Ctrl+Space",
        "Select or unselect the download with the dotted outline",
    ),
    ("Page Up / Page Down", "Move a page up / down"),
    ("Home / End", "Select the first / last download"),
    (
        "Type a name",
        "Jump to the download whose name starts with it",
    ),
    ("Shift+F10", "Open the selected download's menu"),
    (
        "Tab / F6",
        "Move between the download list, the categories and the toolbar",
    ),
    (
        "Left / Right",
        "In the toolbar: the button before or after, which Enter presses",
    ),
    (
        "Left / Right",
        "In the categories: close or open a branch, or go to its parent or first category",
    ),
    (
        "Shift+F10 / Menu",
        "In the categories: the selected category's menu",
    ),
    ("Esc", "Close a menu or dialog"),
    // View → Interface size (#262), in every window.
    (
        "Ctrl++ / Ctrl+-",
        "Make everything larger / smaller (View → Interface size)",
    ),
    ("Ctrl+0", "Everything at its normal size (100%)"),
];

pub struct Shortcuts;

impl Shortcuts {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let rows = SHORTCUTS.len() as f32;
        // Both columns as wide as their longest text in this language, the window with them (the
        // English ones' widths at least, and no wider than a small screen).
        let keys_more = crate::dialogs::grow_extra(ctx, "shortcuts-keys");
        let what_more = crate::dialogs::grow_extra(ctx, "shortcuts-what");
        let wide = 520.0 + keys_more + what_more;
        window(
            ctx,
            "shortcuts",
            "Keyboard shortcuts",
            [wide, 52.0 + 18.0 * rows + 20.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (mut keys_w, mut what_w) = (0.0_f32, 0.0_f32);
                for (i, (keys, what)) in SHORTCUTS.iter().enumerate() {
                    let y = o.y + 24.0 + 18.0 * i as f32;
                    // As this system writes it: ⌘N on macOS, the translated key names elsewhere.
                    let keys = crate::chrome::key_label(keys);
                    keys_w = keys_w.max(winui::text_width(&p, &keys));
                    winui::fit(
                        ui,
                        &p,
                        o.x + 16.0,
                        y,
                        &keys,
                        ink,
                        o.x + 174.0 + keys_more,
                        ("keys", y as i32),
                    );
                    let what = crate::i18n::t(what);
                    what_w = what_w.max(winui::text_width(&p, what));
                    winui::fit(
                        ui,
                        &p,
                        o.x + 184.0 + keys_more,
                        y,
                        what,
                        ink,
                        o.x + wide - 16.0,
                        ("what", y as i32),
                    );
                }
                let grow = |key, more: f32, most: f32| {
                    crate::dialogs::grow_px(ui.ctx(), key, more.min(most));
                };
                grow("shortcuts-keys", keys_w - 158.0, 140.0);
                grow("shortcuts-what", what_w - 320.0, 240.0);
                let y = 24.0 + 18.0 * rows + 6.0;
                let ok = winui::button(
                    ui,
                    r(o, wide - 84.0, y, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                if ok
                    || ui.input(|i| {
                        i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)
                    })
                {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Tell a friend

pub struct TellFriend {
    /// What became of Copy or Email: the line under the message, and whether it is a failure.
    said: Option<(&'static str, bool)>,
    /// Email pressed: whether a mail program took the message, asked beside the window.
    mail: Option<std::sync::mpsc::Receiver<bool>>,
}

impl TellFriend {
    pub fn new() -> Self {
        TellFriend {
            said: None,
            mail: None,
        }
    }

    /// Once the system said whether a mail program took `message`: with none it is copied instead
    /// (`copy`: whether it was), and said so.
    fn mail_answered(&mut self, message: &str, copy: impl FnOnce(&str) -> bool) {
        use std::sync::mpsc::TryRecvError;
        let opened = match self.mail.as_ref().map(|rx| rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(opened)) => opened,
            // No thread to ask on.
            Some(Err(TryRecvError::Disconnected)) => false,
        };
        self.mail = None;
        if opened {
            return;
        }
        self.said = Some(if copy(message) {
            (
                // i18n: Tell a friend: Email found no mail program, so the message was copied
                crate::i18n::mark("No mail app: the message is copied, paste it in your mail."),
                false,
            )
        } else {
            // i18n: Tell a friend: Email found no mail program
            (crate::i18n::mark("No mail app opened."), true)
        });
    }

    fn message() -> String {
        crate::i18n::fmt(
            crate::i18n::t(
                "I download with Dannex Download Manager: fast, free and built for powerful control. {link}",
            ),
            &[("link", home())],
        )
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let message = Self::message();
        self.mail_answered(&message, crate::set_clipboard);
        // The message's box grows with a long translation, the window with it.
        let extra = crate::dialogs::grow_extra(ctx, "tell-a-friend");
        window(
            ctx,
            "tell-a-friend",
            "Tell a friend",
            [420.0, 168.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    crate::i18n::t("Send this to a friend:"),
                    ink,
                );
                let rect = egui::Rect::from_min_max(
                    pos2(o.x + 11.0, o.y + 30.0),
                    pos2(o.x + 409.0, o.y + 106.0 + extra),
                );
                // English, as the paragraph is laid out; made where it is on screen.
                // Read-only text: the read-only field's look (it drew a square box of its own).
                winui::field_frame(&p, winui::rect(rect), winui::FieldLook::ReadOnly);
                let lines = winui::paragraph(
                    &p,
                    rect.left() + 6.0,
                    rect.top() + 17.0,
                    &message,
                    ink,
                    rect.right() - 6.0,
                    13.0,
                );
                crate::dialogs::grow_to(ui.ctx(), "tell-a-friend", lines, 5);
                let o = o + vec2(0.0, extra);
                // The buttons as wide as their labels in this language (#192), the row ending
                // where it ends in English.
                let [copy_at, email_at, close_at] = winui::buttons_to_right(
                    &p,
                    409.0,
                    9.0,
                    &[("Copy", 73.0), ("Email", 73.0), ("Close", 73.0)],
                    130.0,
                )[..] else {
                    unreachable!("three buttons")
                };
                if let Some((said, failed)) = self.said {
                    // Short of the buttons beside it (a long translation: "...", whole on hover).
                    let c = if failed {
                        winui::ERROR()
                    } else {
                        winui::MUTED()
                    };
                    winui::fit(
                        ui,
                        &p,
                        o.x + 11.0,
                        o.y + 150.0,
                        crate::i18n::t(said),
                        c,
                        o.x + copy_at.0 - 6.0,
                        "copied",
                    );
                }
                let copy = winui::button(
                    ui,
                    r(o, copy_at.0, 136.0, copy_at.1, 21.0),
                    "Copy",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked()
                    || winui::enter_pressed(ui);
                let email = winui::button(
                    ui,
                    r(o, email_at.0, 136.0, email_at.1, 21.0),
                    "Email",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                let close = winui::button(
                    ui,
                    r(o, close_at.0, 136.0, close_at.1, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                // The user asked for it: the message goes to the clipboard (a busy clipboard
                // says so; it showed nothing).
                let to_clipboard = crate::set_clipboard;
                if copy {
                    self.said = Some(if to_clipboard(&message) {
                        (crate::i18n::mark("Copied to the clipboard."), false)
                    } else {
                        // i18n: Tell a friend: Copy failed (another program holds the clipboard)
                        (crate::i18n::mark("The clipboard is busy: try again."), true)
                    });
                }
                if email {
                    let enc = |s: &str| {
                        url::form_urlencoded::byte_serialize(s.as_bytes())
                            .collect::<String>()
                            .replace('+', "%20")
                    };
                    let subject = crate::i18n::t("Dannex Download Manager");
                    let page = format!("mailto:?subject={}&body={}", enc(subject), enc(&message));
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.mail = Some(rx);
                    let ctx = ui.ctx().clone();
                    crate::launch::spawn("email", move || {
                        use crate::launch::NotOpened;
                        let opened = crate::launch::open_now(page);
                        // Cancelled, it isn't copied either: the person said no.
                        let _ = tx.send(matches!(opened, Ok(()) | Err(NotOpened::Cancelled)));
                        ctx.request_repaint();
                    });
                }
                if close || winui::escape_pressed(ui) {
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

    /// Email: a mail program that took the message says nothing more; with none the message is
    /// copied, and said so; no answer yet, nothing changes.
    #[test]
    fn with_no_mail_program_the_message_is_copied() {
        let mut t = TellFriend::new();
        let mut answer = |opened: Option<bool>, copies: bool| {
            let (tx, rx) = std::sync::mpsc::channel();
            t.mail = Some(rx);
            t.said = None;
            if let Some(opened) = opened {
                tx.send(opened).unwrap();
            }
            let mut copied = None;
            t.mail_answered("a message", |m| {
                copied = Some(m.to_owned());
                copies
            });
            (copied, t.said.map(|(_, failed)| failed), t.mail.is_some())
        };
        let message = Some("a message".to_owned());
        assert_eq!(answer(Some(true), true), (None, None, false));
        assert_eq!(
            answer(Some(false), true),
            (message.clone(), Some(false), false)
        );
        assert_eq!(answer(Some(false), false), (message, Some(true), false));
        assert_eq!(answer(None, true), (None, None, true));
    }
}
