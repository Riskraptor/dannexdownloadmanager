//! A show's page and an album's: its top (its picture, name, what it holds and its play
//! button: "Resume S01E03", "Play S01E04", "Play"), a season's heading, an episode's row (its
//! frame, title, how far along or watched) and a track's row (its number, the play mark under
//! the pointer).

use egui::{Painter, Rect, Sense, Ui, pos2, vec2};

use crate::winui;

use super::layout::{self, Page};
use super::media::What;
use super::menu::LibCmd;
use super::shelves::Snapshot;
use super::thumbs::Thumbs;
use super::tile::{self, Look};
use super::view::Clicked;
use super::words;

/// The top of a show's or album's page; its play button's command when pressed.
pub fn hero(
    ui: &mut Ui,
    p: &Painter,
    area: Rect,
    snap: &Snapshot,
    thumbs: &mut Thumbs,
    page: &Page,
) -> Option<LibCmd> {
    let c = crate::theme::colors();
    // What it shows: its picture's file, name, line and button.
    let (pic_at, name, line, button) = match page {
        Page::Show(key) => {
            let s = snap.shelves.series.iter().find(|s| &s.key == key)?;
            let first = s.seasons.first().and_then(|x| x.episodes.first()).copied();
            let at = s.next.or(first)?;
            let mut parts = vec![words::seasons(s.seasons.len()), words::episodes(s.episodes)];
            if s.watched > 0 {
                parts.push(words::watched_count(s.watched));
            }
            let button = s.next.map(|n| {
                let m = &snap.media[n];
                let code = match m.what {
                    What::Episode {
                        season,
                        episode,
                        last,
                        ..
                    } => words::episode_code(season, episode, last),
                    _ => String::new(),
                };
                (words::play_episode(&code, snap.place(m).is_some()), m.id)
            });
            (at, s.name.clone(), parts.join(" \u{00b7} "), button)
        }
        Page::Album(folder) => {
            let a = snap.shelves.albums.iter().find(|a| &a.folder == folder)?;
            let at = *a.tracks.first()?;
            let button = Some((words::play().to_owned(), snap.media[at].id));
            (at, a.name.clone(), words::tracks(a.tracks.len()), button)
        }
        _ => return None,
    };
    let m = &snap.media[pic_at];
    let square = !m.video;
    let (pw, ph) = if square {
        (160.0, 160.0)
    } else {
        (256.0, 144.0)
    };
    let pic = Rect::from_min_size(pos2(area.left(), area.top() + 6.0), vec2(pw, ph));
    let thumb = thumbs.picture(ui, m);
    let file = m.name();
    tile::picture(
        ui,
        p,
        winui::rect(pic),
        &Look {
            texture: thumb.texture,
            file: &file,
            progress: None,
            watched: false,
            hovered: false,
            waiting: thumb.waiting,
            shown: thumb.shown,
            starting: false,
        },
    );
    let x = pic.right() + 20.0;
    let room = (area.right() - x).max(40.0);
    let title_font = winui::tahoma_title();
    let shown = winui::ellipsize(p, &title_font, &name, room);
    winui::text_font(p, title_font, x, area.top() + 34.0, &shown, c.text);
    let font = winui::tahoma();
    let line = winui::ellipsize(p, &font, &line, room);
    winui::text_font(p, font.clone(), x, area.top() + 58.0, &line, c.muted);
    let (label, id) = button?;
    let w = winui::text_width_font(p, font, &label) + 44.0;
    let rc = Rect::from_min_size(pos2(x, area.top() + 78.0), vec2(w, 30.0));
    play_button(ui, p, rc, &label).then_some(LibCmd::Play(id))
}

/// An accent button with a play mark before its label (English `rc`); true when clicked.
fn play_button(ui: &mut Ui, p: &Painter, rc: Rect, label: &str) -> bool {
    let c = crate::theme::colors();
    let screen = winui::rect(rc);
    let resp = ui.interact(
        screen,
        egui::Id::unique("library-hero-play"),
        Sense::click(),
    );
    winui::expose(&resp, egui::Role::Button, label, true, None);
    let fill = if resp.is_pointer_button_down_on() {
        c.button_accent_pressed
    } else if resp.hovered() {
        c.button_accent_hot
    } else {
        c.button_accent
    };
    p.rect_filled(screen, 15.0, fill);
    let ink = c.button_accent_text;
    let mark = winui::mx(rc.left() + 18.0);
    tile::triangle(p, pos2(mark, rc.center().y), 5.0, ink);
    let baseline = winui::baseline_in(rc.top(), rc.height());
    winui::text_font(p, winui::tahoma(), rc.left() + 30.0, baseline, label, ink);
    resp.clicked()
}

/// A season's heading in a show's page.
pub fn season_heading(p: &Painter, area: Rect, n: u32) {
    let c = crate::theme::colors();
    winui::text_font(
        p,
        winui::tahoma_bold(),
        area.left(),
        area.top() + 26.0,
        &words::season(n),
        c.text,
    );
}

/// The hover fill of a row (English `rc`), its response.
fn row_response(ui: &mut Ui, p: &Painter, rc: Rect, id: egui::Id, label: &str) -> egui::Response {
    let c = crate::theme::colors();
    let screen = winui::rect(rc);
    let resp = ui.interact(screen, id, Sense::click());
    winui::expose(&resp, egui::Role::Button, label, true, None);
    if resp.is_pointer_button_down_on() {
        p.rect_filled(screen, 6.0, c.subtle_pressed);
    } else if resp.hovered() {
        p.rect_filled(screen, 6.0, c.subtle_hot);
    }
    resp
}

fn clicked(resp: &egui::Response) -> Option<Clicked> {
    if resp.clicked() {
        return Some(Clicked::Play);
    }
    if resp.secondary_clicked() {
        return resp.interact_pointer_pos().map(Clicked::Menu);
    }
    None
}

/// An episode's row: its frame (how far along, watched), its title and line.
#[allow(clippy::too_many_arguments)]
pub fn episode(
    ui: &mut Ui,
    p: &Painter,
    area: Rect,
    snap: &Snapshot,
    thumbs: &mut Thumbs,
    at: usize,
    id: egui::Id,
) -> Option<Clicked> {
    let c = crate::theme::colors();
    let m = &snap.media[at];
    let rc = Rect::from_min_size(area.min, vec2(area.width(), layout::EPISODE_H - 6.0));
    let title = match &m.what {
        What::Episode { title: Some(t), .. } => t.clone(),
        _ => m
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let line = words::subtitle(snap, m, thumbs.duration(m));
    let resp = row_response(ui, p, rc, id, &format!("{title}, {line}"));
    let pic = Rect::from_min_size(pos2(rc.left() + 6.0, rc.top() + 6.0), vec2(114.0, 64.0));
    let thumb = thumbs.picture(ui, m);
    let file = m.name();
    tile::picture(
        ui,
        p,
        winui::rect(pic),
        &Look {
            texture: thumb.texture,
            file: &file,
            progress: snap.progress(m),
            watched: snap.watched(m),
            hovered: resp.hovered(),
            waiting: thumb.waiting,
            shown: thumb.shown,
            starting: crate::app::player::starting(m.item),
        },
    );
    let x = pic.right() + 14.0;
    let room = (rc.right() - x - 8.0).max(40.0);
    let font = winui::tahoma();
    let title = winui::ellipsize(p, &font, &title, room);
    winui::text_font(p, font.clone(), x, rc.top() + 30.0, &title, c.text);
    let line = winui::ellipsize(p, &font, &line, room);
    winui::text_font(p, font, x, rc.top() + 48.0, &line, c.muted);
    clicked(&resp)
}

/// A track's row: its number (the play mark under the pointer), its title, its length.
#[allow(clippy::too_many_arguments)]
pub fn track(
    ui: &mut Ui,
    p: &Painter,
    area: Rect,
    snap: &Snapshot,
    thumbs: &mut Thumbs,
    at: usize,
    number: usize,
    id: egui::Id,
) -> Option<Clicked> {
    let c = crate::theme::colors();
    let m = &snap.media[at];
    let rc = Rect::from_min_size(area.min, vec2(area.width(), layout::TRACK_H - 2.0));
    let title = m.title().to_owned();
    let resp = row_response(ui, p, rc, id, &title);
    let baseline = winui::baseline_in(rc.top(), rc.height());
    if resp.hovered() {
        tile::triangle(
            p,
            pos2(winui::mx(rc.left() + 20.0), rc.center().y),
            5.0,
            c.text,
        );
    } else {
        let n = crate::i18n::integer(number as u64);
        let w = winui::text_width(p, &n);
        winui::text(p, rc.left() + 28.0 - w, baseline, &n, c.muted);
    }
    let font = winui::tahoma();
    let right = match thumbs.duration(m) {
        Some(d) => {
            let len = words::length(d);
            let (drawn, _) = winui::text_right(p, rc.right() - 10.0, baseline, &len, c.muted);
            drawn.width() + 20.0
        }
        None => 10.0,
    };
    let room = (rc.width() - 44.0 - right).max(40.0);
    let title = winui::ellipsize(p, &font, &title, room);
    winui::text_font(p, font, rc.left() + 44.0, baseline, &title, c.text);
    clicked(&resp)
}
