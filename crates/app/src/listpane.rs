//! The details pane beside the download list (View → Details pane, off until chosen): the chosen
//! download's picture, name and state at a glance, what there is to know of it, and its file and
//! folder (or Stop and Resume) in reach, without opening its window. A torrent that is a film
//! has its picture and story too, and opens the pane by itself.

use std::path::{Path, PathBuf};

use egui::{Rect, Stroke, Ui, pos2, vec2};

use crate::films;
use crate::i18n;
use crate::model::{self, Item, Status};
use crate::winui::{self, ButtonKind};

/// How wide it is at first (English pixels), and at least.
pub const WIDTH: u32 = 270;
pub const LEAST: f32 = 190.0;
/// What the list keeps beside it.
const LIST_LEAST: f32 = 300.0;
/// The gap between the two, its splitter.
pub const GAP: f32 = 4.0;
const PAD: f32 = 12.0;
const LINE: f32 = 17.0;

/// The pane's width, left `asked` wide, where the list and it share `room`: never so much that
/// the list is squeezed. None in a window too narrow for both: the list has it all.
pub fn width_in(asked: u32, room: f32) -> Option<f32> {
    let most = room - GAP - LIST_LEAST;
    (most >= LEAST).then(|| (asked as f32).clamp(LEAST, most))
}

/// What a click in the pane asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Open,
    Folder,
    Stop,
    Resume,
    Properties,
    /// The web page it came from, in the browser.
    Page,
    /// The pane's ×.
    Close,
}

/// What the pane shows, made from the downloads chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub name: String,
    /// A finished video or song, whose picture shows; its type's icon stands in meanwhile.
    pub picture: Option<PathBuf>,
    pub state: String,
    pub failed: bool,
    /// Finished, its file gone.
    pub missing: bool,
    /// How far along, while it isn't finished and its size is known.
    pub progress: Option<f32>,
    /// What there is to know, each with its label: one line a piece.
    pub lines: Vec<(&'static str, String)>,
    /// Longer texts, each under its label on a few lines.
    pub texts: Vec<(&'static str, String)>,
    pub page: Option<String>,
    /// Its buttons, at most two.
    pub does: Vec<Ask>,
    pub one: bool,
}

/// Most lines a longer text takes.
const TEXT_LINES: usize = 3;

/// What shows of one download; `state` as the list's Status column has it, `left` its Time left.
pub fn one(it: &Item, state: String, left: String) -> Shown {
    let done = it.status == Status::Complete;
    let mut lines = Vec::new();
    let mut line = |label: &'static str, value: String| {
        if !value.is_empty() {
            lines.push((label, value));
        }
    };
    if let Some(size) = it.size {
        line(
            "Size",
            model::approx_size(model::size(size), it.size_approx),
        );
    }
    if !done && it.downloaded > 0 {
        line("Downloaded", model::size(it.downloaded));
    }
    if it.live.is_some() {
        line("Transfer rate", model::rate(it.rate()));
        line("Time left", left);
    }
    if let Some(seconds) = it.length_s {
        line("Length", crate::app::played(seconds));
    }
    if let Some(average) = it.spent.average() {
        line("Average speed", model::rate(average));
    }
    if let Some(at) = &it.added {
        line("Added", i18n::ltr(&model::date_text(at)));
    }
    let mut texts = Vec::new();
    if let Some(why) = it.error.as_deref().filter(|_| it.status == Status::Error) {
        // i18n: the details pane beside the download list: a heading over why the download failed
        texts.push((i18n::mark("Why"), mdm_tools::words::own(why).into_owned()));
    }
    if let Some(dir) = it.dest.parent() {
        texts.push(("Saved to", i18n::ltr(&dir.display().to_string())));
    }
    if !it.description.trim().is_empty() {
        texts.push(("Description", it.description.trim().to_owned()));
    }
    let does = match it.status {
        Status::Complete if it.missing => vec![Ask::Folder],
        Status::Complete => vec![Ask::Open, Ask::Folder],
        _ if it.live.is_some() => vec![Ask::Stop],
        _ if it.can_start() => vec![Ask::Resume],
        _ => Vec::new(),
    };
    let plays = it.torrent.is_none() && it.gallery.is_none() && done && !it.missing;
    Shown {
        name: it.file_name.clone(),
        picture: (plays && crate::library::has_picture(&it.dest)).then(|| it.dest.clone()),
        state,
        failed: it.status == Status::Error,
        missing: it.missing,
        progress: it.fraction().filter(|_| !done).map(|f| f as f32),
        lines,
        texts,
        page: it.web_page(),
        does,
        one: true,
    }
}

/// What shows of several downloads together.
pub fn several(items: &[&Item]) -> Shown {
    let n = items.len() as u64;
    let done = items
        .iter()
        .filter(|i| i.status == Status::Complete)
        .count() as u64;
    let total: u64 = items.iter().filter_map(|i| i.size).sum();
    let came: u64 = items.iter().map(|i| i.downloaded).sum();
    let mut lines = Vec::new();
    if total > 0 {
        lines.push(("Size", model::size(total)));
    }
    if done < n {
        lines.push(("Downloaded", model::size(came)));
    }
    if done > 0 {
        lines.push(("Finished", i18n::integer(done)));
    }
    if done < n {
        // i18n: the details pane beside the download list, several downloads chosen: how many of them aren't finished
        lines.push((i18n::mark("Unfinished"), i18n::integer(n - done)));
    }
    let running = items.iter().any(|i| i.live.is_some());
    let waiting = items.iter().any(|i| i.live.is_none() && i.can_start());
    let mut does = Vec::new();
    if running {
        does.push(Ask::Stop);
    }
    if waiting {
        does.push(Ask::Resume);
    }
    Shown {
        name: i18n::tn(n, "{n} selected", "{n} selected"),
        lines,
        does,
        ..Default::default()
    }
}

fn label(ask: Ask) -> &'static str {
    match ask {
        Ask::Open => "Open",
        Ask::Folder => "Open folder",
        Ask::Stop => "Stop",
        Ask::Resume => "Resume",
        Ask::Properties => "Properties",
        Ask::Page | Ask::Close => "",
    }
}

/// How far the pane is scrolled, for the download it shows, and how tall all of it was last
/// frame: a film's picture and story leave a low window no room for the rest.
#[derive(Clone, Default)]
struct Scroll {
    of: String,
    at: f32,
    total: f32,
}

/// The least and the most lines of a film's story.
const STORY: (usize, usize) = (4, 14);

/// The lines a film's story has where `room` is left for it and for what comes after it (`s`).
fn story_lines(s: &Shown, room: f32) -> usize {
    let texts = s.texts.len() as f32 * (LINE * 2.0 + 5.0);
    let page = if s.page.is_some() {
        LINE * 2.0 + 5.0
    } else {
        0.0
    };
    let after = LINE * s.lines.len() as f32 + 6.0 + texts + page + LINE;
    // The film's picture, and the gaps around the story.
    let left = room - after - 126.0 - 24.0;
    ((left / 15.0).floor().max(0.0) as usize).clamp(STORY.0, STORY.1)
}

/// The pane in `rc` (English): its caption and × as the Categories pane's, then `s` (None: no
/// download is chosen), with the film it is (`film`, looked up as `ask` says). `picture` draws a
/// file's picture in a rect on screen.
pub fn show(
    ui: &mut Ui,
    rc: Rect,
    s: Option<&Shown>,
    film: Option<(&films::Card, films::Ask)>,
    picture: &mut dyn FnMut(&mut Ui, &Path, Rect),
) -> Option<Ask> {
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    let frame = winui::rect(rc);
    p.rect_filled(frame, 0.0, c.list);
    let mut asked = caption(ui, &p, rc);
    let body = Rect::from_min_max(
        pos2(rc.left() + 1.0, rc.top() + 19.0),
        rc.max - vec2(1.0, 1.0),
    );
    let p = p.with_clip_rect(winui::rect(body));
    // Beside the scroll bar, there or not: the text never wraps anew as it comes.
    let bar = crate::scrollbar::THICK;
    let (left, right) = (rc.left() + PAD, rc.right() - PAD.max(bar + 4.0));
    let mut y = body.top() + PAD;
    let Some(s) = s else {
        // i18n: the details pane beside the download list while no download is chosen
        let hint = i18n::t("Choose a download to see its details here.");
        for line in winui::wrap_lines(&p, hint, right - left) {
            winui::text(&p, left, y + 12.0, &line, c.muted);
            y += LINE;
        }
        return asked;
    };

    let id = egui::Id::unique("pane-scroll");
    let mut scroll: Scroll = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if scroll.of != s.name {
        scroll = Scroll {
            of: s.name.clone(),
            ..Scroll::default()
        };
    }
    let max = (scroll.total - body.height()).max(0.0);
    scroll.at = scroll.at.clamp(0.0, max);
    y -= scroll.at;
    let clip = ui.clip_rect();
    ui.set_clip_rect(clip.intersect(winui::rect(body)));

    // Its picture over the whole width, or its type's icon beside the name.
    let mut name_x = left;
    if let Some(path) = &s.picture {
        let high = ((right - left) * 9.0 / 16.0).min(rc.height() * 0.4).round();
        let at = Rect::from_min_size(pos2(left, y), vec2(right - left, high));
        picture(ui, path, winui::rect(at));
        y += high + 8.0;
    } else if s.one {
        let kind = crate::fileicons::Kind::File(&s.name);
        crate::fileicons::paint_at(ui, &p, kind, pos2(left, y + 1.0), 32.0);
        name_x += 40.0;
    }
    let ink = if s.missing { c.muted } else { c.text };
    let top = y;
    for line in few_lines(&p, &winui::tahoma_bold(), &s.name, right - name_x, 3) {
        let line = i18n::isolate(&line);
        winui::text_font(&p, winui::tahoma_bold(), name_x, y + 12.0, &line, ink);
        y += LINE;
    }
    if name_x > left {
        y = y.max(top + 34.0);
    }

    // How it stands, and how far along.
    if !s.state.is_empty() {
        let ink = if s.failed || s.missing {
            winui::ERROR()
        } else {
            c.muted
        };
        winui::fit(ui, &p, left, y + 14.0, &s.state, ink, right, "pane-state");
        y += LINE + 2.0;
    }
    if let Some(f) = s.progress {
        let bar = Rect::from_min_size(pos2(left, y + 3.0), vec2(right - left, 10.0));
        winui::meter(&p, winui::rect(bar), f);
        y += 18.0;
    }
    y += 8.0;

    // Its buttons, and its window.
    if !s.does.is_empty() {
        let mut x = left;
        let row: Vec<(&str, f32, f32)> = s
            .does
            .iter()
            .map(|ask| {
                let at = (label(*ask), x, 80.0);
                x += 88.0;
                at
            })
            .collect();
        let places = winui::button_row_from_left(&p, &row, 8.0, right, right - left);
        for (ask, (x, w)) in s.does.iter().zip(places) {
            let at = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, 23.0)));
            let resp = winui::button_light(ui, at, label(*ask), ButtonKind::Normal, false);
            if resp.clicked() {
                asked = Some(*ask);
                // The list keeps the keys: the same commands have theirs there.
                resp.surrender_focus();
            }
        }
        y += 23.0 + 12.0;
    }

    if let Some((card, ask)) = film {
        let at = Rect::from_min_max(pos2(left, y), pos2(right, rc.bottom()));
        let lines = story_lines(s, rc.bottom() - y - scroll.at);
        let (high, page) = films::over(card, ui, at, ask, lines);
        if high > 0.0 {
            y += high + 8.0;
        }
        if let Some(page) = page {
            crate::launch::open(page);
        }
    }

    // What there is to know: the labels in a column, their values beside it.
    let widest = s
        .lines
        .iter()
        .map(|(label, _)| winui::text_width(&p, said(label)))
        .fold(0.0, f32::max);
    let value_x = left + widest.min((right - left) * 0.5).ceil() + 12.0;
    for (k, (label, value)) in s.lines.iter().enumerate() {
        let (text, end) = (said(label), value_x - 8.0);
        winui::fit(
            ui,
            &p,
            left,
            y + 12.0,
            text,
            c.muted,
            end,
            ("pane-label", k),
        );
        winui::fit(ui, &p, value_x, y + 12.0, value, c.text, right, ("pane", k));
        y += LINE;
    }
    if !s.lines.is_empty() {
        y += 6.0;
    }
    for (label, text) in &s.texts {
        winui::text(&p, left, y + 12.0, said(label), c.muted);
        y += LINE;
        for line in few_lines(&p, &winui::tahoma(), text, right - left, TEXT_LINES) {
            winui::text(&p, left, y + 12.0, &line, c.text);
            y += LINE;
        }
        y += 5.0;
    }
    if let Some(page) = &s.page {
        winui::text(&p, left, y + 12.0, i18n::t("Web page"), c.muted);
        y += LINE;
        let shown = winui::ellipsize(&p, &winui::tahoma(), &site(page), right - left);
        if winui::link(ui, &p, left, y + 12.0, &shown, "pane-page") {
            asked = Some(Ask::Page);
        }
        y += LINE + 5.0;
    }
    if s.one && winui::link(ui, &p, left, y + 14.0, "Properties", "pane-properties") {
        asked = Some(Ask::Properties);
    }
    if s.one {
        y += LINE;
    }

    scroll.total = y + 8.0 + scroll.at - body.top();
    if max > 0.0 {
        if ui.rect_contains_pointer(winui::rect(body)) {
            scroll.at -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let track = Rect::from_min_max(pos2(body.right() - bar, body.top()), body.max);
        crate::scrollbar::bar(
            ui,
            egui::Id::unique("pane-scroll-bar"),
            winui::rect(track),
            true,
            scroll.total,
            body.height(),
            40.0,
            &mut scroll.at,
        );
        scroll.at = scroll.at.clamp(0.0, max);
    }
    ui.set_clip_rect(clip);
    ui.data_mut(|d| d.insert_temp(id, scroll));
    asked
}

/// A label in the interface's language: what the list has a column for is named as there.
fn said(label: &str) -> &str {
    match is_column(label) {
        true => i18n::tc("column", label),
        false => i18n::t(label),
    }
}

fn is_column(label: &str) -> bool {
    crate::list::TITLES.contains(&label)
}

/// The pane's frame, its name and its ×.
fn caption(ui: &mut Ui, p: &egui::Painter, rc: Rect) -> Option<Ask> {
    let c = crate::theme::colors();
    let edge = Stroke::new(1.0, c.list_frame);
    p.rect_stroke(winui::rect(rc), 0.0, edge, egui::StrokeKind::Inside);
    let under = rc.top() + 18.0;
    winui::fill_l(p, rc.left(), under, rc.right() - 1.0, under, c.list_frame);
    let x = rc.left() + 6.0;
    let end = rc.right() - 21.0;
    // i18n: title of the pane beside the download list that shows the chosen download's details
    let name = i18n::t("Details");
    winui::fit(ui, p, x, rc.top() + 13.0, name, c.text, end, "pane-caption");
    let close = winui::rect(Rect::from_min_size(
        pos2(rc.right() - 19.0, rc.top() + 2.0),
        vec2(16.0, 15.0),
    ));
    let resp = ui
        .interact(close, egui::Id::unique("pane-close"), winui::pointer_only())
        .on_hover_text(i18n::t("Close"));
    if let Some(fill) = winui::subtle_fill(winui::State::of(&resp, true), c) {
        p.rect_filled(close, crate::theme::metrics().part_radius, fill);
    }
    let mark = Rect::from_center_size(close.center(), vec2(7.0, 7.0));
    let stroke = Stroke::new(1.3, c.text);
    p.line_segment([mark.left_top(), mark.right_bottom()], stroke);
    p.line_segment([mark.right_top(), mark.left_bottom()], stroke);
    resp.clicked().then_some(Ask::Close)
}

/// A page's address as a link shows it: its site, and where on it.
fn site(page: &str) -> String {
    let bare = page.split_once("://").map_or(page, |(_, rest)| rest);
    // Never a name and password somebody put before the site.
    let (host, path) = bare.split_once('/').unwrap_or((bare, ""));
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    match path {
        "" => host.to_owned(),
        path => format!("{host}/{path}"),
    }
}

/// `s` on at most `most` lines of `room`, the last ending in "..." when there was more.
fn few_lines(
    p: &egui::Painter,
    font: &egui::FontId,
    s: &str,
    room: f32,
    most: usize,
) -> Vec<String> {
    // The wrapping measures in the plain font: a bold one takes more, how much more is up to its
    // letters.
    let mut within = room;
    let mut lines = winui::wrap_lines(p, s, within);
    let wide = |l: &String| winui::text_width_font(p, font.clone(), l) > room;
    while within > room * 0.5 && lines.iter().any(wide) {
        within -= room * 0.04;
        lines = winui::wrap_lines(p, s, within);
    }
    if lines.len() > most {
        let rest = lines.split_off(most - 1).concat();
        lines.push(winui::ellipsize(p, font, &rest, room));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Category;

    fn sample() -> Item {
        let url = url::Url::parse("https://example.org/files/lake.zip").unwrap();
        let dest = PathBuf::from("Downloads").join("lake.zip");
        Item::new(1, url, dest, Category::Compressed)
    }

    #[test]
    fn the_list_is_never_squeezed() {
        // A window of the usual size: as wide as it was left.
        assert_eq!(width_in(270, 900.0), Some(270.0));
        // A wide one left very wide, a narrower window: what the list can spare.
        assert_eq!(width_in(600, 700.0), Some(700.0 - GAP - 300.0));
        assert_eq!(width_in(10, 900.0), Some(LEAST));
        // No room for both: none.
        assert_eq!(width_in(270, 450.0), None);
    }

    #[test]
    fn a_page_shows_by_its_site() {
        assert_eq!(
            site("https://www.example.org/a/b?c=1"),
            "example.org/a/b?c=1"
        );
        assert_eq!(site("https://example.org/"), "example.org");
        assert_eq!(site("https://me:secret@example.org/x"), "example.org/x");
    }

    #[test]
    fn a_films_story_takes_the_room_there_is() {
        let s = one(&sample(), "Complete".into(), String::new());
        assert_eq!(story_lines(&s, 200.0), STORY.0);
        assert_eq!(story_lines(&s, 2000.0), STORY.1);
        let some = story_lines(&s, 330.0);
        assert!(some > STORY.0 && some < STORY.1, "{some}");
    }

    /// A torrent's name is often one long word: in bold it still ends before the scroll bar.
    #[test]
    fn a_long_bold_name_keeps_to_its_room() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let (p, bold) = (ui.painter().clone(), winui::tahoma_bold());
            for name in [
                "Sintel.2010.1080p.BluRay.x264",
                "WWW.MMMM.WWWW.MMMM.WWWW.MMMM",
                "Big Buck Bunny 2008",
            ] {
                for room in [120.0, 180.0, 212.0, 253.0] {
                    for line in few_lines(&p, &bold, name, room, 3) {
                        let w = winui::text_width_font(&p, bold.clone(), &line);
                        assert!(w > 0.0 && w <= room, "{line}: {w} in {room}");
                    }
                }
            }
        });
        out.textures_delta.clear();
    }

    /// A low window: what a film's story pushed under the pane's edge is a turn of the wheel away,
    /// and another download starts at its top.
    #[test]
    fn a_low_pane_scrolls_to_its_end() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let draw = |s: &Shown, high: f32, wheel: f32| -> Scroll {
            let mut events = vec![egui::Event::PointerMoved(pos2(100.0, 60.0))];
            if wheel > 0.0 {
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -wheel),
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Trackpad,
                    phase: egui::TouchPhase::Move,
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(270.0, 700.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let rc = Rect::from_min_size(pos2(0.0, 0.0), vec2(270.0, high));
                show(ui, rc, Some(s), None, &mut |_, _, _| ());
            });
            out.textures_delta.clear();
            ctx.data(|d| d.get_temp(egui::Id::unique("pane-scroll")))
                .unwrap_or_default()
        };
        let mut it = sample();
        (it.status, it.size) = (Status::Complete, Some(5_000_000));
        it.description = "A few words about it".into();
        let s = one(&it, "Complete".into(), String::new());
        for _ in 0..3 {
            assert_eq!(draw(&s, 600.0, 40.0).at, 0.0, "all of it shows");
        }
        for _ in 0..40 {
            draw(&s, 140.0, 40.0);
        }
        let low = draw(&s, 140.0, 0.0);
        assert!(low.total > 140.0, "{}", low.total);
        assert_eq!(low.at, low.total - 120.0);
        let other = Shown {
            name: "other.zip".into(),
            ..s
        };
        assert_eq!(draw(&other, 140.0, 0.0).at, 0.0);
    }

    /// What each state offers, and what shows of it.
    #[test]
    fn a_download_shows_what_can_be_done_with_it() {
        let mut it = sample();
        it.status = Status::Complete;
        it.size = Some(5_000_000);
        it.downloaded = 5_000_000;
        let s = one(&it, "Complete".into(), String::new());
        assert_eq!(s.does, [Ask::Open, Ask::Folder]);
        assert_eq!(s.progress, None);
        assert!(s.lines.iter().any(|(l, _)| *l == "Size"));
        assert!(!s.lines.iter().any(|(l, _)| *l == "Downloaded"));
        // Its file gone: nothing to open.
        it.missing = true;
        assert_eq!(
            one(&it, "File missing".into(), String::new()).does,
            [Ask::Folder]
        );
        // Stopped half-way.
        it.missing = false;
        it.status = Status::Stopped;
        it.downloaded = 2_500_000;
        let s = one(&it, "50%".into(), String::new());
        assert_eq!(s.does, [Ask::Resume]);
        assert_eq!(s.progress, Some(0.5));
        // Failed: why.
        it.status = Status::Error;
        it.error = Some("No space left".into());
        let s = one(&it, "Error".into(), String::new());
        assert!(s.failed);
        assert_eq!(s.texts[0], ("Why", "No space left".to_owned()));
    }

    /// Every label is one the translators have: a column's, or a text of its own ("Added" had
    /// none but the column's, and stayed English).
    #[test]
    fn labels_are_the_columns_or_texts_of_their_own() {
        let mut it = sample();
        it.status = Status::Error;
        it.error = Some("No space left".into());
        (it.size, it.downloaded) = (Some(1000), 500);
        (it.length_s, it.added) = (Some(60), Some("2026-12-19 21:41:00".into()));
        it.description = "From the archive".into();
        let (failed, sum) = (
            one(&it, "Error".into(), String::new()),
            several(&[&it, &it]),
        );
        let labels = [&failed, &sum].map(|s| {
            let lines = s.lines.iter().map(|(l, _)| *l);
            lines
                .chain(s.texts.iter().map(|(l, _)| *l))
                .collect::<Vec<_>>()
        });
        assert!(labels[0].contains(&"Added") && is_column("Added"));
        for label in labels.concat() {
            let own = ["Downloaded", "Finished", "Unfinished", "Why"].contains(&label);
            assert!(own || is_column(label), "{label}");
        }
    }

    #[test]
    fn several_show_their_sum() {
        let mut a = sample();
        (a.status, a.size, a.downloaded) = (Status::Complete, Some(1000), 1000);
        let mut b = sample();
        (b.status, b.size, b.downloaded) = (Status::Stopped, Some(3000), 500);
        let s = several(&[&a, &b]);
        assert_eq!(s.lines[0], ("Size", model::size(4000)));
        assert_eq!(s.lines[1], ("Downloaded", model::size(1500)));
        assert_eq!(s.does, [Ask::Resume]);
        assert!(!s.one);
    }
}
