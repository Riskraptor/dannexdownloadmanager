//! A torrent's film in little: its picture, title and story in a details pane, of the torrents
//! found (Search: [`beside`], all in the picture's height) and of the download list ([`over`],
//! the story under the picture). A torrent that is no film, or whose film isn't known, takes no
//! room at all.

use egui::{Rect, Ui, pos2, vec2};
use mdm_films::{Details, Film, Size};

use super::card::{Card, Look, from_tmdb};
use super::draw::{self, lines};
use super::{Ask, Picture, picture};
use crate::winui;

const LINE: f32 = 15.0;
/// The picture's height, and its width.
const HIGH: f32 = 126.0;
const WIDE: f32 = 84.0;

/// Draws it at the top of `rc` (English), the story beside the picture: the height it took, and
/// its web page when that was pressed.
pub fn beside(card: &Card, ui: &mut Ui, rc: Rect, ask: Ask) -> (f32, Option<String>) {
    let (film, details) = match card.look(ask) {
        Look::Plain | Look::Unknown | Look::Failed => return (0.0, None),
        Look::Coming => {
            coming(ui, rc);
            return (HIGH, None);
        }
        Look::Here(film, details) => (film, details),
    };
    let p = ui.painter().clone();
    let left = rc.left() + WIDE + 12.0;
    let y = head(ui, &p, rc, &film, details.as_deref());
    // The story has the room left over the line saying whom it is from.
    let foot = rc.top() + HIGH - 3.0;
    let most = ((foot - y) / LINE).floor().max(0.0) as usize;
    let at = Rect::from_min_max(pos2(left, y), pos2(rc.right(), foot));
    story(ui, &p, at, told(&film, details.as_deref()), most);
    let pressed = from_tmdb(ui, &p, pos2(left, foot), "film-beside-page");
    (HIGH, pressed.then(|| film.page()))
}

/// [`beside`], with the story under the picture, in `most` lines at most.
pub fn over(card: &Card, ui: &mut Ui, rc: Rect, ask: Ask, most: usize) -> (f32, Option<String>) {
    let (film, details) = match card.look(ask) {
        Look::Plain | Look::Unknown | Look::Failed => return (0.0, None),
        Look::Coming => {
            coming(ui, rc);
            return (HIGH, None);
        }
        Look::Here(film, details) => (film, details),
    };
    let p = ui.painter().clone();
    head(ui, &p, rc, &film, details.as_deref());
    let left = rc.left() + WIDE + 12.0;
    let foot = pos2(left, rc.top() + HIGH - 3.0);
    let pressed = from_tmdb(ui, &p, foot, "film-over-page");
    let at = Rect::from_min_max(pos2(rc.left(), rc.top() + HIGH + 15.0), rc.max);
    let told = told(&film, details.as_deref());
    let n = story(ui, &p, at, told, most);
    let high = HIGH + LINE * n as f32 + if n > 0 { 6.0 } else { 0.0 };
    (high, pressed.then(|| film.page()))
}

/// Its story: its page's, which is English where the person's language has none.
fn told<'a>(film: &'a Film, details: Option<&'a Details>) -> &'a str {
    match details {
        Some(d) if film.story.is_empty() => &d.film.story,
        _ => &film.story,
    }
}

/// Its picture and text on their way, as bones.
fn coming(ui: &Ui, rc: Rect) {
    let on = crate::theme::colors().list;
    let Some(a) = crate::loading::shown(ui, ui.scope_id().with("film-beside"), true) else {
        return;
    };
    let left = rc.left() + WIDE + 12.0;
    let line = |k: f32, w: f32| {
        Rect::from_min_size(
            pos2(left, rc.top() + 4.0 + 17.0 * k),
            vec2((rc.right() - left) * w, 9.0),
        )
    };
    let poster = Rect::from_min_size(rc.min, vec2(WIDE, HIGH));
    let bones = [poster, line(0.0, 0.7), line(1.0, 0.4), line(3.0, 1.0)].map(winui::rect);
    crate::loading::bones(ui, ui.painter(), on, a, bones);
}

/// The picture at `rc`'s top, and beside it the title and the facts: where the next line goes.
fn head(ui: &Ui, p: &egui::Painter, rc: Rect, film: &Film, details: Option<&Details>) -> f32 {
    let on = crate::theme::colors().list;
    let poster = Rect::from_min_size(rc.min, vec2(WIDE, HIGH));
    let (left, right) = (poster.right() + 12.0, rc.right());
    let image = film
        .poster
        .as_deref()
        .map_or(Picture::None, |path| picture(path, Size::Poster));
    let waiting = image == Picture::Waiting;
    let id = ui.scope_id().with(("film-beside-poster", film.id));
    if !draw::poster(ui, p, poster, id, image, waiting, on) {
        p.rect_filled(winui::rect(poster), 6.0, crate::loading::bone_fill(on));
    }
    let mut y = rc.top() + 11.0;
    let bold = winui::tahoma_bold();
    for line in lines(p, &bold, &film.title, right - left, 2) {
        let line = crate::i18n::isolate(&line);
        winui::text_font(p, bold.clone(), left, y, &line, winui::TEXT());
        y += LINE;
    }
    let mut facts: Vec<String> = film.year.iter().map(u16::to_string).collect();
    let minutes = details.and_then(|d| d.minutes);
    facts.extend(minutes.map(draw::minutes));
    if !facts.is_empty() {
        let facts = facts.join(" \u{00b7} ");
        winui::text_fit(p, left, y, &facts, winui::MUTED(), right);
        y += LINE;
    }
    if film.marks >= 10 {
        winui::text_fit(p, left, y, &draw::mark(film), winui::MUTED(), right);
        y += LINE;
    }
    y + 3.0
}

/// `text` from the top of `rc` (its first line's baseline) in `most` lines at most, all of it
/// under the pointer when it was cut. How many lines it took.
fn story(ui: &Ui, p: &egui::Painter, rc: Rect, text: &str, most: usize) -> usize {
    let font = winui::tahoma();
    let whole = lines(p, &font, text, rc.width(), usize::MAX).len();
    let shown = lines(p, &font, text, rc.width(), most);
    let mut y = rc.top();
    for line in &shown {
        winui::text(p, rc.left(), y, &crate::i18n::isolate(line), winui::TEXT());
        y += LINE;
    }
    if whole > shown.len() {
        let at = Rect::from_min_max(pos2(rc.left(), rc.top() - LINE), pos2(rc.right(), y - LINE));
        winui::full_on_hover(ui, winui::rect(at), "film-beside-story", text);
    }
    shown.len()
}
