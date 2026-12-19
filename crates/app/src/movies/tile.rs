//! A film in a row: its poster, its title, and a line (its year, its length or its kind).

use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use mdm_films::{Kind, Size};

use super::rows::One;
use super::words;
use crate::films::draw::{self, lines};
use crate::films::{self, Answer, Picture};
use crate::winui;

/// Under a poster: its title and its line.
pub const TEXT_H: f32 = 44.0;
/// The narrowest a poster gets (more of them fit a wider window).
const MIN: f32 = 124.0;
pub const GAP: f32 = 14.0;

/// How many posters fit side by side in `room`, and their width.
pub fn fit(room: f32) -> (usize, f32) {
    let n = (((room + GAP) / (MIN + GAP)).floor() as usize).max(2);
    let w = (room - GAP * (n as f32 - 1.0)) / n as f32;
    (n, w.floor().max(40.0))
}

/// A poster's height with its text.
pub fn height(w: f32) -> f32 {
    (w * 1.5).round() + TEXT_H
}

/// A film's poster. `asks`: TMDB may be asked for it; else, and when it has none, a free film's
/// is the Internet Archive's picture.
pub fn poster(one: &One, asks: bool, size: Size) -> Picture {
    let path = match (one, one.film()) {
        (One::Found(all, i), _) => all.get(*i).and_then(|f| f.poster.clone()),
        (_, Some((kind, id))) if asks => match films::details(kind, id, true) {
            Answer::Waiting => return Picture::Waiting,
            Answer::Ready(d) => d.film.poster.clone(),
            _ => None,
        },
        _ => None,
    };
    match (path, one.free()) {
        (Some(p), _) if asks => films::picture(&p, size),
        (_, Some(f)) => films::picture_at(f.picture()),
        _ => Picture::None,
    }
}

/// Draws `one`'s poster in `rc` (English): its picture, or a card with its title on it.
pub fn picture(ui: &Ui, p: &egui::Painter, rc: Rect, one: &One, asks: bool, size: Size) {
    let on = crate::theme::colors().list;
    let picture = poster(one, asks, size);
    let waiting = picture == Picture::Waiting;
    let id = egui::Id::unique(("movie-poster", one.film(), one.title(), size as u8));
    if !draw::poster(ui, p, rc, id, picture, waiting, on) {
        card(p, rc, one.title(), one.year());
    }
}

/// What stands for a poster there is none of: the title, as a book without a jacket has it.
fn card(p: &egui::Painter, rc: Rect, title: &str, year: Option<u16>) {
    let c = crate::theme::colors();
    let on_screen = winui::rect(rc);
    p.rect_filled(on_screen, 6.0, crate::loading::bone_fill(c.list));
    let band = Rect::from_min_size(
        rc.min + vec2(12.0, 14.0),
        vec2(28.0_f32.min(rc.width() - 24.0), 3.0),
    );
    p.rect_filled(winui::rect(band), 1.5, winui::accent());
    let bold = winui::tahoma_bold();
    let mut y = band.bottom() + 22.0;
    let room = (((rc.bottom() - 30.0 - y) / 16.0).floor().max(1.0)) as usize;
    for line in lines(p, &bold, title, rc.width() - 24.0, room.min(6)) {
        let line = crate::i18n::isolate(&line);
        winui::text_font(p, bold.clone(), rc.left() + 12.0, y, &line, c.text);
        y += 16.0;
    }
    if let Some(year) = year {
        let y = rc.bottom() - 12.0;
        winui::text(p, rc.left() + 12.0, y, &year.to_string(), c.muted);
    }
}

/// A film as a row's `n`th tile at `rc` (English). `mark`: one anyone may share says so.
pub fn tile(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    one: &One,
    n: usize,
    mark: bool,
    asks: bool,
) -> Told {
    let c = crate::theme::colors();
    let pic = Rect::from_min_max(rc.min, pos2(rc.right(), rc.bottom() - TEXT_H));
    let screen = winui::rect(rc);
    let resp = ui.interact(
        screen,
        ui.scope_id().with(("movie-tile", n)),
        Sense::click(),
    );
    let line = line(one);
    let said = format!("{}, {line}", one.title());
    winui::expose(&resp, egui::Role::Button, &said, true, None);
    picture(ui, p, pic, one, asks, Size::Poster);
    let edge = if resp.hovered() || resp.has_focus() {
        Stroke::new(2.0, winui::accent())
    } else {
        Stroke::new(1.0, c.list_frame.gamma_multiply(0.6))
    };
    p.rect_stroke(winui::rect(pic), 6.0, edge, StrokeKind::Inside);
    if mark && one.free().is_some() {
        free_mark(p, pic);
    }
    if let One::Going(g) = one
        && g.of.how.percent > 0
    {
        crate::library::tile::progress_bar(p, pic, f32::from(g.of.how.percent) / 100.0);
    }
    let font = winui::tahoma();
    let title = winui::ellipsize(p, &font, one.title(), rc.width());
    if title != one.title() {
        let at = Rect::from_min_size(pos2(rc.left(), pic.bottom() + 6.0), vec2(rc.width(), 16.0));
        winui::full_on_hover(ui, winui::rect(at), ("movie-title", n), one.title());
    }
    let title = crate::i18n::isolate(&title);
    winui::text_font(
        p,
        font.clone(),
        rc.left(),
        pic.bottom() + 18.0,
        &title,
        c.text,
    );
    let line = winui::ellipsize(p, &font, &line, rc.width());
    winui::text_font(p, font, rc.left(), pic.bottom() + 35.0, &line, c.muted);
    Told {
        opened: resp.clicked(),
        menu: resp
            .secondary_clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten(),
    }
}

/// What a tile's clicks ask.
pub struct Told {
    pub opened: bool,
    /// Its menu, at this place.
    pub menu: Option<egui::Pos2>,
}

/// "1922 · 1 h 34 min", "2010 · Series"; one to go on with: "43% · 1.20 GB".
fn line(one: &One) -> String {
    let mut out = Vec::new();
    if let One::Going(g) = one {
        if g.of.how.percent > 0 {
            out.push(crate::i18n::percent(f64::from(g.of.how.percent) / 100.0, 0));
        }
        out.push(crate::model::size(g.of.size));
        return out.join("  \u{00b7}  ");
    }
    out.extend(one.year().map(|y| y.to_string()));
    match (one.free(), one.film()) {
        (Some(f), _) if f.minutes > 0 => out.push(draw::minutes(f.minutes)),
        (_, Some((Kind::Series, _))) => {
            // i18n: Movies: under a title: it is a TV series
            out.push(crate::i18n::t("Series").to_owned());
        }
        // i18n: Watch later: under a title: it was saved from a torrent
        (_, None) => out.push(crate::i18n::t("Torrent").to_owned()),
        _ => {}
    }
    out.join("  \u{00b7}  ")
}

/// "Free" in a corner of a poster.
fn free_mark(p: &egui::Painter, pic: Rect) {
    let font = winui::tahoma_bold();
    let s = words::free();
    let w = winui::text_width_font(p, font.clone(), s) + 12.0;
    let rc = Rect::from_min_size(pic.min + vec2(8.0, 8.0), vec2(w, 18.0));
    p.rect_filled(winui::rect(rc), 4.0, Color32::from_black_alpha(190));
    let baseline = winui::baseline_in(rc.top(), rc.height());
    winui::text_font(p, font, rc.left() + 6.0, baseline, s, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posters_fill_the_room_whatever_it_is() {
        for room in [260.0, 400.0, 733.0, 1200.0, 2600.0_f32] {
            let (n, w) = fit(room);
            let used = n as f32 * w + (n as f32 - 1.0) * GAP;
            assert!(
                used <= room && used > room - n as f32 - 1.0,
                "{room}: {n} of {w}"
            );
        }
        assert!(fit(50.0).1 >= 40.0);
    }
}
