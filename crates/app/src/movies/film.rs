//! A film's own page: its poster, what it is, its story, and what can be done with it. One
//! anyone may share is watched or downloaded from here; one the person has plays from the
//! Library; every other is only described. A series shows its seasons, each unfolded to its
//! episodes when pressed.

use std::collections::BTreeSet;

use egui::{Color32, Rect, Sense, Ui, pos2, vec2};
use mdm_films::{Details, Episode, Free, Kind, Size, key};

use super::later::Later;
use super::rows::One;
use super::{MovieCmd, With, tile, words};
use crate::films::draw::{self, TMDB, lines};
use crate::films::{self, Answer, Picture};
use crate::library::Snapshot;
use crate::winui::{self, ButtonKind};

/// How tall the pictures at the page's top are, so that a low window still shows the film's
/// name, its facts and its buttons without scrolling.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Head {
    poster: egui::Vec2,
    /// The wide picture over the page's top, and how far down the poster begins on it.
    wide: f32,
    over: f32,
}

impl Head {
    /// For a page seen `view` px at a time.
    fn of(view: f32) -> Head {
        // Under the wide picture: a name's line, two of facts, the buttons.
        let wide = (view - 134.0).clamp(110.0, 240.0);
        let over = (wide - 108.0).max(super::view::PAD);
        let high = (view - over - super::view::PAD).clamp(210.0, 300.0);
        Head {
            poster: egui::Vec2::new((high / 1.5).round(), high),
            wide,
            over,
        }
    }
}

const LINE: f32 = 17.0;
/// A story's longest line reads well.
const READ: f32 = 640.0;

#[derive(Default)]
pub struct State {
    /// The seasons unfolded.
    open: BTreeSet<u16>,
    /// The whole story shown.
    whole: bool,
}

/// The title's font.
fn heading() -> egui::FontId {
    let bold = winui::tahoma_bold();
    egui::FontId::new(bold.size * 1.55, bold.family)
}

/// What the Library has of it: the file to play (a film's, the series' next episode's).
fn mine(lib: &Snapshot, kind: Kind, title: &str, original: &str, year: Option<u16>) -> Option<u64> {
    let same = |t: &str| {
        let t = key(t);
        !t.is_empty() && (t == key(title) || t == key(original))
    };
    match kind {
        Kind::Film => lib
            .shelves
            .movies
            .iter()
            .filter_map(|i| lib.media.get(*i))
            .find(|m| match &m.what {
                crate::library::MediaWhat::Movie { title, year: y } => {
                    same(title)
                        && match (y, year) {
                            (Some(a), Some(b)) => a.abs_diff(u32::from(b)) <= 1,
                            _ => true,
                        }
                }
                _ => false,
            })
            .map(|m| m.id),
        Kind::Series => {
            let s = lib.shelves.series.iter().find(|s| same(&s.name))?;
            let first = s.seasons.first().and_then(|x| x.episodes.first()).copied();
            lib.media.get(s.next.or(first)?).map(|m| m.id)
        }
    }
}

/// What the page says, from what is known so far.
struct Known<'a> {
    title: &'a str,
    original: &'a str,
    year: Option<u16>,
    kind: Kind,
    free: Option<&'static Free>,
    details: Option<&'a Details>,
}

impl Known<'_> {
    /// "1922 · 1 h 34 min · Horror, Fantasy".
    fn facts(&self) -> String {
        let mut out = Vec::new();
        out.extend(self.year.map(|y| y.to_string()));
        let minutes = self
            .details
            .and_then(|d| d.minutes)
            .or(self.free.map(|f| f.minutes).filter(|m| *m > 0));
        out.extend(minutes.map(draw::minutes));
        let genres: Vec<String> = match (self.details, self.free) {
            (Some(d), _) if !d.genres.is_empty() => d.genres.iter().take(3).cloned().collect(),
            (_, Some(f)) => f
                .genres
                .iter()
                .map(|g| words::genre(*g).to_owned())
                .collect(),
            _ => Vec::new(),
        };
        if !genres.is_empty() {
            out.push(crate::i18n::isolate(&genres.join(", ")));
        }
        out.join("  \u{00b7}  ")
    }

    fn by(&self) -> String {
        match (self.details, self.free) {
            (Some(d), _) if !d.by.is_empty() => d.by.join(", "),
            (_, Some(f)) => f.by.to_owned(),
            _ => String::new(),
        }
    }
}

/// Draws `one`'s page from `rc`'s top (English; scrolled already), seen `view` px at a time.
/// Its height, and what was asked of the app.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    view: f32,
    one: &One,
    st: &mut State,
    later: &mut Later,
    with: &With,
    asks: bool,
) -> (f32, Option<MovieCmd>) {
    let c = crate::theme::colors();
    let mut cmd = None;
    let answer = match one.film() {
        Some((kind, id)) if asks => films::details(kind, id, true),
        _ => Answer::Unasked,
    };
    let details = answer.ready().cloned();
    let free = one.free();
    let film = details.as_deref().map(|d| &d.film);
    let known = Known {
        // A free film's name is the one it was found under; TMDB's is in the person's language.
        title: film
            .map(|f| f.title.as_str())
            .filter(|t| !t.is_empty())
            .unwrap_or(one.title()),
        original: film.map_or(one.title(), |f| f.original.as_str()),
        year: one.year().or(film.and_then(|f| f.year)),
        kind: one.film().map_or(Kind::Film, |(k, _)| k),
        free,
        details: details.as_deref(),
    };

    let head = Head::of(view);
    let mut top = rc.top() + super::view::PAD;
    if let Some(path) = film.and_then(|f| f.wide.as_deref()) {
        wide(ui, p, rc, head.wide, path);
        top = rc.top() + head.over;
    }
    // Beside its poster, or under it in a narrow window.
    let at = Rect::from_min_size(pos2(rc.left(), top), head.poster);
    tile::picture(ui, p, at, one, asks, Size::Large);
    let beside = rc.width() >= head.poster.x + 24.0 + 280.0;
    let (left, mut y) = if beside {
        (
            at.right() + 24.0,
            top.max(rc.top() + super::view::PAD) + 16.0,
        )
    } else {
        (rc.left(), at.bottom() + 26.0)
    };
    if film.is_some_and(|f| f.wide.is_some()) && beside {
        y = rc.top() + head.wide + 8.0;
    }
    let right = rc.right();

    let big = heading();
    for line in lines(p, &big, known.title, right - left, 3) {
        let line = crate::i18n::isolate(&line);
        winui::text_font(p, big.clone(), left, y, &line, c.text);
        y += 25.0;
    }
    let same = key(known.original) == key(known.title);
    if !same && !known.original.is_empty() {
        winui::text_fit(
            p,
            left,
            y,
            &crate::i18n::isolate(known.original),
            c.muted,
            right,
        );
        y += LINE;
    }
    let facts = known.facts();
    if !facts.is_empty() {
        winui::text_fit(p, left, y, &facts, c.muted, right);
        y += LINE;
    }
    if let Some(f) = film.filter(|f| f.marks >= 10) {
        winui::text(p, left, y, &draw::mark(f), c.muted);
        y += LINE;
    }

    y += 4.0;
    let own = mine(
        with.library,
        known.kind,
        known.title,
        known.original,
        known.year,
    );
    let (bottom, pressed) = actions(ui, p, pos2(left, y), right, one, own, later, with);
    cmd = pressed.or(cmd);
    y = bottom + 24.0;

    // Its story.
    let story_right = right.min(left + READ);
    let story = film.map_or("", |f| f.story.as_str());
    if !story.is_empty() {
        let font = winui::tahoma();
        let most = if st.whole { usize::MAX } else { 7 };
        let all = lines(p, &font, story, story_right - left, usize::MAX).len();
        for line in lines(p, &font, story, story_right - left, most) {
            winui::text(p, left, y, &crate::i18n::isolate(&line), c.text);
            y += LINE;
        }
        if all > most {
            // i18n: Movies: link under a long story that was cut: shows all of it
            let more = crate::i18n::mark("Read more");
            if winui::link(ui, p, left, y + 2.0, more, "movie-whole") {
                st.whole = true;
            }
            y += LINE;
        }
        y += 8.0;
    } else if answer.waiting()
        && let Some(a) = crate::loading::shown(ui, egui::Id::unique("movie-story"), true)
    {
        let bones = [1.0, 0.96, 0.9, 0.55]
            .into_iter()
            .enumerate()
            .map(|(k, w)| {
                winui::rect(Rect::from_min_size(
                    pos2(left, y - 9.0 + LINE * k as f32),
                    vec2((story_right - left) * w, 9.0),
                ))
            });
        crate::loading::bones(ui, p, c.list, a, bones);
        y += LINE * 4.0 + 8.0;
    }
    let by = known.by();
    if !by.is_empty() {
        let s = words::by(&crate::i18n::isolate(&by));
        y += LINE * winui::paragraph(p, left, y, &s, c.text, story_right, LINE) as f32;
    }
    let cast: Vec<&str> = known
        .details
        .map(|d| d.cast.iter().take(8).map(|p| p.name.as_str()).collect())
        .unwrap_or_default();
    if !cast.is_empty() {
        let s = words::with(&crate::i18n::isolate(&cast.join(", ")));
        y += LINE * winui::paragraph(p, left, y, &s, c.muted, story_right, LINE) as f32;
    }
    y += 8.0;

    // Why it can be watched here, or why not.
    if let Some(f) = free {
        y += LINE
            * winui::paragraph(
                p,
                left,
                y,
                &words::why_free(f.licence),
                c.text,
                story_right,
                LINE,
            ) as f32;
        if f.licence.is_empty() {
            let s = words::other_countries();
            y += LINE * winui::paragraph(p, left, y, s, c.muted, story_right, LINE) as f32;
        }
        if winui::link(ui, p, left, y, words::archive(), "movie-archive") {
            cmd = Some(MovieCmd::Web(f.page().into()));
        }
        y += LINE;
    } else if own.is_none() && one.film().is_some() {
        let s = match known.kind {
            Kind::Film => words::not_free(),
            Kind::Series => words::not_free_series(),
        };
        y += LINE * winui::paragraph(p, left, y, s, c.muted, story_right, LINE) as f32;
    }
    if let Some(d) = known.details {
        let mut x = left;
        if let Some(t) = &d.trailer {
            // i18n: link beside a torrent's files: opens the film's trailer in the browser
            let label = crate::i18n::mark("Trailer");
            if winui::link(ui, p, x, y, label, "movie-trailer") {
                let page = format!("https://www.youtube.com/watch?v={t}");
                cmd = Some(MovieCmd::Web(page));
            }
            x += winui::text_width(p, crate::i18n::t(label)) + 20.0;
        }
        let from = crate::i18n::fmt(
            // i18n: under a film's story: where it and the picture come from ({name} = The Movie Database)
            crate::i18n::t("From {name}"),
            &[("name", TMDB)],
        );
        if winui::link(ui, p, x, y, &from, "movie-page") {
            let (kind, id) = (d.film.kind.path(), d.film.id);
            let page = format!("https://www.themoviedb.org/{kind}/{id}");
            cmd = Some(MovieCmd::Web(page));
        }
        y += LINE;
    }

    let mut bottom = y.max(at.bottom()) + 16.0;
    if let (Kind::Series, Some(d)) = (known.kind, known.details) {
        bottom = seasons(
            ui,
            p,
            Rect::from_min_max(pos2(rc.left(), bottom), rc.max),
            d,
            st,
        );
    }
    (bottom - rc.top() + super::view::PAD, cmd)
}

/// The wide picture across the page's top, going into the page's colour under it.
fn wide(ui: &Ui, p: &egui::Painter, rc: Rect, high: f32, path: &str) {
    let pad = super::view::PAD;
    let at = Rect::from_min_max(
        pos2(rc.left() - pad, rc.top()),
        pos2(rc.right() + pad, rc.top() + high),
    );
    let Picture::Ready(texture, size) = films::picture(path, Size::Wide) else {
        return;
    };
    let on = crate::theme::colors().list;
    let screen = winui::rect(at);
    let a = crate::loading::arrived(ui, egui::Id::unique(("movie-wide", path)), true);
    let tint = Color32::from_white_alpha((a * 255.0).round() as u8);
    p.add(
        egui::epaint::RectShape::filled(screen, 0.0, tint)
            .with_texture(texture, draw::cover(size, at.size())),
    );
    let mut fade = egui::Mesh::default();
    let clear = Color32::from_rgba_unmultiplied(on.r(), on.g(), on.b(), 40);
    let middle = screen.top() + screen.height() * 0.35;
    for (y, color) in [
        (screen.top(), clear),
        (middle, clear),
        (screen.bottom(), on),
    ] {
        fade.colored_vertex(pos2(screen.left(), y), color);
        fade.colored_vertex(pos2(screen.right(), y), color);
    }
    for k in [0, 2] {
        fade.add_triangle(k, k + 1, k + 2);
        fade.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(fade);
}

/// Its buttons from `at` on (a second row of them in a narrow window): where they end.
#[allow(clippy::too_many_arguments)]
fn actions(
    ui: &mut Ui,
    p: &egui::Painter,
    at: egui::Pos2,
    right: f32,
    one: &One,
    own: Option<u64>,
    later: &mut Later,
    with: &With,
) -> (f32, Option<MovieCmd>) {
    const H: f32 = 26.0;
    let c = crate::theme::colors();
    let mut cmd = None;
    let free = one.free();
    let getting = free.is_some_and(|f| with.getting == Some(f.torrent().as_str()));
    let (mut x, mut y) = (at.x, at.y);
    let mut button = |ui: &mut Ui, label: &str, kind: ButtonKind| {
        let w = winui::button_width(p, label, 92.0);
        if x + w > right && x > at.x {
            x = at.x;
            y += H + 8.0;
        }
        let rc = Rect::from_min_size(pos2(x, y), vec2(w, H));
        x += w + 8.0;
        let pressed = winui::button(ui, winui::rect(rc), label, kind, false, None).clicked();
        (pressed, rc)
    };
    if let Some(id) = own {
        // i18n: button: plays the person's own copy of this film in the Dannex Player
        if button(ui, crate::i18n::mark("Play"), ButtonKind::Accent).0 {
            cmd = Some(MovieCmd::Play(id));
        }
    }
    if let Some(f) = free {
        let first = if own.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Accent
        };
        let kind = if getting { ButtonKind::Disabled } else { first };
        if button(ui, "Watch now", kind).0 && !getting {
            cmd = Some(MovieCmd::Watch(f.id));
        }
        // i18n: button: opens Add torrent with this film, to save it
        if button(ui, crate::i18n::mark("Download..."), ButtonKind::Normal).0 {
            cmd = Some(MovieCmd::Download(f.id));
        }
    }
    if let Some(e) = one.saved(crate::library::unix_now()) {
        let there = later.has(&e.what);
        let label = if there {
            // i18n: button on a film in the Watch later list: takes it out of the list
            crate::i18n::mark("Remove from Watch later")
        } else {
            "Watch later"
        };
        if button(ui, label, ButtonKind::Normal).0 {
            later.toggle(e);
        }
    }
    let mut bottom = y + H;
    if getting {
        let cy = bottom + 18.0;
        let ring = winui::rect(Rect::from_center_size(pos2(at.x + 8.0, cy), vec2(1.0, 1.0)));
        crate::loading::ring(ui, p, ring.center(), 7.0);
        let s = words::getting();
        winui::text(p, at.x + 24.0, cy + 4.0, s, c.text);
        let after = at.x + 24.0 + winui::text_width(p, s) + 12.0;
        if with.stops && winui::link(ui, p, after, cy + 4.0, "Cancel", "movie-stop") {
            cmd = Some(MovieCmd::Stop);
        }
        bottom = cy + 8.0;
    }
    (bottom, cmd)
}

/// A series' seasons, those unfolded with their episodes: where they end.
fn seasons(ui: &mut Ui, p: &egui::Painter, rc: Rect, d: &Details, st: &mut State) -> f32 {
    const H: f32 = 34.0;
    let c = crate::theme::colors();
    let mut y = rc.top();
    for s in &d.seasons {
        let row = Rect::from_min_size(pos2(rc.left(), y), vec2(rc.width(), H));
        let open = st.open.contains(&s.number);
        let id = ui.scope_id().with(("movie-season", s.number));
        let resp = ui.interact(winui::rect(row), id, Sense::click());
        let title = crate::library::words::season(u32::from(s.number));
        winui::expose(&resp, egui::Role::Button, &title, true, None);
        if resp.hovered() || resp.has_focus() {
            p.rect_filled(winui::rect(row), 4.0, c.subtle_hot);
        }
        let cy = row.center().y;
        chevron(p, pos2(row.left() + 12.0, cy), open, c.text);
        let baseline = winui::baseline_in(row.top(), row.height());
        let bold = winui::tahoma_bold();
        let w = winui::text_width_font(p, bold.clone(), &title);
        winui::text_font(p, bold, row.left() + 26.0, baseline, &title, c.text);
        let n = crate::library::words::episodes(usize::from(s.episodes));
        winui::text(p, row.left() + 26.0 + w + 10.0, baseline, &n, c.muted);
        if resp.clicked() && !st.open.remove(&s.number) {
            st.open.insert(s.number);
        }
        y += H;
        if !open {
            continue;
        }
        match films::season(d.film.id, s.number, true) {
            Answer::Ready(list) => {
                for e in list.iter() {
                    y = episode(
                        ui,
                        p,
                        Rect::from_min_max(pos2(rc.left() + 26.0, y), rc.max),
                        e,
                    );
                }
                y += 6.0;
            }
            Answer::Waiting => {
                let id = egui::Id::unique(("movie-season-coming", s.number));
                if let Some(a) = crate::loading::shown(ui, id, true) {
                    let bones = (0..usize::from(s.episodes.clamp(1, 6))).map(|k| {
                        let wide = [0.42, 0.31, 0.5, 0.37][k % 4] * rc.width();
                        winui::rect(Rect::from_min_size(
                            pos2(rc.left() + 26.0, y + 10.0 + 24.0 * k as f32),
                            vec2(wide, 9.0),
                        ))
                    });
                    crate::loading::bones(ui, p, c.list, a, bones);
                }
                y += 24.0 * f32::from(s.episodes.clamp(1, 6)) + 12.0;
            }
            Answer::Failed => {
                winui::text(p, rc.left() + 26.0, y + 14.0, &words::failed(), c.muted);
                y += 28.0;
            }
            Answer::Unasked => {}
        }
    }
    y
}

/// "3. Its name · 48 min", its story on one line under it.
fn episode(ui: &Ui, p: &egui::Painter, rc: Rect, e: &Episode) -> f32 {
    let c = crate::theme::colors();
    let mut head = format!("{}.  {}", crate::i18n::integer(u64::from(e.number)), {
        crate::i18n::isolate(&e.name)
    });
    if let Some(m) = e.minutes.filter(|m| *m > 0) {
        head = format!("{head}  \u{00b7}  {}", draw::minutes(m));
    }
    winui::text_fit(p, rc.left(), rc.top() + 14.0, &head, c.text, rc.right());
    if e.story.is_empty() {
        return rc.top() + 24.0;
    }
    let story = crate::i18n::isolate(&e.story);
    let (at, cut) = winui::text_fit(p, rc.left(), rc.top() + 30.0, &story, c.muted, rc.right());
    if cut {
        winui::full_on_hover(ui, at, ("movie-episode", e.number), &e.story);
    }
    rc.top() + 42.0
}

/// A small arrow: down when open, else pointing on (the reading way).
fn chevron(p: &egui::Painter, at: egui::Pos2, open: bool, color: Color32) {
    let at = winui::rect(Rect::from_center_size(at, vec2(1.0, 1.0))).center();
    let s = egui::Stroke::new(1.5, color);
    let d = if winui::rtl() { -1.0 } else { 1.0 };
    let (a, b, c) = if open {
        (vec2(-4.0, -2.0), vec2(0.0, 2.0), vec2(4.0, -2.0))
    } else {
        (
            vec2(-2.0 * d, -4.0),
            vec2(2.0 * d, 0.0),
            vec2(-2.0 * d, 4.0),
        )
    };
    p.line_segment([at + a, at + b], s);
    p.line_segment([at + b, at + c], s);
}

#[cfg(test)]
#[test]
fn a_low_window_shows_a_films_buttons() {
    // The usual window has the pictures at their full size.
    let full = Head::of(620.0);
    assert_eq!((full.wide, full.over), (240.0, 132.0));
    assert_eq!(full.poster, egui::Vec2::new(200.0, 300.0));
    for view in [250.0, 310.0, 360.0, 420.0] {
        let head = Head::of(view);
        // The name's line, two of facts and the buttons under the wide picture.
        assert!(
            head.wide + 8.0 + 25.0 + 2.0 * LINE + 4.0 + 26.0 <= view,
            "{view}"
        );
        // The poster begins on it, and shows whole where a small one can.
        assert!(head.over < head.wide);
        assert!(head.poster.y == 210.0 || head.over + head.poster.y <= view);
    }
}
