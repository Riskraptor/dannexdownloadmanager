//! The details pane beside the results: the selected torrent's name, type, size and files,
//! its swarm as the DHT last said (and Check now), when it was found and how often seen, Add
//! torrent and Watch now, its magnet link, and its files.

use egui::{FontId, Rect, Ui, pos2};
use mdm_search::{Details, Hit};

use crate::winui::{self, ButtonKind};

use super::{results, words};

/// The pane's width (English), the results get the rest.
pub const WIDTH: f32 = 320.0;
const PAD: f32 = 14.0;
const LINE: f32 = 18.0;

/// What a click in the pane asked for.
#[derive(Default)]
pub struct Asked {
    pub add: bool,
    pub watch: bool,
    pub copy: bool,
    pub check: bool,
}

/// Whether a torrent has a file the Dannex Player plays (Watch now).
pub fn playable(d: &Details) -> bool {
    d.files
        .iter()
        .any(|f| crate::app::player::playable(std::path::Path::new(&f.path)))
}

/// The pane in `rc` (English) for `hit`, with its files once read (`details`).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    rc: Rect,
    hit: &Hit,
    details: Option<&Details>,
    checking: bool,
    files: &mut winui::RowList,
    now: i64,
) -> Asked {
    let mut asked = Asked::default();
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    p.rect_filled(winui::rect(rc), 0.0, c.list);
    p.rect_filled(
        winui::rect(Rect::from_min_max(
            rc.min,
            pos2(rc.left() + 1.0, rc.bottom()),
        )),
        0.0,
        c.grid,
    );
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
    y += 6.0;

    // Type, size, files.
    let files_n = crate::i18n::tn(
        hit.files,
        // i18n: Search: how many files a torrent holds; {n} a number
        "{n} file",
        "{n} files",
    );
    let facts = format!(
        "{} \u{00b7} {} \u{00b7} {}",
        words::kind(hit.kind),
        crate::model::size(hit.size),
        files_n
    );
    y += LINE;
    winui::text_fit(&p, left, y, &facts, c.muted, right);

    // The swarm, and Check now.
    y += LINE;
    let swarm = match (checking, words::swarm(hit.seeds, hit.leechers)) {
        // i18n: Search: the details pane while DDM asks the DHT how many share the torrent
        (true, _) => crate::i18n::t("Asking the DHT...").to_owned(),
        (false, Some(s)) => match hit.checked {
            Some(at) => format!("{s} \u{00b7} {}", words::ago(at, now)),
            None => s,
        },
        // i18n: Search: the details pane: how many share the torrent isn't known yet
        (false, None) => crate::i18n::t("Seeds not known yet").to_owned(),
    };
    // i18n: Search: the details pane's link: asks the DHT now how many share the torrent
    let check = crate::i18n::t("Check now");
    let link_w = winui::text_width(&p, check);
    winui::text_fit(&p, left, y, &swarm, c.muted, right - link_w - 10.0);
    if !checking {
        let x = (left + winui::text_width(&p, &swarm) + 10.0).min(right - link_w);
        if winui::link(ui, &p, x, y, check, "search-check") {
            asked.check = true;
        }
    }

    // When it was found, and how often the DHT named it since.
    y += LINE;
    let found = crate::i18n::fmt(
        // i18n: Search: the details pane: when DDM found the torrent on the DHT ({when}: "5 min ago", a date) and how many times nodes named it since ({times}: a number)
        crate::i18n::t("Found {when}, named {times} times"),
        &[
            ("when", &words::ago(hit.added, now)),
            ("times", &crate::i18n::integer(hit.times_seen.into())),
        ],
    );
    winui::text_fit(&p, left, y, &found, c.muted, right);
    y += LINE;
    // Trackers: the DHT's torrents carry none; their peers come from the DHT.
    let source = if hit.verified {
        // i18n: Search: the details pane: where the torrent's peers come from (a torrent found on the DHT names no tracker), and that its names were checked against its hash
        crate::i18n::t("No tracker: peers come from the DHT. Names checked.")
    } else {
        // i18n: Search: the details pane: where the torrent's peers come from (no tracker), its names as a peer gave them, not checked yet
        crate::i18n::t("No tracker: peers come from the DHT.")
    };
    winui::text_fit(&p, left, y, source, c.muted, right);

    // Add torrent, Watch now.
    y += 14.0;
    let watchable = details.is_some_and(playable);
    let add_w = winui::button_width(&p, "Add torrent...", 96.0);
    let watch_w = winui::button_width(&p, "Watch now", 84.0);
    if winui::button_light(
        ui,
        winui::rect(Rect::from_min_size(pos2(left, y), egui::vec2(add_w, 25.0))),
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
            egui::vec2(watch_w, 25.0),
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
    // Its magnet link, after the buttons when it fits there, else under them.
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
    y += 25.0;

    // Its files.
    y += 26.0;
    // i18n: Search: the details pane's heading over the torrent's files
    winui::text_font(
        &p,
        winui::tahoma_bold(),
        left,
        y,
        crate::i18n::t("Files"),
        c.text,
    );
    y += 8.0;
    let list = Rect::from_min_max(pos2(left, y), pos2(right, rc.bottom() - 8.0));
    if list.height() < results::ROW_H {
        return asked;
    }
    let Some(d) = details else {
        return asked;
    };
    files.name = crate::i18n::t("Files");
    let all = d.files.len();
    let more = hit.files.saturating_sub(all as u64);
    let n = all + usize::from(more > 0);
    winui::row_list(
        ui,
        "search-files",
        winui::rect(list),
        n,
        22.0,
        files,
        |ui, clip, i, row, look| {
            let base = row.top() + 15.0;
            if i == all {
                let s = crate::i18n::tn(
                    more,
                    // i18n: Search: the last line of a torrent's file list when it holds more files than DDM keeps; {n} how many more
                    "and {n} more file",
                    "and {n} more files",
                );
                winui::text_fit(clip, row.left() + 6.0, base, &s, c.muted, row.right() - 6.0);
                return;
            }
            let f = &d.files[i];
            look.name = format!("{}, {}", f.path, crate::model::size(f.size));
            let size = crate::model::size(f.size);
            let (sw, _) = winui::text_right(
                clip,
                row.right() - 6.0,
                base,
                &size,
                if look.selected { look.ink } else { c.muted },
            );
            crate::fileicons::paint_at(
                ui,
                clip,
                crate::fileicons::Kind::File(&f.path),
                pos2(row.left() + 4.0, row.top() + 3.0),
                16.0,
            );
            winui::text_fit(
                clip,
                row.left() + 4.0 + crate::fileicons::INDENT,
                base,
                &crate::i18n::isolate(&f.path),
                look.ink,
                row.right() - 12.0 - sw.width(),
            );
        },
    );
    asked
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
