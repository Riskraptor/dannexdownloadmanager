//! The person's own OpenSubtitles account: its API key (a free account's, from its "API
//! consumers" page: DDM, being open source, can't keep one of its own secret) and, optionally,
//! the username and password for more downloads a day. Saved to the keychain beside the window;
//! the key and password are never shown back.

use mdm_tools::subtitles_find as sf;

use super::prefs::{self, Prefs};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

const W: f32 = 460.0;
const H: f32 = 196.0;
const FIELD_X: f32 = 140.0;

/// The account's form.
pub struct Form {
    key: String,
    user: String,
    password: String,
    /// An account is set (an empty key box keeps its key; Remove is offered).
    had: bool,
}

/// What the form ended with.
pub enum Done {
    Closed,
    /// Saved or removed: searched again with it.
    Changed,
}

impl Form {
    pub fn new(user: String, had: bool) -> Form {
        Form {
            key: String::new(),
            user,
            password: String::new(),
            had,
        }
    }

    /// Draw it; once saved or removed (the keychain written beside the window), `rt` searches
    /// again.
    pub fn show(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle) -> Option<Done> {
        let mut done = None;
        let out = window(
            ctx,
            "find-subtitles-account",
            // i18n: window title: the person's own OpenSubtitles account (API key, username, password) for Find subtitles; a site's name, keep it
            "OpenSubtitles",
            [W, H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let rows = [
                    // i18n: OpenSubtitles window: label of the box for the person's own OpenSubtitles API key
                    (crate::i18n::t("API key"), 16.0),
                    // i18n: OpenSubtitles window: label of the box for the person's OpenSubtitles username
                    (crate::i18n::t("Username"), 50.0),
                    // i18n: OpenSubtitles window: label of the box for the person's OpenSubtitles password
                    (crate::i18n::t("Password"), 84.0),
                ];
                for (label, y) in rows {
                    winui::text(&p, o.x + 16.0, o.y + y + 15.0, label, winui::TEXT());
                }
                let fw = W - 16.0 - FIELD_X;
                let key = winui::edit(ui, r(o, FIELD_X, 16.0, fw, 22.0), &mut self.key, true, true);
                if self.had && self.key.is_empty() && !key.has_focus() {
                    // The key kept, never shown.
                    winui::text(
                        &p,
                        o.x + FIELD_X + 6.0,
                        o.y + 31.0,
                        "••••••••",
                        winui::MUTED(),
                    );
                }
                winui::edit(
                    ui,
                    r(o, FIELD_X, 50.0, fw, 22.0),
                    &mut self.user,
                    true,
                    false,
                );
                winui::edit(
                    ui,
                    r(o, FIELD_X, 84.0, fw, 22.0),
                    &mut self.password,
                    true,
                    true,
                );
                // i18n: OpenSubtitles window: under the username and password boxes: they may stay empty (the key alone works, with fewer downloads a day)
                let optional = crate::i18n::t("Username and password are optional.");
                winui::text_fit(
                    &p,
                    o.x + FIELD_X,
                    o.y + 124.0,
                    optional,
                    winui::MUTED(),
                    o.x + W - 16.0,
                );
                // i18n: OpenSubtitles window: link that opens OpenSubtitles' page where a free account creates its own API key
                if winui::link(
                    ui,
                    &p,
                    o.x + 16.0,
                    o.y + H - 22.0,
                    "Get a key",
                    "opensubtitles-key",
                ) {
                    crate::launch::open(sf::OPENSUBTITLES_KEYS);
                }
                let mut row: Vec<(&'static str, f32)> = vec![
                    // i18n: OpenSubtitles window: button that keeps the key (and login) in the system's keychain
                    ("Save", 87.0),
                ];
                if self.had {
                    // i18n: OpenSubtitles window: button that forgets the OpenSubtitles account
                    row.push(("Remove", 87.0));
                }
                row.push(("Cancel", 87.0));
                let at = winui::buttons_to_right(&p, W - 16.0, 8.0, &row, 160.0);
                let can_save = !self.key.trim().is_empty() || self.had;
                for ((label, _), (x, w)) in row.iter().zip(at) {
                    let kind = match *label {
                        "Save" if can_save => ButtonKind::Default,
                        "Save" => ButtonKind::Disabled,
                        _ => ButtonKind::Normal,
                    };
                    if winui::button(ui, r(o, x, H - 36.0, w, 23.0), label, kind, false, None)
                        .clicked()
                    {
                        done = Some(*label);
                    }
                }
                if can_save && winui::enter_pressed(ui) {
                    done = Some("Save");
                }
                if winui::escape_pressed(ui) {
                    return Outcome::<()>::Closed;
                }
                Outcome::Open
            },
        );
        match (out, done) {
            (Outcome::Closed, _) | (_, Some("Cancel")) => Some(Done::Closed),
            (_, Some("Save")) => {
                let (key, user, password) = (
                    self.key.trim().to_owned(),
                    self.user.trim().to_owned(),
                    self.password.clone(),
                );
                change(rt, move |p| save(p, &key, &user, &password));
                Some(Done::Changed)
            }
            (_, Some("Remove")) => {
                change(rt, remove);
                Some(Done::Changed)
            }
            _ => None,
        }
    }
}

/// Change the account beside the window (the keychain may wait), then search again.
fn change(rt: &tokio::runtime::Handle, f: impl FnOnce(&mut Prefs) + Send + 'static) {
    let rt2 = rt.clone();
    crate::launch::blocking(rt, move || {
        let Some(dir) = prefs::folder() else { return };
        let mut p = Prefs::load(&dir);
        f(&mut p);
        if let Err(e) = p.save(&dir) {
            tracing::warn!("subtitles: the account couldn't be saved: {e}");
        }
        super::job::again(&rt2, None);
    });
}

fn save(p: &mut Prefs, key: &str, user: &str, password: &str) {
    if !key.is_empty() {
        prefs::forget(&p.os_key);
        p.os_key = prefs::keep(
            "opensubtitles-key",
            // A product's name: not translated.
            "Dannex Download Manager: OpenSubtitles API key",
            key,
        );
    }
    if user != p.os_user || !password.is_empty() || user.is_empty() {
        prefs::forget(&p.os_password);
        p.os_password = if user.is_empty() {
            String::new()
        } else {
            prefs::keep(
                "opensubtitles-password",
                &format!("Dannex Download Manager: OpenSubtitles ({user})"),
                password,
            )
        };
    }
    p.os_user = user.to_owned();
    tracing::info!("subtitles: the OpenSubtitles account is set");
}

fn remove(p: &mut Prefs) {
    prefs::forget(&p.os_key);
    prefs::forget(&p.os_password);
    p.os_key.clear();
    p.os_password.clear();
    p.os_user.clear();
    tracing::info!("subtitles: the OpenSubtitles account is removed");
}
