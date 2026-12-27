//! The Movies page in the list's place: its header (the search box, the kinds, Watch later; on
//! another page, the way back), and the page under it, scrolled, only what is in view drawn (and
//! only those films' pictures asked for). Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Ui, pos2, vec2};
use mdm_films::{Genre, Kind, free_film, named};

use super::film;
use super::later::Later;
use super::rows::{self, Has, One, Page, Row};
use super::tile::{self, GAP};
use super::{MovieCmd, With, words};
use crate::chrome::{MenuEntry, MenuKind, PopupResult};
use crate::films::{self, Ask};
use crate::winui;

pub const PAD: f32 = 16.0;
const HEADER_H: f32 = 46.0;
const ROW_H: f32 = 23.0;
const HEADING_H: f32 = 40.0;
const NOTE_H: f32 = 76.0;

/// TMDB is asked once the typing has rested this long.
const REST: Duration = Duration::from_millis(350);

/// The most films a row's own page shows (more is for the search box).
const MOST: usize = 5000;

#[derive(Default)]
pub struct ViewState {
    page: Page,
    /// The pages left for this one, and how far each was scrolled.
    history: Vec<(Page, f32)>,
    scroll: f32,
    glide: winui::WheelGlide,
    words: String,
    typed: Option<Instant>,
    /// The words TMDB is asked for.
    asked: String,
    /// The words found last, to start at the top when they change.
    shown: String,
    menu: Option<(One, Pos2, u64)>,
    serial: u64,
    /// The film's page: its seasons unfolded.
    pub film: film::State,
    /// Its height when it was last drawn (what it can scroll).
    tall: f32,
}

impl ViewState {
    fn go(&mut self, page: Page) {
        if page != self.page {
            let was = std::mem::replace(&mut self.page, page);
            self.history.push((was, self.scroll));
            self.top();
            self.film = film::State::default();
        }
    }

    fn back(&mut self) {
        let (page, scroll) = self.history.pop().unwrap_or_default();
        self.page = page;
        self.film = film::State::default();
        self.scroll = scroll;
        self.glide.stop(scroll);
        // Until it is drawn again: room enough to stay where it was.
        self.tall = f32::INFINITY;
    }

    fn top(&mut self) {
        self.scroll = 0.0;
        self.glide.stop(0.0);
    }

    pub fn show_page(&mut self, tab: &str) {
        let id = |s: &str| s.parse().ok();
        let known = |kind, id, title: &str| {
            Page::Film(One::Saved(super::Entry {
                what: super::What::Film { id, kind },
                title: title.to_owned(),
                year: None,
                added: 0,
                private: None,
            }))
        };
        match tab.split_once(':') {
            Some(("film", n)) => {
                if let Some(id) = id(n) {
                    self.go(match free_film(id) {
                        Some(f) => Page::Film(One::Free(f)),
                        None => known(Kind::Film, id, ""),
                    });
                }
            }
            Some(("series", n)) => {
                if let Some(id) = id(n) {
                    self.go(known(Kind::Series, id, ""));
                }
            }
            Some(("find", words)) => {
                // Its box is on the first page.
                self.go(Page::default());
                words.clone_into(&mut self.words);
                self.typed = Some(Instant::now());
            }
            _ => match tab {
                "later" => self.go(Page::Row(Row::Later)),
                "free" => self.go(Page::Row(Row::Free(None))),
                _ => {}
            },
        }
    }
}

/// A piece of a page, one under another.
enum Block {
    Heading(String, Option<Page>),
    /// Films side by side (their first one's number in the page, for their ids).
    Films(Vec<One>, usize),
    /// Films on their way.
    Coming,
    Note(String, String),
}

/// Draw the page in `rect` (English) and take its clicks.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    st: &mut ViewState,
    later: &mut Later,
    with: &With,
) -> Option<MovieCmd> {
    let ctx = ui.ctx().clone();
    let c = crate::theme::colors();
    ui.painter().rect_filled(winui::rect(rect), 0.0, c.list);
    let mut asked = None;
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
    if bar(ui, header, st, later) {
        asked = Some(MovieCmd::Settings);
    }

    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
    let bar_w = crate::scrollbar::THICK;
    let content = Rect::from_min_max(
        pos2(body.left() + PAD, body.top()),
        pos2(body.right() - bar_w - PAD, body.bottom()),
    );
    let asks = with.ask != Ask::Never && films::ready();
    let screen_body = winui::rect(body);
    let p = ui.painter().with_clip_rect(screen_body);
    let free_to_scroll = st.menu.is_none() && ui.rect_contains_pointer(screen_body);

    let total = if let Page::Film(one) = &st.page {
        let one = one.clone();
        let top = body.top() - st.scroll;
        let area = Rect::from_min_max(
            pos2(content.left(), top),
            pos2(content.right(), body.bottom()),
        );
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(screen_body));
        inner.set_clip_rect(screen_body);
        let view = body.height();
        let (h, cmd) = film::show(
            &mut inner,
            &p,
            area,
            view,
            &one,
            &mut st.film,
            later,
            with,
            asks,
        );
        asked = cmd.or(asked);
        h
    } else {
        let (cols, w) = tile::fit(content.width());
        let blocks = blocks(st, later, asks, cols);
        let h = |b: &Block| match b {
            Block::Heading(..) => HEADING_H,
            Block::Films(..) | Block::Coming => tile::height(w) + GAP,
            Block::Note(..) => NOTE_H,
        };
        let total = blocks.iter().map(h).sum::<f32>() + 2.0 * PAD;
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(screen_body));
        inner.set_clip_rect(screen_body);
        let mark = !matches!(st.page, Page::Row(Row::Free(_)));
        let mut y = body.top() + PAD - st.scroll;
        let (mut open, mut menu) = (None, None);
        for (k, b) in blocks.iter().enumerate() {
            let top = y;
            y += h(b);
            if y < body.top() || top > body.bottom() {
                continue;
            }
            let area = Rect::from_min_size(pos2(content.left(), top), vec2(content.width(), h(b)));
            match b {
                Block::Heading(title, more) => {
                    if heading(&mut inner, &p, area, title, more.is_some(), k) {
                        open.clone_from(more);
                    }
                }
                Block::Films(films, first) => {
                    for (i, one) in films.iter().enumerate() {
                        let x = area.left() + i as f32 * (w + GAP);
                        let rc = Rect::from_min_size(pos2(x, top), vec2(w, tile::height(w)));
                        let told = tile::tile(&mut inner, &p, rc, one, first + i, mark, asks);
                        if told.opened {
                            open = Some(Page::Film(one.clone()));
                        }
                        if let Some(at) = told.menu {
                            menu = Some((one.clone(), at));
                        }
                    }
                }
                Block::Coming => coming(&inner, &p, area, cols, w, k),
                Block::Note(title, why) => {
                    let bold = winui::tahoma_bold();
                    winui::text_font(&p, bold, area.left(), top + 24.0, title, c.text);
                    winui::paragraph(
                        &p,
                        area.left(),
                        top + 44.0,
                        why,
                        c.muted,
                        area.right(),
                        15.0,
                    );
                }
            }
        }
        if let Some(page) = open {
            // A torrent of Watch later has no page: its menu's first thing, Add torrent. One to
            // go on with goes on.
            match &page {
                Page::Film(One::Going(g)) => asked = Some(MovieCmd::Resume(g.of.hash.clone())),
                Page::Film(One::Saved(super::Entry {
                    what: super::What::Torrent { link, .. },
                    ..
                })) => asked = Some(MovieCmd::AddLink(link.clone())),
                _ => {
                    st.go(page);
                    ctx.request_repaint();
                }
            }
        }
        if let Some((one, at)) = menu {
            st.serial += 1;
            st.menu = Some((one, at, st.serial));
        }
        total
    };
    st.tall = total;
    scroll(ui, body, st, free_to_scroll, bar_w);
    keys(&ctx, st);
    if let Some(cmd) = menu(&ctx, st, later) {
        asked = Some(cmd);
    }
    asked
}

fn scroll(ui: &mut Ui, body: Rect, st: &mut ViewState, wheel: bool, bar_w: f32) {
    let ctx = ui.ctx().clone();
    let max = (st.tall - body.height()).max(0.0);
    if wheel {
        let (glide, direct) = winui::wheel_travel(ui, 40.0, (body.height() / 40.0).max(1.0));
        st.glide.step(&ctx, &mut st.scroll, glide * 40.0, max);
        st.scroll = (st.scroll + direct * 40.0).clamp(0.0, max);
    } else {
        st.glide.step(&ctx, &mut st.scroll, 0.0, max);
    }
    if max <= 0.0 {
        return;
    }
    let track = Rect::from_min_max(pos2(body.right() - bar_w, body.top()), body.max);
    let mut pos = st.scroll;
    if crate::scrollbar::bar(
        ui,
        egui::Id::unique("movies-scroll"),
        winui::rect(track),
        true,
        st.tall,
        body.height(),
        40.0,
        &mut pos,
    ) {
        st.scroll = pos.clamp(0.0, max);
        st.glide.stop(st.scroll);
    }
}

/// The way back: Escape or Backspace, the mouse's back button.
fn keys(ctx: &egui::Context, st: &mut ViewState) {
    if st.history.is_empty() || st.menu.is_some() {
        return;
    }
    let typing = ctx.memory(|m| m.focused().is_some());
    let back = ctx.input(|i| {
        i.pointer.button_pressed(egui::PointerButton::Extra1)
            || (!typing
                && (i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)))
    });
    if back {
        st.back();
    }
}

/// What the page shows, from its top.
fn blocks(st: &mut ViewState, later: &Later, asks: bool, cols: usize) -> Vec<Block> {
    let mut out = Vec::new();
    let mut count = 0;
    let mut grid = |out: &mut Vec<Block>, films: Vec<One>| {
        for row in films.chunks(cols) {
            out.push(Block::Films(row.to_vec(), count));
            count += row.len();
        }
    };
    let words = st.words.trim().to_owned();
    if !words.is_empty() && matches!(st.page, Page::Home) {
        if st.shown != words {
            st.shown.clone_from(&words);
            st.top();
        }
        let free: Vec<One> = named(&words).into_iter().map(One::Free).collect();
        let some = !free.is_empty();
        if some {
            out.push(Block::Heading(words::row(Row::Free(None)).to_owned(), None));
            grid(&mut out, free);
        }
        if asks {
            if st.typed.is_some_and(|t| t.elapsed() >= REST) {
                st.typed = None;
                st.asked.clone_from(&words);
            }
            let heading = || Block::Heading(words::described().to_owned(), None);
            if st.typed.is_some() || st.asked != words {
                out.extend([heading(), Block::Coming]);
            } else {
                match rows::found(films::found(&words, None, None, true), MOST) {
                    Has::Films(f) if f.is_empty() && some => {}
                    Has::Films(f) if f.is_empty() => out.push(note(words::nothing())),
                    Has::Films(f) => {
                        out.push(heading());
                        grid(&mut out, f);
                    }
                    Has::Coming => out.extend([heading(), Block::Coming]),
                    Has::Failed => {
                        out.extend([heading(), Block::Note(words::failed(), String::new())]);
                    }
                }
            }
        } else if !some {
            out.push(note(words::nothing()));
        }
        return out;
    }
    st.shown.clear();
    match &st.page {
        Page::Row(row) => {
            out.push(Block::Heading(words::row(*row).to_owned(), None));
            match row.films(later, MOST) {
                Has::Films(f) if f.is_empty() => out.push(note(words::nothing_later())),
                Has::Films(f) => grid(&mut out, f),
                Has::Coming => out.push(Block::Coming),
                Has::Failed => out.push(Block::Note(words::failed(), String::new())),
            }
        }
        Page::Home | Page::Film(_) => {
            for row in rows::home(later, asks) {
                // One more than fits says whether there's more to see.
                let has = row.films(later, cols + 1);
                let more = matches!(&has, Has::Films(f) if f.len() > cols);
                out.push(Block::Heading(
                    words::row(row).to_owned(),
                    more.then_some(Page::Row(row)),
                ));
                match has {
                    Has::Films(mut f) => {
                        f.truncate(cols);
                        grid(&mut out, f);
                    }
                    Has::Coming => out.push(Block::Coming),
                    Has::Failed => {
                        // Said once, for the first of them.
                        out.pop();
                        let said = words::failed();
                        if !out
                            .iter()
                            .any(|b| matches!(b, Block::Note(t, _) if *t == said))
                        {
                            out.push(Block::Note(said, String::new()));
                        }
                    }
                }
            }
        }
    }
    out
}

fn note((title, why): (&str, &str)) -> Block {
    Block::Note(title.to_owned(), why.to_owned())
}

/// A row's heading; with `more`, "See all" at its end. True: that was pressed.
fn heading(ui: &mut Ui, p: &egui::Painter, rc: Rect, title: &str, more: bool, k: usize) -> bool {
    let c = crate::theme::colors();
    let y = rc.top() + 24.0;
    winui::text_font(p, winui::tahoma_bold(), rc.left(), y, title, c.text);
    if !more {
        return false;
    }
    let label = crate::library::words::see_all();
    let w = winui::text_width(p, label);
    winui::link(ui, p, rc.right() - w, y, label, &format!("movies-more-{k}"))
}

/// Posters on their way, as their bones.
fn coming(ui: &Ui, p: &egui::Painter, area: Rect, cols: usize, w: f32, k: usize) {
    let id = egui::Id::unique(("movies-coming", k));
    let Some(a) = crate::loading::shown(ui, id, true) else {
        return;
    };
    let pic = (w * 1.5).round();
    let bones = (0..cols).flat_map(|i| {
        let x = area.left() + i as f32 * (w + GAP);
        let wide = [0.72, 0.56, 0.8, 0.64][i % 4];
        [
            Rect::from_min_size(pos2(x, area.top()), vec2(w, pic)),
            Rect::from_min_size(pos2(x, area.top() + pic + 9.0), vec2(w * wide, 9.0)),
            Rect::from_min_size(pos2(x, area.top() + pic + 27.0), vec2(w * 0.4, 8.0)),
        ]
        .map(winui::rect)
    });
    let on = crate::theme::colors().list;
    crate::loading::bones(ui, p, on, a, bones);
}

/// The header: the search box, the kinds, Watch later and the settings (true: pressed); on
/// another page, the way back alone.
fn bar(ui: &mut Ui, rc: Rect, st: &mut ViewState, later: &Later) -> bool {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let line = Rect::from_min_max(pos2(rc.left(), rc.bottom() - 1.0), rc.max);
    p.rect_filled(winui::rect(line), 0.0, c.grid);
    let y = rc.top() + (rc.height() - ROW_H) / 2.0;
    let mut x = rc.left() + PAD;
    if st.page != Page::Home {
        let y = rc.top() + (rc.height() - 28.0) / 2.0;
        if crate::library::header::chip(ui, &p, &mut x, y, words::back(), "movies-back") {
            st.back();
        }
        return false;
    }
    // From the far end: the settings, Watch later, the kinds; the search box in the room there is.
    let mut right = rc.right() - PAD;
    // i18n: Movies: button: opens Movies settings; keep it short
    let label = crate::i18n::mark("Settings...");
    let w = winui::button_width(&p, crate::i18n::t(label), 78.0);
    let at = Rect::from_min_size(pos2(right - w, y), vec2(w, ROW_H));
    let normal = winui::ButtonKind::Normal;
    let settings = winui::button(ui, winui::rect(at), label, normal, false, None).clicked();
    right = at.left() - 8.0;
    let n = later.len();
    let label = if n == 0 {
        words::later().to_owned()
    } else {
        format!("{} ({})", words::later(), crate::i18n::integer(n as u64))
    };
    let w = winui::button_width(&p, &label, 90.0);
    let at = Rect::from_min_size(pos2(right - w, y), vec2(w, ROW_H));
    if winui::button(ui, winui::rect(at), &label, normal, false, None).clicked() {
        st.go(Page::Row(Row::Later));
    }
    right = at.left() - 8.0;

    let kinds = rows::kinds();
    let names: Vec<&str> = std::iter::once(words::every_kind())
        .chain(kinds.iter().map(|g| words::genre(*g)))
        .collect();
    let w = winui::combo_fit_width(&p, &names, 110.0, 200.0);
    let at = Rect::from_min_size(pos2(right - w, y), vec2(w, ROW_H));
    if let Some(i) = winui::combo_light(ui, winui::rect(at), &names, 0, true, "movies-kind") {
        let g: Option<Genre> = i.checked_sub(1).and_then(|i| kinds.get(i).copied());
        st.go(Page::Row(Row::Free(g)));
    }
    right = at.left() - 8.0;

    let w = (right - x).clamp(80.0, 460.0);
    let at = Rect::from_min_size(pos2(x, y), vec2(w, ROW_H));
    let before = st.words.clone();
    let resp = winui::edit_light(ui, winui::rect(at), &mut st.words, true, false);
    if st.words != before {
        st.typed = Some(Instant::now());
    }
    if st.typed.is_some() {
        ui.ctx().request_repaint_after(REST);
    }
    if st.words.is_empty() && !resp.has_focus() {
        let font = winui::tahoma();
        let hint = winui::ellipsize(&p, &font, words::hint(), w - 12.0);
        let y = winui::baseline_in(at.top(), at.height());
        winui::text(&p, at.left() + 6.0, y, &hint, c.muted);
    }
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.words.clear();
    }
    settings
}

/// What a film's right-click menu asks.
#[derive(Clone, PartialEq)]
enum Pick {
    App(MovieCmd),
    Later,
}

fn entries(one: &One, saved: bool) -> Vec<MenuEntry<Pick>> {
    use MenuEntry::{Item, Sep};
    let mut out = Vec::new();
    if let One::Going(g) = one {
        let hash = || g.of.hash.clone();
        // i18n: Movies: right-click menu of a film not watched to its end: plays it from where it was
        let on = crate::i18n::mark("&Continue watching");
        out.push(Item(on, Pick::App(MovieCmd::Resume(hash())), true, false));
        // i18n: Movies: right-click menu of a film not watched to its end: it becomes an ordinary download
        let save = crate::i18n::mark("&Save");
        out.push(Item(save, Pick::App(MovieCmd::Keep(hash())), true, false));
        out.push(Sep);
        // i18n: Movies: right-click menu of a film not watched to its end: its data is deleted now
        let drop = crate::i18n::mark("&Delete it now");
        out.push(Item(drop, Pick::App(MovieCmd::Drop(hash())), true, false));
        return out;
    }
    let link = match one {
        One::Saved(super::Entry {
            what: super::What::Torrent { link, .. },
            ..
        }) => Some(link.clone()),
        _ => None,
    };
    let (watch, add) = match (link, one.free()) {
        (Some(l), _) => (MovieCmd::WatchLink(l.clone()), MovieCmd::AddLink(l)),
        (None, Some(f)) => (MovieCmd::Watch(f.id), MovieCmd::Download(f.id)),
        _ => (MovieCmd::Stop, MovieCmd::Stop),
    };
    if watch != MovieCmd::Stop {
        out.push(Item("&Watch now", Pick::App(watch), true, false));
        // i18n: Movies: a film's right-click menu: opens Add torrent with it, to save it
        out.push(Item("&Download...", Pick::App(add), true, false));
        out.push(Sep);
    }
    // i18n: the list of films and torrents the person saved to watch another time (menu, ticked while it is in it)
    out.push(Item("Watch &later", Pick::Later, true, saved));
    out
}

fn menu(ctx: &egui::Context, st: &mut ViewState, later: &mut Later) -> Option<MovieCmd> {
    let (one, at, serial) = st.menu.clone()?;
    let saved = one.saved(crate::library::unix_now());
    let there = saved.as_ref().is_some_and(|e| later.has(&e.what));
    let entries = entries(&one, there);
    let name = format!("movies-popup-{serial}");
    match crate::chrome::popup(ctx, MenuKind::Context, &name, at, &entries, &|_| None) {
        PopupResult::Open | PopupResult::Neighbor(_) => None,
        PopupResult::Dismissed => {
            st.menu = None;
            None
        }
        PopupResult::Chosen(pick) => {
            st.menu = None;
            match pick {
                Pick::App(cmd) => Some(cmd),
                Pick::Later => {
                    if let Some(e) = saved {
                        later.toggle(e);
                    }
                    None
                }
            }
        }
    }
}
