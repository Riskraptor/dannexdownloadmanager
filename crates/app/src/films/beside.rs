//! A torrent's film in little: its picture, title and story in the details pane of the torrents
//! found (Search). Until the person asks for it there is one line to ask with; a torrent that is
//! no film, or whose film isn't known, takes no room at all.

use egui::{Rect, Ui, pos2, vec2};

use super::card::{Card, Look, Pressed};
use super::draw::{self, TMDB, lines};
use super::{Ask, Picture, picture};
use crate::winui;
use mdm_films::Size;

const LINE: f32 = 15.0;
/// The picture's, and so the card's, height.
const HIGH: f32 = 126.0;
const WIDE: f32 = 84.0;

/// Draws it at the top of `rc` (English): the height it took, and what was pressed.
pub fn beside(card: &mut Card, ui: &mut Ui, rc: Rect, ask: Ask) -> (f32, Option<Pressed>) {
    let p = ui.painter().clone();
    let on = crate::theme::colors().list;
    let look = card.look(ask);
    let poster = Rect::from_min_size(rc.min, vec2(WIDE, HIGH));
    let (left, right) = (poster.right() + 12.0, rc.right());
    match &look {
        Look::Plain | Look::Unknown | Look::Failed => (0.0, None),
        Look::Question => {
            // i18n: Search: link in a film's details pane: shows its picture and story, once asked for
            let show = crate::i18n::mark("Show its picture and story");
            let y = rc.top() + 13.0;
            let at = Rect::from_min_max(
                pos2(rc.left(), y - 13.0),
                pos2(
                    rc.left() + winui::text_width(&p, crate::i18n::t(show)),
                    y + 5.0,
                ),
            );
            let pressed = winui::link(ui, &p, rc.left(), y, show, "film-beside-show");
            let sent = crate::i18n::fmt(
                // i18n: tooltip of "Show its picture and story": exactly what is sent; {name} = The Movie Database
                crate::i18n::t(
                    "DDM asks {name} for this title and year. Nothing else about the torrent is sent.",
                ),
                &[("name", TMDB)],
            );
            winui::full_on_hover(ui, winui::rect(at), "film-beside-sent", &sent);
            if pressed {
                card.show();
                ui.ctx().request_repaint();
            }
            (20.0, None)
        }
        Look::Coming => {
            if let Some(a) = crate::loading::shown(ui, ui.scope_id().with("film-beside"), true) {
                let line = |k: f32, w: f32| {
                    Rect::from_min_size(
                        pos2(left, rc.top() + 4.0 + 17.0 * k),
                        vec2((right - left) * w, 9.0),
                    )
                };
                let bones =
                    [poster, line(0.0, 0.7), line(1.0, 0.4), line(3.0, 1.0)].map(winui::rect);
                crate::loading::bones(ui, &p, on, a, bones);
            }
            (HIGH, None)
        }
        Look::Here(film, details) => {
            let image = film
                .poster
                .as_deref()
                .map_or(Picture::None, |path| picture(path, Size::Poster));
            let waiting = image == Picture::Waiting;
            let id = ui.scope_id().with("film-beside-poster");
            if !draw::poster(ui, &p, poster, id, image, waiting, on) {
                p.rect_filled(winui::rect(poster), 6.0, crate::loading::bone_fill(on));
            }
            let mut y = rc.top() + 11.0;
            let bold = winui::tahoma_bold();
            for line in lines(&p, &bold, &film.title, right - left, 2) {
                let line = crate::i18n::isolate(&line);
                winui::text_font(&p, bold.clone(), left, y, &line, winui::TEXT());
                y += LINE;
            }
            let mut facts: Vec<String> = film.year.iter().map(u16::to_string).collect();
            let minutes = details.as_ref().and_then(|d| d.minutes);
            facts.extend(minutes.filter(|m| *m > 0).map(draw::minutes));
            if film.marks >= 10 {
                facts.push(draw::mark(film));
            }
            winui::text_fit(
                &p,
                left,
                y,
                &facts.join(" \u{00b7} "),
                winui::MUTED(),
                right,
            );
            y += LINE + 3.0;

            // The story has the room left over the line saying whom it is from.
            let foot = rc.top() + HIGH - 3.0;
            let room = ((foot - y) / LINE).floor().max(0.0) as usize;
            let font = winui::tahoma();
            let whole = lines(&p, &font, &film.story, right - left, usize::MAX);
            let shown = lines(&p, &font, &film.story, right - left, room);
            let top = y;
            for line in &shown {
                winui::text(&p, left, y, &crate::i18n::isolate(line), winui::TEXT());
                y += LINE;
            }
            if whole.len() > shown.len() {
                let at = Rect::from_min_max(pos2(left, top - LINE), pos2(right, y - LINE));
                winui::full_on_hover(ui, winui::rect(at), "film-beside-story", &film.story);
            }
            let from = crate::i18n::fmt(crate::i18n::t("From {name}"), &[("name", TMDB)]);
            let pressed = winui::link(ui, &p, left, foot, &from, "film-beside-page");
            (HIGH, pressed.then(|| Pressed::Open(film.page())))
        }
    }
}
