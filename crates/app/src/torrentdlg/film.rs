//! What the torrent is, beside its files (`crate::films::Card`): its picture, its title and
//! year, its story, in a column of its own the window grows by once there is a torrent. Its main
//! file is the list's chosen row at first.

use super::*;
use crate::films::{Ask, Card, FilmSettings, Pressed, WIDTH, What as About};
use crate::movies::{Entry, Later, What as Saved};

/// The window's margins beside the card: after the files, and at its right end.
const MARGINS: f32 = 16.0;
/// The narrowest card, on a screen too narrow for the files and a whole one beside them (1024
/// wide, or a large interface size).
const NARROWEST: f32 = 200.0;

/// The card's width in a window that may be `room` wide.
fn card_in(room: f32) -> f32 {
    (room - W - MARGINS).clamp(NARROWEST, WIDTH)
}

impl TorrentDialog {
    /// The window's client width: its files', and the card's beside them once there is (or is
    /// about to be) a torrent.
    pub(super) fn width(&self, ctx: &egui::Context) -> f32 {
        if self.meta.is_some() || self.lookup.is_some() {
            let whole = [W + WIDTH + MARGINS, self.height()];
            let [room, _] = crate::dialogs::shown_size(ctx, whole);
            W + card_in(room) + MARGINS
        } else {
            W
        }
    }

    /// The file list came: what the torrent is, from its names; its main file's row chosen.
    pub(super) fn know(&mut self, meta: &Meta) {
        let card = Card::of(&meta.name, &meta.files, meta.private);
        let main = card.about().main;
        self.rows.selected = main.and_then(|f| {
            super::tree::visible_rows(&self.tree, &self.open)
                .iter()
                .position(|n| self.tree[*n].file == Some(f))
        });
        self.card = Some(card);
    }

    /// Draws the column (before the files: a right-to-left window mirrors both).
    pub(super) fn film(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        films: &mut FilmSettings,
        later: &mut Later,
    ) {
        let rc = Rect::from_min_max(
            pos2(o.x + W + 2.0, o.y + 11.0),
            pos2(
                o.x + self.width(ui.ctx()) - MARGINS + 2.0,
                o.y + self.height() - 12.0,
            ),
        );
        self.series = self.card.as_ref().and_then(|c| c.series(films.ask));
        let Some(card) = &mut self.card else {
            if self.lookup.is_some()
                && let Some(a) =
                    crate::loading::shown(ui, egui::Id::unique("torrent-film-coming"), true)
            {
                let at = crate::films::poster_in(rc);
                let line = |k: f32, w: f32| {
                    Rect::from_min_size(
                        pos2(rc.left(), at.bottom() + 12.0 + 16.0 * k),
                        vec2(rc.width() * w, 10.0),
                    )
                };
                let bones = [at, line(0.0, 0.8), line(1.0, 0.5)].map(winui::rect);
                crate::loading::bones(ui, ui.painter(), winui::BG(), a, bones);
            }
            return;
        };
        match card.draw(ui, rc, films.ask) {
            Some(Pressed::Always) => films.ask = Ask::Always,
            Some(Pressed::Never) => films.ask = Ask::Never,
            Some(Pressed::Open(page)) => crate::launch::open(page),
            None => {}
        }
        let about = card.about();
        let title = about.title.clone();
        let year = about.year;
        let watched = !matches!(about.what, About::Music | About::Other);
        if watched && let Some(what) = self.as_later() {
            // Beside the trailer, over the foot (`Card::story`).
            let there = later.has(&what);
            let label = if there {
                "Remove from Watch later"
            } else {
                "Watch later"
            };
            let p = ui.painter().clone();
            let x = rc.right() - winui::text_width(&p, crate::i18n::t(label));
            if winui::link(ui, &p, x, rc.bottom() - 21.0, label, "torrent-later") {
                later.toggle(Entry {
                    what,
                    title,
                    year,
                    added: crate::library::unix_now(),
                });
            }
        }
    }

    /// As Watch later keeps it: by a link that finds it again without this window. None: a
    /// private torrent from a file (only that file's trackers know it).
    fn as_later(&self) -> Option<Saved> {
        let meta = self.meta.as_ref()?;
        let source = self.source.trim();
        let web = source.starts_with("http://") || source.starts_with("https://");
        let link = if web || Source::magnet(source).is_some() {
            source.to_owned()
        } else if meta.private {
            return None;
        } else {
            let hash = mdm_search::Id::from_hex(&meta.info_hash)?;
            crate::search::magnet(&hash, &meta.name)
        };
        Some(Saved::Torrent {
            hash: meta.info_hash.clone(),
            link,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a screen 1024 wide the whole window is shown: the card is narrower, not cut off.
    #[test]
    fn the_card_gives_way_to_a_narrow_screen() {
        assert_eq!(card_in(4000.0), WIDTH);
        let shown = 1008.0;
        assert_eq!(W + card_in(shown) + MARGINS, shown);
        // Narrower still: the rest scrolls.
        assert_eq!(card_in(800.0), NARROWEST);
    }
}
