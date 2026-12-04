//! The Library in the list's place: a header of tabs (All, Series, Movies, Music; on a show's
//! or album's page, the way back), and the page under it, scrolled by the wheel (gliding as the
//! list does) and its bar; only the blocks in view drawn. A click plays a file, opens a show or
//! an album; a right-click opens its menu. Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::chrome::{MenuKind, PopupResult};
use crate::winui;

use super::detail;
use super::layout::{self, Block, Layout, Page, Tile};
use super::menu::{self, LibCmd, Target};
use super::shelves::Snapshot;
use super::thumbs::Thumbs;
use super::tile::{self, Look};
use super::words::{self, Shelf};

/// The header's height (its tabs).
const HEADER_H: f32 = 46.0;

/// The view's own state.
#[derive(Default)]
pub struct ViewState {
    pub page: Page,
    /// The pages left for this one (Back goes to the last).
    history: Vec<Page>,
    scroll: f32,
    glide: winui::WheelGlide,
    drawn: Option<Page>,
    popup: Option<(Target, Pos2, u64)>,
    serial: u64,
}

impl ViewState {
    /// Show `page` (the one before kept for Back).
    pub fn go(&mut self, page: Page) {
        if page != self.page {
            let was = std::mem::replace(&mut self.page, page);
            self.history.push(was);
        }
    }

    /// Back to the page before (the first page at the end).
    pub fn back(&mut self) {
        self.page = self.history.pop().unwrap_or_default();
    }

    /// A right-click menu is open.
    pub fn menu_open(&self) -> bool {
        self.popup.is_some()
    }
}

/// What a frame of the view asks of the app.
pub struct Asked {
    pub cmd: Option<LibCmd>,
}

/// Draw the Library in `rect` (English coordinates, as the list's) and take its clicks.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    snap: &Snapshot,
    thumbs: &mut Thumbs,
    st: &mut ViewState,
) -> Asked {
    let ctx = ui.ctx().clone();
    let c = crate::theme::colors();
    ui.painter().rect_filled(winui::rect(rect), 0.0, c.list);
    thumbs.take(&ctx);
    let mut asked = Asked { cmd: None };

    // The header: tabs, or the way back.
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
    header_bar(ui, header, snap, st);

    // The page under it.
    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
    let bar_w = crate::scrollbar::THICK;
    let mut l = layout::layout(snap, &st.page, body.width() - bar_w);
    if l.fell_back {
        st.page = Page::Home;
        st.history.clear();
    }
    if st.drawn.as_ref() != Some(&st.page) {
        st.scroll = 0.0;
        st.glide.stop(0.0);
        st.drawn = Some(st.page.clone());
    }
    let max = (l.total - body.height()).max(0.0);
    let screen_body = winui::rect(body);
    if !st.menu_open() && ui.rect_contains_pointer(screen_body) {
        let (glide, direct) = winui::wheel_travel(ui, 40.0, (body.height() / 40.0).max(1.0));
        st.glide.step(&ctx, &mut st.scroll, glide * 40.0, max);
        st.scroll = (st.scroll + direct * 40.0).clamp(0.0, max);
    } else {
        st.glide.step(&ctx, &mut st.scroll, 0.0, max);
    }
    let p = ui.painter().with_clip_rect(screen_body);
    if matches!(l.blocks.first(), Some((Block::Empty, _))) {
        empty(ui, &p, body);
    }
    let mut y = body.top() + layout::PAD - st.scroll;
    let content = Rect::from_min_max(
        pos2(body.left() + layout::PAD, body.top()),
        pos2(body.right() - bar_w - layout::PAD, body.bottom()),
    );
    let blocks = std::mem::take(&mut l.blocks);
    for (k, (block, h)) in blocks.iter().enumerate() {
        let top = y;
        y += h;
        if y < body.top() || top > body.bottom() {
            continue;
        }
        let area = Rect::from_min_size(pos2(content.left(), top), vec2(content.width(), *h));
        let id = egui::Id::unique(("library-block", k));
        match block {
            Block::Heading { shelf, count, more } => {
                if let Some(page) = heading(ui, &p, area, *shelf, *count, more.as_ref(), id) {
                    st.go(page);
                }
            }
            Block::Tiles { from, to, square } => {
                let tiles = &l.tiles[*from..*to];
                tiles_row(
                    ui, &p, area, &l, tiles, *from, *square, snap, thumbs, st, &mut asked,
                );
            }
            Block::Hero => {
                if let Some(cmd) = detail::hero(ui, &p, area, snap, thumbs, &st.page) {
                    asked.cmd = Some(cmd);
                }
            }
            Block::Season(n) => detail::season_heading(&p, area, *n),
            Block::Episode(at) => {
                if let Some(r) = detail::episode(ui, &p, area, snap, thumbs, *at, id) {
                    take(r, snap.media[*at].id, st, &mut asked);
                }
            }
            Block::Track { at, number } => {
                if let Some(r) = detail::track(ui, &p, area, snap, thumbs, *at, *number, id) {
                    take(r, snap.media[*at].id, st, &mut asked);
                }
            }
            Block::Empty => {}
        }
    }

    // Its scroll bar, when it doesn't fit.
    if max > 0.0 {
        let track = Rect::from_min_max(pos2(body.right() - bar_w, body.top()), body.max);
        let mut pos = st.scroll;
        if crate::scrollbar::bar(
            ui,
            egui::Id::unique("library-scroll"),
            winui::rect(track),
            true,
            l.total,
            body.height(),
            40.0,
            &mut pos,
        ) {
            st.scroll = pos.clamp(0.0, max);
            st.glide.stop(st.scroll);
        }
    }

    // Back: Escape or Backspace, the mouse's back button.
    if !matches!(st.page, Page::Home) && !st.menu_open() {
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

    // Its right-click menu.
    if let Some((target, at, serial)) = st.popup {
        let entries = menu::entries(snap, target);
        match crate::chrome::popup(
            &ctx,
            MenuKind::Context,
            &format!("library-popup-{serial}"),
            at,
            &entries,
            &|_| None,
        ) {
            PopupResult::Open | PopupResult::Neighbor(_) => {}
            PopupResult::Chosen(cmd) => {
                asked.cmd = Some(cmd);
                st.popup = None;
            }
            PopupResult::Dismissed => st.popup = None,
        }
    }
    asked
}

/// What a click on a file's row asks: play it, or its menu at a point.
pub enum Clicked {
    Play,
    Menu(Pos2),
}

fn take(r: Clicked, id: u64, st: &mut ViewState, asked: &mut Asked) {
    match r {
        Clicked::Play => asked.cmd = Some(LibCmd::Play(id)),
        Clicked::Menu(at) => open_menu(st, Target::File(id), at),
    }
}

fn open_menu(st: &mut ViewState, target: Target, at: Pos2) {
    st.serial += 1;
    st.popup = Some((target, at, st.serial));
}

/// The header: the tabs (All and each shelf that holds something), or on a show's or album's
/// page the way back to the Library.
fn header_bar(ui: &mut Ui, rc: Rect, snap: &Snapshot, st: &mut ViewState) {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let line = winui::rect(Rect::from_min_max(
        pos2(rc.left(), rc.bottom() - 1.0),
        rc.max,
    ));
    p.rect_filled(line, 0.0, c.grid);
    let mut x = rc.left() + layout::PAD;
    let y = rc.top() + (rc.height() - 28.0) / 2.0;
    if matches!(st.page, Page::Show(_) | Page::Album(_)) {
        if chip(
            ui,
            &p,
            &mut x,
            y,
            words::back(),
            false,
            true,
            "library-back",
        ) {
            st.back();
        }
        return;
    }
    let s = &snap.shelves;
    let tabs: [(Page, &str, bool); 4] = [
        (Page::Home, words::all(), true),
        (
            Page::Shelf(Shelf::Series),
            Shelf::Series.title(),
            !s.series.is_empty(),
        ),
        (
            Page::Shelf(Shelf::Movies),
            Shelf::Movies.title(),
            !s.movies.is_empty(),
        ),
        (
            Page::Shelf(Shelf::Music),
            Shelf::Music.title(),
            !s.albums.is_empty(),
        ),
    ];
    for (k, (page, label, there)) in tabs.into_iter().enumerate() {
        if !there {
            continue;
        }
        let on = st.page == page;
        if chip(
            ui,
            &p,
            &mut x,
            y,
            label,
            on,
            false,
            &format!("library-tab-{k}"),
        ) && !on
        {
            st.history.clear();
            st.page = page;
        }
    }
}

/// A rounded tab at English `x` (moved past it); true when clicked. `back`: the way back, a
/// chevron before its label.
#[allow(clippy::too_many_arguments)]
fn chip(
    ui: &mut Ui,
    p: &egui::Painter,
    x: &mut f32,
    y: f32,
    label: &str,
    on: bool,
    back: bool,
    salt: &str,
) -> bool {
    let c = crate::theme::colors();
    let font = winui::tahoma();
    let lead = if back { 14.0 } else { 0.0 };
    let w = winui::text_width_font(p, font.clone(), label) + 28.0 + lead;
    let rc = Rect::from_min_size(pos2(*x, y), vec2(w, 28.0));
    *x += w + 6.0;
    let screen = winui::rect(rc);
    let resp = ui.interact(screen, egui::Id::unique(salt), Sense::click());
    winui::expose(&resp, egui::Role::Tab, label, true, Some(on));
    let fill = if on {
        Some(c.selection)
    } else if resp.is_pointer_button_down_on() {
        Some(c.subtle_pressed)
    } else if resp.hovered() {
        Some(c.subtle_hot)
    } else {
        None
    };
    if let Some(f) = fill {
        p.rect_filled(screen, 14.0, f);
    } else {
        p.rect_stroke(
            screen,
            14.0,
            egui::Stroke::new(1.0, c.list_frame),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if on { c.selection_text } else { c.text };
    if back {
        // A chevron pointing back (left, or right in a right-to-left interface).
        let cx = winui::mx(rc.left() + 16.0);
        let d = if winui::rtl() { -1.0 } else { 1.0 };
        let s = egui::Stroke::new(1.5, ink);
        let cy = rc.center().y;
        p.line_segment([pos2(cx + 3.0 * d, cy - 5.0), pos2(cx - 2.0 * d, cy)], s);
        p.line_segment([pos2(cx - 2.0 * d, cy), pos2(cx + 3.0 * d, cy + 5.0)], s);
    }
    let baseline = winui::baseline_in(rc.top(), rc.height());
    winui::text_font(p, font, rc.left() + 14.0 + lead, baseline, label, ink);
    resp.clicked()
}

/// A shelf's heading: its name, how many, and "See all" when it shows only part; the page to
/// go to when that is clicked.
fn heading(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    shelf: Shelf,
    count: usize,
    more: Option<&Page>,
    id: egui::Id,
) -> Option<Page> {
    let c = crate::theme::colors();
    let baseline = rc.top() + 24.0;
    let bold = winui::tahoma_bold();
    let title = shelf.title();
    winui::text_font(p, bold.clone(), rc.left(), baseline, title, c.text);
    let tw = winui::text_width_font(p, bold, title);
    winui::text(
        p,
        rc.left() + tw + 8.0,
        baseline,
        &crate::i18n::integer(count as u64),
        c.muted,
    );
    let page = more?;
    let label = words::see_all();
    let w = winui::text_width(p, label);
    winui::link(ui, p, rc.right() - w, baseline, label, &format!("{id:?}")).then(|| page.clone())
}

/// A row of tiles.
#[allow(clippy::too_many_arguments)]
fn tiles_row(
    ui: &mut Ui,
    p: &egui::Painter,
    area: Rect,
    l: &Layout,
    tiles: &[Tile],
    first: usize,
    square: bool,
    snap: &Snapshot,
    thumbs: &mut Thumbs,
    st: &mut ViewState,
    asked: &mut Asked,
) {
    let ctx = ui.ctx().clone();
    let c = crate::theme::colors();
    let w = if square { l.square_w } else { l.tile_w };
    let pic_h = layout::tile_h(w, square) - layout::TEXT_H;
    for (k, t) in tiles.iter().enumerate() {
        let x = area.left() + k as f32 * (w + layout::GAP);
        let rc = Rect::from_min_size(pos2(x, area.top()), vec2(w, pic_h + layout::TEXT_H));
        let pic = Rect::from_min_size(rc.min, vec2(w, pic_h));
        // What it shows, and what a click does.
        let (shown, title, line, progress, watched, target) = match *t {
            Tile::Media(i) => {
                let m = &snap.media[i];
                let line = words::subtitle(snap, m, thumbs.duration(m));
                (
                    Some(m),
                    m.title().to_owned(),
                    line,
                    snap.progress(m),
                    snap.watched(m),
                    Target::File(m.id),
                )
            }
            Tile::Series(s) => {
                let ser = &snap.shelves.series[s];
                let first = ser
                    .seasons
                    .first()
                    .and_then(|x| x.episodes.first())
                    .copied();
                let at = ser.next.or(first);
                let m = at.map(|i| &snap.media[i]);
                let line = match ser.next.map(|i| &snap.media[i].what) {
                    Some(super::media::What::Episode {
                        season,
                        episode,
                        last,
                        ..
                    }) => words::next(&words::episode_code(*season, *episode, *last)),
                    _ if ser.next.is_none() => words::watched().to_owned(),
                    _ => words::episodes(ser.episodes),
                };
                (
                    m,
                    ser.name.clone(),
                    line,
                    ser.next.and_then(|i| snap.progress(&snap.media[i])),
                    ser.next.is_none(),
                    Target::Group(m.map_or(0, |m| m.id)),
                )
            }
            Tile::Album(a) => {
                let al = &snap.shelves.albums[a];
                let m = al.tracks.first().map(|&i| &snap.media[i]);
                (
                    m,
                    al.name.clone(),
                    words::tracks(al.tracks.len()),
                    None,
                    false,
                    Target::Group(m.map_or(0, |m| m.id)),
                )
            }
        };
        let screen = winui::rect(rc);
        // Its place in the page's tiles, not only what it shows: a file in two shelves (Recently
        // added and Movies) is two tiles, each taking its own clicks (with one id, the second
        // took none).
        let id = egui::Id::unique(("library-tile", &st.page, first + k));
        let resp = ui.interact(screen, id, Sense::click());
        winui::expose(
            &resp,
            egui::Role::Button,
            &format!("{title}, {line}"),
            true,
            None,
        );
        let texture = shown.and_then(|m| thumbs.get(&ctx, m));
        let file = shown.map(|m| m.name()).unwrap_or_default();
        tile::picture(
            ui,
            p,
            winui::rect(pic),
            &Look {
                texture,
                file: &file,
                progress,
                watched,
                hovered: resp.hovered(),
            },
        );
        let font = winui::tahoma();
        let title = winui::ellipsize(p, &font, &title, w);
        winui::text_font(p, font.clone(), x, pic.bottom() + 18.0, &title, c.text);
        let line = winui::ellipsize(p, &font, &line, w);
        winui::text_font(p, font, x, pic.bottom() + 34.0, &line, c.muted);
        if resp.clicked() {
            match *t {
                Tile::Media(i) => asked.cmd = Some(LibCmd::Play(snap.media[i].id)),
                Tile::Series(s) => st.go(Page::Show(snap.shelves.series[s].key.clone())),
                Tile::Album(a) => st.go(Page::Album(snap.shelves.albums[a].folder.clone())),
            }
        }
        if resp.secondary_clicked()
            && shown.is_some()
            && let Some(at) = resp.interact_pointer_pos()
        {
            open_menu(st, target, at);
        }
    }
}

/// The empty Library: a glyph, what is empty, where things come from.
fn empty(_ui: &Ui, p: &egui::Painter, body: Rect) {
    let c = crate::theme::colors();
    let (title, why) = words::empty();
    let cx = body.center().x;
    let top = (body.center().y - 60.0).max(body.top() + 24.0);
    let centre = winui::rect(Rect::from_center_size(pos2(cx, top + 20.0), vec2(1.0, 1.0))).center();
    let ink = egui::Stroke::new(1.5, c.muted);
    // A play mark, outlined, in the muted ink.
    p.circle_stroke(centre, 19.0, ink);
    let s = 7.0;
    p.add(egui::Shape::convex_polygon(
        vec![
            centre + vec2(-s * 0.7, -s),
            centre + vec2(s, 0.0),
            centre + vec2(-s * 0.7, s),
        ],
        egui::Color32::TRANSPARENT,
        ink,
    ));
    let bold = winui::tahoma_bold();
    let tw = winui::text_width_font(p, bold.clone(), title);
    winui::text_font(p, bold, cx - tw / 2.0, top + 66.0, title, c.text);
    let ww = winui::text_width(p, why);
    winui::text(p, cx - ww / 2.0, top + 87.0, why, c.muted);
}
