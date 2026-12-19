//! Movies settings: what becomes of a film watched without saving, when a torrent's film is
//! looked up, the person's own key for The Movie Database, what was looked up forgotten, and the
//! notice TMDB asks for.

use std::time::Instant;

use egui::{pos2, vec2};

use super::draw::TMDB;
use super::{Ask, FilmSettings};
use crate::app::player::cache::{After, WatchSettings};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// Where a person makes a key of their own.
const KEYS: &str = "https://www.themoviedb.org/settings/api";

const W: f32 = 460.0;
/// What becomes of a film watched without saving, over the rest.
const WATCHED: f32 = 128.0;
const H: f32 = 296.0 + WATCHED;

pub struct FilmOptions {
    after: After,
    /// The boxes' text: days, GB.
    days: String,
    most: String,
    ask: Ask,
    key: String,
    forgotten: Option<Instant>,
}

/// What is wrong with a typed key: TMDB gives two, and only the long one works here.
fn wrong(key: &str) -> Option<&'static str> {
    let key = key.trim();
    if key.len() == 32 && key.chars().all(|c| c.is_ascii_hexdigit()) {
        // i18n: Movies settings: the person pasted the short "API Key"; "API Read Access Token" is the name on the website's page, kept in English
        return Some(crate::i18n::t(
            "That is the short API Key. Copy the long one under it: API Read Access Token.",
        ));
    }
    None
}

impl FilmOptions {
    pub fn new(s: &FilmSettings, w: &WatchSettings) -> FilmOptions {
        FilmOptions {
            after: w.after,
            days: w.days.to_string(),
            most: w.most_gb.to_string(),
            ask: s.ask,
            key: s.key.clone(),
            forgotten: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(FilmSettings, WatchSettings)> {
        window(
            ctx,
            "movies-settings",
            // i18n: title of the window with the Movies page's settings
            "Movies settings",
            [W, H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let right = o.x + W - 14.0;
                self.watched(ui, o);
                let o = o + vec2(0.0, WATCHED);
                let name = [("name", TMDB)];
                let ask = crate::i18n::fmt(
                    // i18n: Movies settings: over the choices Ask each time / Always / Never; {name} = The Movie Database
                    crate::i18n::t("Pictures and stories from {name} in Add torrent:"),
                    &name,
                );
                winui::text_fit(&p, o.x + 14.0, o.y + 28.0, &ask, winui::TEXT(), right);
                let choices = [
                    // i18n: Movies settings: a film's picture and story are looked up when the person presses Show, every time
                    (Ask::Each, crate::i18n::mark("Ask each time")),
                    // i18n: Movies settings: every torrent's film is looked up by itself
                    (Ask::Always, crate::i18n::mark("Always")),
                    // i18n: Movies settings: nothing is looked up
                    (Ask::Never, crate::i18n::mark("Never")),
                ];
                let rows: Vec<egui::Response> = choices
                    .iter()
                    .enumerate()
                    .map(|(k, (a, label))| {
                        let at = pos2(o.x + 18.0, o.y + 40.0 + 22.0 * k as f32);
                        winui::radio_light(ui, at, self.ask == *a, label, true)
                    })
                    .collect();
                let picked = rows
                    .iter()
                    .position(egui::Response::clicked)
                    .or_else(|| winui::radio_keys(ui, &rows));
                if let Some(k) = picked {
                    self.ask = choices[k].0;
                }
                winui::etched_h(&p, o.x + 14.0, o.y + 114.0, W - 28.0);
                let own = crate::i18n::fmt(
                    // i18n: Movies settings: over the box for the person's own key; {name} = The Movie Database; "API Read Access Token" is the name on its website, kept in English
                    crate::i18n::t(
                        "Your own key for {name} (API Read Access Token), if you have one:",
                    ),
                    &name,
                );
                winui::text_fit(&p, o.x + 14.0, o.y + 136.0, &own, winui::TEXT(), right);
                winui::edit(
                    ui,
                    r(o, 14.0, 143.0, W - 28.0, 22.0),
                    &mut self.key,
                    true,
                    true,
                );
                match wrong(&self.key) {
                    Some(why) => {
                        winui::text_fit(&p, o.x + 14.0, o.y + 182.0, why, winui::ERROR(), right);
                    }
                    None => {
                        // i18n: Movies settings: link to the website's page where a person makes a key (free)
                        let get = crate::i18n::mark("Get a key (free)");
                        if winui::link(ui, &p, o.x + 14.0, o.y + 182.0, get, "movies-key") {
                            crate::launch::open(KEYS);
                        }
                    }
                }
                let forget = winui::button(
                    ui,
                    r(o, 14.0, 196.0, 200.0, 21.0),
                    // i18n: Movies settings: button: the pictures and stories kept on this computer are removed
                    crate::i18n::mark("Forget what was looked up"),
                    ButtonKind::Normal,
                    false,
                    None,
                );
                if forget.clicked() {
                    super::forget_all();
                    self.forgotten = Some(Instant::now());
                }
                if self.forgotten.is_some() {
                    // i18n: Movies settings: after "Forget what was looked up" was pressed
                    let done = crate::i18n::t("Forgotten");
                    winui::text(&p, o.x + 224.0, o.y + 211.0, done, winui::MUTED());
                }
                let notice = egui::Rect::from_min_size(o + vec2(14.0, 232.0), vec2(W - 28.0, 16.0));
                winui::text_fit(
                    &p,
                    notice.left(),
                    notice.top() + 10.0,
                    mdm_films::NOTICE,
                    winui::MUTED(),
                    right,
                );
                let row = H - WATCHED - 32.0;
                let ok = winui::button(
                    ui,
                    r(o, W - 172.0, row, 77.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, W - 89.0, row, 77.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done((
                        FilmSettings {
                            ask: self.ask,
                            key: self.key.trim().to_owned(),
                        },
                        self.watching(),
                    ))
                } else {
                    Outcome::Open
                }
            },
        )
    }

    /// What becomes of what is watched without saving it, and how long and how much may wait.
    fn watched(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        let p = ui.painter().clone();
        let right = o.x + W - 14.0;
        // i18n: Movies settings: over the choices of what becomes of a film opened with Watch now when its player closes
        let title = crate::i18n::t("A film I watch without saving it:");
        winui::text_fit(&p, o.x + 14.0, o.y + 28.0, title, winui::TEXT(), right);
        let choices = [
            (
                After::Stays,
                40.0,
                // i18n: Movies settings: an unfinished film stays on the computer, so that it goes on from the same place
                crate::i18n::mark("Waits until I finish it, then goes"),
            ),
            // i18n: Movies settings: a film watched without saving is deleted as its player closes
            (
                After::Goes,
                86.0,
                crate::i18n::mark("Goes as soon as I close it"),
            ),
            // i18n: Movies settings: whatever is opened with Watch now becomes an ordinary download
            (After::Saved, 108.0, crate::i18n::mark("Is always saved")),
        ];
        let rows: Vec<egui::Response> = choices
            .iter()
            .map(|(a, y, label)| {
                let at = pos2(o.x + 18.0, o.y + y);
                winui::radio_light(ui, at, self.after == *a, label, true)
            })
            .collect();
        let picked = rows
            .iter()
            .position(egui::Response::clicked)
            .or_else(|| winui::radio_keys(ui, &rows));
        if let Some(k) = picked {
            self.after = choices[k].0;
        }
        let on = self.after == After::Stays;
        let color = if on { winui::TEXT() } else { winui::MUTED() };
        // i18n: Movies settings: before a box with a number of days: how long an unfinished film waits
        let days = crate::i18n::t("At most, days:");
        winui::text_fit(&p, o.x + 36.0, o.y + 74.0, days, color, o.x + 186.0);
        winui::edit_right(ui, r(o, 190.0, 59.0, 44.0, 22.0), &mut self.days, on);
        // i18n: Movies settings: before a box with a number of gigabytes: the room all unfinished films may take together
        let most = crate::i18n::t("All together, GB:");
        winui::text_fit(&p, o.x + 252.0, o.y + 74.0, most, color, o.x + 398.0);
        winui::edit_right(ui, r(o, 402.0, 59.0, 44.0, 22.0), &mut self.most, on);
        for text in [&mut self.days, &mut self.most] {
            text.retain(|c| c.is_ascii_digit());
            text.truncate(4);
        }
        winui::etched_h(&p, o.x + 14.0, o.y + 134.0, W - 28.0);
    }

    fn watching(&self) -> WatchSettings {
        let was = WatchSettings::default();
        let number = |s: &str, none: u32| s.parse().ok().filter(|n| *n > 0).unwrap_or(none);
        WatchSettings {
            after: self.after,
            days: number(&self.days, was.days),
            most_gb: number(&self.most, was.most_gb),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_box_is_the_usual_number() {
        let w = WatchSettings {
            after: After::Goes,
            days: 3,
            most_gb: 50,
        };
        let mut o = FilmOptions::new(&FilmSettings::default(), &w);
        assert_eq!(o.watching(), w);
        o.days.clear();
        o.most = "0".into();
        assert_eq!((o.watching().days, o.watching().most_gb), (14, 20));
    }

    #[test]
    fn the_short_key_is_told_from_the_long_one() {
        assert!(wrong(" 0123456789abcdef0123456789ABCDEF ").is_some());
        assert!(wrong("").is_none());
        assert!(wrong("eyJhbGciOiJIUzI1NiJ9.example.signature").is_none());
    }
}
