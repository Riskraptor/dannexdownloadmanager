//! The details pane beside the results, readable at a glance: the selected torrent's name, then
//! Add torrent, Watch now and its magnet link (always in reach, above whatever follows), its
//! type, size and file count, what its name says (quality, source, languages: `release`), its
//! swarm as last checked (seeds in colour, how fresh, Check now), when it was found and where
//! from, and its files as a tree with the folders' sizes; the whole list asked of its peers when
//! the index keeps only the first files, with a line saying so while it comes.

use std::collections::HashSet;

use egui::{FontId, Rect, Ui, pos2, vec2};
use mdm_search::{Details, File, Hit, Id, Kind};

use crate::films::Card;
use crate::winui::{self, ButtonKind};

use super::service::Files;
use super::{release, tree, words};

/// The pane's width (English), the results get the rest.
pub const WIDTH: f32 = 340.0;
const PAD: f32 = 14.0;
const LINE: f32 = 18.0;

/// A file's row to come: its icon, its name, its size at the trailing edge.
const FILE_BONES: [crate::loading::Col; 3] = [
    crate::loading::Col::icon(4.0, 16.0),
    crate::loading::Col::text(4.0 + crate::fileicons::INDENT, 200.0),
    crate::loading::Col::end(6.0, 44.0),
];

/// What a click in the pane asked for.
#[derive(Default)]
pub struct Asked {
    pub add: bool,
    pub watch: bool,
    pub copy: bool,
    pub check: bool,
    /// Its film's page, for the browser.
    pub page: Option<String>,
}

/// The pane's own state: the folders closed in the tree, the list's scroll and selection.
#[derive(Default)]
pub struct PaneState {
    pub closed: HashSet<String>,
    pub rows: winui::RowList,
    /// How far the pane is scrolled, and how tall all of it was last frame: a low window has no
    /// room for it whole.
    scroll: f32,
    total: f32,
    /// Its film, read from its name and as many files as were known then.
    film: Option<(Id, usize, Card)>,
}

impl PaneState {
    /// The film of `hit`, read again when its files come (or more of them); from its name alone
    /// until then, and for a source's result, whose files never do.
    fn film(&mut self, hit: &Hit, files: &[File]) -> &Card {
        let known = self
            .film
            .as_ref()
            .is_some_and(|(id, n, _)| *id == hit.hash && *n == files.len());
        if !known {
            let listed: Vec<_> = files
                .iter()
                .map(|f| mdm_torrent::FileEntry {
                    path: f.path.clone().into(),
                    size: f.size,
                    padding: false,
                })
                .collect();
            let private = hit
                .link
                .as_deref()
                .is_some_and(|l| !crate::films::open_link(l));
            let card = if private {
                Card::of(&hit.name, &listed, true)
            } else if listed.is_empty() {
                Card::named(&hit.name)
            } else {
                Card::of(&hit.name, &listed, false)
            };
            self.film = Some((hit.hash, files.len(), card));
        }
        &self.film.as_ref().expect("just read").2
    }
}

/// Whether a torrent has a file the Dannex Player plays (Watch now).
pub fn playable(d: &Details) -> bool {
    playable_files(&d.files)
}

fn playable_files(files: &[File]) -> bool {
    files
        .iter()
        .any(|f| crate::app::player::playable(std::path::Path::new(&f.path)))
}

/// What the pane shows of `hit`: its files (the index's first ones, or all of them from its
/// peers) and whether more are coming.
pub struct Shown<'a> {
    pub hit: &'a Hit,
    pub details: Option<&'a Details>,
    /// The whole list asked of its peers, when it was.
    pub files: Option<&'a Files>,
    pub checking: bool,
    pub now: i64,
    /// Whether films are looked up (Movies' settings).
    pub films: crate::films::Ask,
}

/// A small tag (quality, language) at `x`; where the next one goes.
fn tag(
    p: &egui::Painter,
    x: f32,
    y: f32,
    text: &str,
    ink: egui::Color32,
    right: f32,
) -> Option<f32> {
    let c = crate::theme::colors();
    let w = winui::text_width(p, text) + 12.0;
    if x + w > right {
        return None;
    }
    let r = Rect::from_min_size(pos2(x, y - 13.0), vec2(w, 18.0));
    p.rect_stroke(
        winui::rect(r),
        4.0,
        egui::Stroke::new(1.0, c.field_border),
        egui::StrokeKind::Inside,
    );
    winui::text(p, x + 6.0, y, text, ink);
    Some(x + w + 6.0)
}

/// The pane in `rc` (English), scrolled by the wheel where it doesn't fit.
pub fn show(ui: &mut Ui, rc: Rect, s: Shown, st: &mut PaneState) -> Asked {
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    p.rect_filled(winui::rect(rc), 0.0, c.list);
    p.rect_filled(
        winui::rect(Rect::from_min_max(
            rc.min,
            pos2(rc.left() + 1.0, rc.bottom()),
        )),
        0.0,
        c.grid,
    );
    let max = (st.total - rc.height()).max(0.0);
    st.scroll = st.scroll.clamp(0.0, max);
    let bar = crate::scrollbar::THICK;
    let room = Rect::from_min_max(
        pos2(rc.left(), rc.top() - st.scroll),
        pos2(rc.right() - if max > 0.0 { bar } else { 0.0 }, rc.bottom()),
    );
    let clip = ui.clip_rect();
    ui.set_clip_rect(clip.intersect(winui::rect(rc)));
    let drawn = contents(ui, room, s, st);
    st.total = drawn.bottom + st.scroll - rc.top();
    if max > 0.0 {
        if !drawn.list_scrolls && ui.rect_contains_pointer(winui::rect(rc)) {
            st.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let track = Rect::from_min_max(pos2(rc.right() - bar, rc.top()), rc.max);
        crate::scrollbar::bar(
            ui,
            egui::Id::unique("search-details-scroll"),
            winui::rect(track),
            true,
            st.total,
            rc.height(),
            40.0,
            &mut st.scroll,
        );
        st.scroll = st.scroll.clamp(0.0, max);
    }
    ui.set_clip_rect(clip);
    drawn.asked
}

/// What [`contents`] drew.
struct Drawn {
    asked: Asked,
    /// Where it ends, the room under it included.
    bottom: f32,
    /// The pointer is over the files, which have more rows than show: the wheel is theirs.
    list_scrolls: bool,
}

/// A file's row in the pane, and how many show at least (the pane scrolls rather than show
/// fewer).
const FILE_H: f32 = 22.0;
const FILES_LEAST: usize = 5;

/// The pane's contents from the top of `rc` (above the pane when scrolled) to its bottom, or
/// past it where that leaves no room for the files.
fn contents(ui: &mut Ui, rc: Rect, s: Shown, st: &mut PaneState) -> Drawn {
    let mut asked = Asked::default();
    let hit = s.hit;
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let (left, right) = (rc.left() + PAD, rc.right() - PAD);
    let mut y = rc.top() + PAD;

    // Its name, in bold, on up to three lines.
    let bold = winui::tahoma_bold();
    for line in wrap(&p, &bold, &hit.name, right - left, 3) {
        y += LINE;
        winui::text_font(
            &p,
            bold.clone(),
            left,
            y,
            &crate::i18n::isolate(&line),
            c.text,
        );
    }

    // Type, size, files.
    let files_n = crate::i18n::tn(
        hit.files,
        // i18n: Search: how many files a torrent holds; {n} a number
        "{n} file",
        "{n} files",
    );
    let mut facts = vec![words::kind(hit.kind).to_owned()];
    if hit.size > 0 {
        facts.push(crate::model::size(hit.size));
    }
    if hit.files > 0 {
        facts.push(files_n);
    }
    y += LINE + 2.0;
    winui::text_fit(&p, left, y, &facts.join(" \u{00b7} "), c.muted, right);

    // Add torrent, Watch now, its magnet link: in reach before anything long.
    y += 12.0;
    let files_known: Vec<File> = match (s.files, s.details) {
        (Some(Files::Got(all)), _) => all.clone(),
        (_, Some(d)) => d.files.clone(),
        _ => Vec::new(),
    };
    let watchable = if files_known.is_empty() {
        matches!(hit.kind, Kind::Video | Kind::Audio)
    } else {
        playable_files(&files_known)
    };
    let add_w = winui::button_width(&p, "Add torrent...", 96.0);
    let watch_w = winui::button_width(&p, "Watch now", 84.0);
    if winui::button_light(
        ui,
        winui::rect(Rect::from_min_size(pos2(left, y), vec2(add_w, 25.0))),
        // i18n: Search: the details pane's button: opens Add torrent with this torrent
        "Add torrent...",
        ButtonKind::Default,
        false,
    )
    .clicked()
    {
        asked.add = true;
    }
    if winui::button_light(
        ui,
        winui::rect(Rect::from_min_size(
            pos2(left + add_w + 8.0, y),
            vec2(watch_w, 25.0),
        )),
        // i18n: Search: the details pane's button: plays the torrent at once in the Dannex Player without saving it (as Add torrent's Watch now)
        "Watch now",
        if watchable {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        },
        false,
    )
    .clicked()
        && watchable
    {
        asked.watch = true;
    }
    let copy = crate::i18n::t("Copy magnet link");
    let after = left + add_w + 8.0 + watch_w + 12.0;
    let (cx, cy) = if after + winui::text_width(&p, copy) <= right {
        (after, y + 17.0)
    } else {
        y += 25.0 + 4.0;
        (left, y + 14.0)
    };
    if winui::link(ui, &p, cx, cy, copy, "search-copy") {
        asked.copy = true;
    }
    y += 25.0 + 8.0;

    // What its name says: quality, source, codec, languages, episode.
    let r = release::of(&hit.name);
    let mut tags: Vec<(String, egui::Color32)> = Vec::new();
    if r.poor() {
        // i18n: Search: a torrent filmed with a camera in a cinema (its picture and sound are poor)
        tags.push((crate::i18n::t("Cam copy").to_owned(), c.warning));
    }
    for q in [r.quality, r.codec].into_iter().flatten() {
        tags.push((q.to_owned(), c.text));
    }
    if let Some(src) = r.source.filter(|_| !r.poor()) {
        tags.push((words::release_source(src).to_owned(), c.text));
    }
    if r.hdr {
        tags.push(("HDR".to_owned(), c.text));
    }
    if let Some(e) = &r.episode {
        tags.push((e.clone(), c.text));
    }
    for a in &r.audio {
        tags.push(((*a).to_owned(), c.muted));
    }
    for l in &r.languages {
        tags.push((words::release_language(l).to_owned(), c.text));
    }
    if r.subtitles {
        // i18n: Search: a tag in the details pane: the torrent's name says it has subtitles
        tags.push((crate::i18n::t("Subtitles").to_owned(), c.muted));
    }
    if !tags.is_empty() {
        y += LINE - 2.0;
        let mut x = left;
        for (t, ink) in &tags {
            match tag(&p, x, y, t, *ink, right) {
                Some(next) => x = next,
                None => break,
            }
        }
        y += 6.0;
    }

    // A film's picture and story.
    if hit.kind == Kind::Video && !hit.adult {
        let at = Rect::from_min_max(pos2(left, y + 8.0), pos2(right, rc.bottom()));
        let card = st.film(hit, &files_known);
        let (high, page) = crate::films::beside(card, ui, at, s.films);
        if high > 0.0 {
            y += high + 10.0;
        }
        asked.page = page;
    }

    // The swarm: seeds in colour, how fresh, Check now.
    y += LINE;
    let dot = match hit.seeds {
        Some(n) if n >= 10 => c.success,
        Some(n) if n > 0 => c.warning,
        _ => c.muted,
    };
    // While the DHT is asked, the dot turns (item 27).
    if s.checking {
        crate::loading::spinner(ui, pos2(winui::mx(left + 4.0), y - 4.0), 4.5);
    } else {
        p.circle_filled(pos2(winui::mx(left + 4.0), y - 4.0), 4.0, dot);
    }
    let swarm = match (s.checking, words::swarm(hit.seeds, hit.leechers)) {
        // i18n: Search: the details pane while DDM asks the DHT how many share the torrent
        (true, _) => crate::i18n::t("Asking the DHT...").to_owned(),
        (false, Some(sw)) => match hit.checked {
            Some(at) => crate::i18n::fmt(
                // i18n: Search: the details pane: a torrent's swarm and when it was checked; {swarm} "12 seeds, 40 peers", {when} "5 min ago"
                crate::i18n::t("{swarm}, checked {when}"),
                &[("swarm", &sw), ("when", &words::ago(at, s.now))],
            ),
            None => sw,
        },
        // i18n: Search: the details pane: how many share the torrent isn't known yet
        (false, None) => crate::i18n::t("Seeds not known yet").to_owned(),
    };
    // i18n: Search: the details pane's link: asks the DHT now how many share the torrent
    let check = crate::i18n::t("Check now");
    let link_w = winui::text_width(&p, check);
    let sx = left + 14.0;
    winui::text_fit(&p, sx, y, &swarm, c.text, right - link_w - 10.0);
    if !s.checking && hit.source.is_none() {
        let x = (sx + winui::text_width(&p, &swarm) + 10.0).min(right - link_w);
        if winui::link(ui, &p, x, y, check, "search-check") {
            asked.check = true;
        }
    }

    // When it was found, and where from.
    y += LINE;
    let found = match &hit.source {
        Some(src) => crate::i18n::fmt(
            // i18n: Search: the details pane: a result from a source beside the index ({origin}: an indexer the person added, "Internet Archive"), and its date there ({when})
            crate::i18n::t("From {origin}, {when}"),
            &[
                ("origin", &crate::i18n::isolate(src)),
                ("when", &words::ago(hit.added, s.now)),
            ],
        ),
        None => crate::i18n::fmt(
            // i18n: Search: the details pane: when DDM found the torrent on the DHT ({when}: "5 min ago", a date) and how many times nodes named it since ({times}: a number)
            crate::i18n::t("Found {when}, named {times} times"),
            &[
                ("when", &words::ago(hit.added, s.now)),
                ("times", &crate::i18n::count(hit.times_seen.into())),
            ],
        ),
    };
    winui::text_fit(&p, left, y, &found, c.muted, right);
    if hit.source.is_none() {
        y += LINE;
        let source = if hit.verified {
            // i18n: Search: the details pane: where the torrent's peers come from (a torrent found on the DHT names no tracker), and that its names were checked against its hash
            crate::i18n::t("No tracker: peers come from the DHT. Names checked.")
        } else {
            // i18n: Search: the details pane: where the torrent's peers come from (no tracker), its names as a peer gave them, not checked yet
            crate::i18n::t("No tracker: peers come from the DHT.")
        };
        winui::text_fit(&p, left, y, source, c.muted, right);
    }

    // Its files, as a tree.
    y += 30.0;
    // i18n: Search: the details pane's heading over the torrent's files
    winui::text_font(
        &p,
        winui::tahoma_bold(),
        left,
        y,
        crate::i18n::t("Files"),
        c.text,
    );
    let note = match s.files {
        // i18n: Search: the details pane while the whole list of a torrent's files comes from its peers (the index keeps only its first files)
        Some(Files::Loading) => Some(crate::i18n::t("Getting the whole list from its peers...")),
        // i18n: Search: the details pane: no peer gave the whole list of files now; the first files show
        Some(Files::Failed) => Some(crate::i18n::t("Its peers didn't answer: its first files.")),
        _ => None,
    };
    if let Some(n) = note {
        let mut hx =
            left + winui::text_width_font(&p, winui::tahoma_bold(), crate::i18n::t("Files")) + 10.0;
        if matches!(s.files, Some(Files::Loading)) {
            crate::loading::spinner(ui, pos2(winui::mx(hx + 5.0), y - 4.0), 4.5);
            hx += 16.0;
        }
        winui::text_fit(&p, hx, y, n, c.muted, right);
    }
    y += 8.0;
    // Its details on their way from the index: its files' rows to come, as bones.
    let coming = s.details.is_none() && hit.source.is_none() && hit.files > 0;
    let lines = tree::lines(&files_known, &st.closed);
    let more = hit.files.saturating_sub(files_known.len() as u64);
    let n = lines.len() + usize::from(more > 0);
    let least = match (files_known.is_empty(), coming) {
        (true, true) => FILES_LEAST.min(hit.files as usize),
        (true, false) => 1,
        (false, _) => FILES_LEAST.min(n),
    };
    let least = y + FILE_H * least as f32 + 2.0;
    let list = Rect::from_min_max(pos2(left, y), pos2(right, least.max(rc.bottom() - 8.0)));
    let drawn = |asked, list_scrolls| Drawn {
        asked,
        bottom: list.bottom() + 8.0,
        list_scrolls,
    };
    if files_known.is_empty()
        && let Some(alpha) =
            crate::loading::shown(ui, egui::Id::unique("search-files-coming"), coming)
    {
        let area = winui::rect(list.shrink2(vec2(1.0, 1.0)));
        crate::loading::rows(ui, &p, area, FILE_H, &FILE_BONES, c.list, alpha);
    }
    if files_known.is_empty() {
        if hit.source.is_some() {
            // i18n: Search: the details pane: a source's result whose files show once Add torrent has its metadata
            let why = crate::i18n::t("Its files show in Add torrent.");
            winui::text_fit(&p, left, y + 18.0, why, c.muted, right);
        }
        return drawn(asked, false);
    }
    st.rows.name = crate::i18n::t("Files");
    let mut toggle: Option<String> = None;
    winui::row_list(
        ui,
        "search-files",
        winui::rect(list),
        n,
        FILE_H,
        &mut st.rows,
        |ui, clip, i, row, look| {
            let base = row.top() + 15.0;
            if i == lines.len() {
                let s = crate::i18n::tn(
                    more,
                    // i18n: Search: the last line of a torrent's file list when only its first files are known; {n} how many more
                    "and {n} more file",
                    "and {n} more files",
                );
                winui::text_fit(clip, row.left() + 6.0, base, &s, c.muted, row.right() - 6.0);
                return;
            }
            let l = &lines[i];
            let indent = 14.0 * l.depth as f32;
            look.name = format!("{}, {}", l.name, crate::model::size(l.size));
            let size = crate::model::size(l.size);
            let (sw, _) = winui::text_right(
                clip,
                row.right() - 6.0,
                base,
                &size,
                if look.selected { look.ink } else { c.muted },
            );
            let x = row.left() + 4.0 + indent;
            match &l.folder {
                Some((path, _)) => {
                    let sign = if l.closed { "\u{25b8}" } else { "\u{25be}" };
                    winui::text(clip, x, base, sign, look.ink);
                    crate::fileicons::paint_at(
                        ui,
                        clip,
                        crate::fileicons::Kind::Folder,
                        pos2(x + 12.0, row.top() + 3.0),
                        16.0,
                    );
                    if ui.input(|inp| inp.pointer.primary_clicked())
                        && ui.rect_contains_pointer(winui::rect(Rect::from_min_size(
                            pos2(x, row.top()),
                            vec2(28.0, row.height()),
                        )))
                    {
                        toggle = Some(path.clone());
                    }
                    winui::text_fit(
                        clip,
                        x + 12.0 + crate::fileicons::INDENT,
                        base,
                        &crate::i18n::isolate(&l.name),
                        look.ink,
                        row.right() - 12.0 - sw.width(),
                    );
                }
                None => {
                    crate::fileicons::paint_at(
                        ui,
                        clip,
                        crate::fileicons::Kind::File(&l.path),
                        pos2(x, row.top() + 3.0),
                        16.0,
                    );
                    winui::text_fit(
                        clip,
                        x + crate::fileicons::INDENT,
                        base,
                        &crate::i18n::isolate(&l.name),
                        look.ink,
                        row.right() - 12.0 - sw.width(),
                    );
                }
            }
        },
    );
    if let Some(path) = toggle
        && !st.closed.remove(&path)
    {
        st.closed.insert(path);
    }
    let own = FILE_H * n as f32 + 2.0 > list.height();
    let over = own && ui.rect_contains_pointer(winui::rect(list));
    drawn(asked, over)
}

/// `s` wrapped to `room` in `font`: at spaces, or anywhere in a word too long for a line; at
/// most `max` lines, the last ending in "..." when there was more.
fn wrap(p: &egui::Painter, font: &FontId, s: &str, room: f32, max: usize) -> Vec<String> {
    let width = |t: &str| winui::text_width_font(p, font.clone(), t);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_inclusive([' ', '.', '_', '-']) {
        let tried = format!("{cur}{word}");
        if width(tried.trim_end()) <= room || cur.is_empty() && width(word) <= room {
            cur = tried;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        // A word longer than a line: cut between characters.
        let mut piece = String::new();
        for ch in word.chars() {
            piece.push(ch);
            if width(&piece) > room {
                piece.pop();
                lines.push(std::mem::take(&mut piece));
                piece.push(ch);
            }
        }
        cur = piece;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max {
        let rest: String = lines[max - 1..].concat();
        lines.truncate(max - 1);
        lines.push(winui::ellipsize(p, font, &rest, room));
    }
    lines.iter().map(|l| l.trim_end().to_owned()).collect()
}

#[cfg(test)]
#[test]
fn a_low_window_scrolls_the_pane_instead_of_dropping_its_files() {
    let sample = super::sample::results();
    let d = &sample.details[0];
    let mut st = PaneState::default();
    let ctx = egui::Context::default();
    let mut defs = egui::FontDefinitions::default();
    winui::install_fonts(&mut defs, None);
    ctx.set_fonts(defs);
    let draw = |st: &mut PaneState, high: f32, wheel: f32| {
        let over = egui::Event::PointerMoved(pos2(100.0, 20.0));
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -wheel),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Trackpad,
            phase: egui::TouchPhase::Move,
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH, 700.0))),
            events: if wheel > 0.0 {
                vec![over, turn]
            } else {
                vec![over]
            },
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let shown = Shown {
                hit: &d.hit,
                details: Some(d),
                files: None,
                checking: false,
                now: d.hit.added,
                films: crate::films::Ask::Never,
            };
            let rc = Rect::from_min_size(pos2(0.0, 0.0), vec2(WIDTH, high));
            show(ui, rc, shown, st);
        });
        out.textures_delta.clear();
    };
    // All of it in a high one: it takes the room there is and nothing scrolls.
    draw(&mut st, 600.0, 0.0);
    draw(&mut st, 600.0, 50.0);
    assert_eq!((st.total, st.scroll), (600.0, 0.0));
    // A low one: its files' three rows are under its edge, a turn of the wheel away.
    draw(&mut st, 200.0, 0.0);
    let total = st.total;
    assert!(total > 200.0 + 3.0 * FILE_H, "{total}");
    for _ in 0..40 {
        draw(&mut st, 200.0, 60.0);
    }
    assert_eq!(st.scroll, st.total - 200.0);
    assert!((st.total - total).abs() < 40.0, "{} {total}", st.total);
    // Room again: back at its top.
    draw(&mut st, 600.0, 0.0);
    draw(&mut st, 600.0, 0.0);
    assert_eq!(st.scroll, 0.0);
}
