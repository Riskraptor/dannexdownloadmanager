//! What the torrent's card and the Movies page draw the same way: a film's picture as it comes,
//! its length in words, text in lines.

use egui::{Color32, Id, Rect, Ui, pos2};

use super::Picture;
use crate::winui;

/// A film's picture in `rc` (English), on a page coloured `on`: its bone while it is on its way,
/// then faded in. False when there is none: the caller draws what stands for it.
pub fn poster(
    ui: &Ui,
    p: &egui::Painter,
    rc: Rect,
    id: Id,
    picture: Picture,
    waiting: bool,
    on: Color32,
) -> bool {
    let on_screen = winui::rect(rc);
    match picture {
        Picture::Ready(texture, size) => {
            let a = crate::loading::arrived(ui, id, true);
            if a < 1.0 {
                p.rect_filled(on_screen, 6.0, crate::loading::bone_fill(on));
            }
            let tint = Color32::from_white_alpha((a * 255.0).round() as u8);
            p.add(
                egui::epaint::RectShape::filled(on_screen, 6.0, tint)
                    .with_texture(texture, cover(size, rc.size())),
            );
            true
        }
        _ if waiting => {
            crate::loading::arrived(ui, id, false);
            if let Some(a) = crate::loading::shown(ui, id, true) {
                crate::loading::bones(ui, p, on, a, [on_screen]);
            }
            true
        }
        _ => false,
    }
}

/// Its name, never translated.
pub const TMDB: &str = "The Movie Database";

/// "2 h 5 min", "47 min".
pub fn minutes(m: u16) -> String {
    crate::library::words::length(f64::from(m) * 60.0)
}

/// The part of a picture `of` this size that fills `room` without being stretched: its middle.
pub fn cover(of: egui::Vec2, room: egui::Vec2) -> Rect {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if of.x <= 0.0 || of.y <= 0.0 || room.x <= 0.0 || room.y <= 0.0 {
        return whole;
    }
    let (wide, want) = (of.x / of.y, room.x / room.y);
    if wide > want {
        let w = want / wide;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = wide / want;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

/// `s` in lines no wider than `room`, `max` at most: the last one then ends in "...".
pub fn lines(
    p: &egui::Painter,
    font: &egui::FontId,
    s: &str,
    room: f32,
    max: usize,
) -> Vec<String> {
    let fits = |t: &str| winui::text_width_font(p, font.clone(), t.trim_end()) <= room;
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in s.split_inclusive(|c: char| c.is_whitespace()) {
        if fits(&format!("{line}{word}")) {
            line.push_str(word);
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        // Wider than a line by itself (Chinese, a long name): between characters.
        for c in word.chars() {
            line.push(c);
            if !fits(&line) && line.chars().count() > 1 {
                line.pop();
                out.push(std::mem::take(&mut line));
                line.push(c);
            }
        }
    }
    if !line.trim().is_empty() {
        out.push(line);
    }
    if out.len() > max {
        let rest = out.split_off(max.saturating_sub(1)).concat();
        if max > 0 {
            out.push(winui::ellipsize(p, font, rest.trim_end(), room));
        }
    }
    out.iter().map(|l| l.trim_end().to_owned()).collect()
}

/// "7.9 of 10  (1,234 votes)".
pub fn mark(f: &mdm_films::Film) -> String {
    crate::i18n::fmt(
        // i18n: people's mark for a film: {mark} of 10, {votes} = "1,234 votes"
        crate::i18n::t("{mark} of 10  ({votes})"),
        &[
            ("mark", &crate::i18n::decimal(f64::from(f.mark), 1)),
            (
                "votes",
                &crate::i18n::tn(u64::from(f.marks), "{n} vote", "{n} votes"),
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use egui::vec2;

    use super::*;

    #[test]
    fn a_picture_fills_its_place_without_being_stretched() {
        let r = cover(vec2(1000.0, 1000.0), vec2(100.0, 200.0));
        assert!((r.width() - 0.5).abs() < 1e-5 && (r.height() - 1.0).abs() < 1e-5);
        assert!((r.center().x - 0.5).abs() < 1e-5);
        let r = cover(vec2(500.0, 1000.0), vec2(200.0, 200.0));
        assert!((r.width() - 1.0).abs() < 1e-5 && (r.height() - 0.5).abs() < 1e-5);
        assert_eq!(cover(vec2(0.0, 0.0), vec2(1.0, 1.0)).width(), 1.0);
    }
}
