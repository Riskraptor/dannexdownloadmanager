//! The Library in the list's place: a header (the All view's filter, order, grouping and
//! search, [`super::header`]; on a show's or album's page, the way back), and the page under it, scrolled by the wheel (gliding as the
//! list does) and its bar; only the blocks in view drawn. A click plays a file, opens a show or
//! an album; a right-click opens its menu. Laid out in English coordinates and mirrored in a
//! right-to-left interface, as the list is.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::chrome::{MenuKind, PopupResult};
use crate::winui;

use super::detail;
use super::filter::{self, Query};
use super::header;
use super::layout::{self, Block, Heading, Layout, Page, Tile};
use super::menu::{self, LibCmd, Target};
use super::shelves::Snapshot;
use super::thumbs::Thumbs;
use super::tile::{self, Look};
use super::words;

/// The header's height (its controls).
const HEADER_H: f32 = 46.0;

/// The All view's list as last made: for which snapshot and choice (made again when either
/// changes, never at every frame), and how many files each filter lists.
#[derive(Default)]
struct Listed {
    serial: u64,
    counts: [usize; 6],
    query: Option<Query>,
    tiles: Vec<Tile>,
}

/// The view's own state.
#[derive(Default)]
pub struct ViewState {
    pub page: Page,
    /// The pages left for this one (Back goes to the last).
    history: Vec<Page>,
    scroll: f32,
    glide: winui::WheelGlide,
    /// The page and choice last drawn (another starts at the top).
    drawn: Option<(Page, Query)>,
    /// What the All view shows: the filter, order, grouping and words chosen.
    pub query: Query,
    listed: Listed,
    popup: Option<(Target, Pos2, u64)>,
    serial: u64,
    /// The file a tile's click played last (its ring while the player starts it).
    pub played: Option<u64>,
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

    // The header: the All view's controls, or the way back.
    if st.listed.serial != snap.serial {
        st.listed = Listed {
            serial: snap.serial,
            counts: filter::counts(snap),
            ..Listed::default()
        };
    }
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_H));
    let counts = st.listed.counts;
    header::bar(ui, header, st, &counts);
    if st.listed.query.as_ref() != Some(&st.query) {
        st.listed.tiles = filter::list(snap, &st.query);
        st.listed.query = Some(st.query.clone());
    }

    // The page under it.
    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
    let bar_w = crate::scrollbar::THICK;
    let mut l = layout::layout(
        snap,
        &st.page,
        &st.listed.tiles,
        &st.query,
        body.width() - bar_w,
    );
    if l.fell_back {
        st.page = Page::Home;
        st.history.clear();
    }
    let now = (st.page.clone(), st.query.clone());
    if st.drawn.as_ref() != Some(&now) {
        st.scroll = 0.0;
        st.glide.stop(0.0);
        st.drawn = Some(now);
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
        if snap.serial == 0 {
            // Not looked at yet (its thread's first look is on its way): the tiles to come, not
            // "nothing to watch".
            skeleton(ui, &p, body, &l);
        } else {
            empty(ui, &p, body);
        }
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
            Block::Heading { title, count, more } => {
                if let Some(page) = heading(ui, &p, area, *title, *count, more.as_ref(), id) {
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
            Block::NoMatch => no_match(&p, area),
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

/// A heading: its name, how many, and "See all" when it shows only part; the page to go to
/// when that is clicked.
fn heading(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    title: Heading,
    count: usize,
    more: Option<&Page>,
    id: egui::Id,
) -> Option<Page> {
    let c = crate::theme::colors();
    let baseline = rc.top() + 24.0;
    let bold = winui::tahoma_bold();
    let title = words::heading(title);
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
        let thumb = shown.map(|m| thumbs.picture(ui, m));
        let file = shown.map(|m| m.name()).unwrap_or_default();
        // The file this tile played, while the player starts it.
        let starting =
            shown.is_some_and(|m| st.played == Some(m.id) && crate::app::player::starting(m.item));
        tile::picture(
            ui,
            p,
            winui::rect(pic),
            &Look {
                texture: thumb.as_ref().and_then(|t| t.texture),
                file: &file,
                progress,
                watched,
                hovered: resp.hovered(),
                waiting: thumb.as_ref().is_some_and(|t| t.waiting),
                shown: thumb.as_ref().map_or(1.0, |t| t.shown),
                starting,
            },
        );
        let font = winui::tahoma();
        let title = winui::ellipsize(p, &font, &title, w);
        winui::text_font(p, font.clone(), x, pic.bottom() + 18.0, &title, c.text);
        let line = winui::ellipsize(p, &font, &line, w);
        winui::text_font(p, font, x, pic.bottom() + 34.0, &line, c.muted);
        if resp.clicked() {
            match *t {
                Tile::Media(i) => {
                    st.played = Some(snap.media[i].id);
                    asked.cmd = Some(LibCmd::Play(snap.media[i].id));
                }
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

/// Nothing matches the filter or the words: a line saying so, under the heading.
fn no_match(p: &egui::Painter, area: Rect) {
    let c = crate::theme::colors();
    let (title, why) = words::no_match();
    let bold = winui::tahoma_bold();
    winui::text_font(p, bold, area.left(), area.top() + 28.0, title, c.text);
    winui::text(p, area.left(), area.top() + 50.0, why, c.muted);
}

/// The Library before its first look (crate::loading): a heading's and a page of tiles' bones
/// where they will be, each tile its picture, its title and its line.
fn skeleton(ui: &Ui, p: &egui::Painter, body: Rect, l: &Layout) {
    let Some(alpha) = crate::loading::shown(ui, egui::Id::unique("library-looking"), true) else {
        return;
    };
    let left = body.left() + layout::PAD;
    let top = body.top() + layout::PAD;
    let mut bones = vec![Rect::from_min_size(
        pos2(left, top + 14.0),
        vec2(150.0, 11.0),
    )];
    let w = l.tile_w;
    let pic_h = layout::tile_h(w, false) - layout::TEXT_H;
    let mut y = top + layout::HEADING_H;
    for row in 0..4 {
        if y > body.bottom() {
            break;
        }
        for k in 0..l.cols.max(1) {
            let x = left + k as f32 * (w + layout::GAP);
            let title = [0.72, 0.56, 0.8, 0.64][(k + row) % 4];
            bones.push(Rect::from_min_size(pos2(x, y), vec2(w, pic_h)));
            bones.push(Rect::from_min_size(
                pos2(x, y + pic_h + 9.0),
                vec2((w * title).round(), 9.0),
            ));
            bones.push(Rect::from_min_size(
                pos2(x, y + pic_h + 26.0),
                vec2((w * 0.4).round(), 8.0),
            ));
        }
        y += layout::tile_h(w, false) + layout::GAP;
    }
    let c = crate::theme::colors();
    crate::loading::bones(ui, p, c.list, alpha, bones.into_iter().map(winui::rect));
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
