//! The Find subtitles window: the video and what its name says, the language, the subtitles
//! found (synced to this file first, the language, the release, how many downloaded them, where
//! from), Use and Close; the outcome in one line ("Subtitles: English ✓", closing by itself).

use mdm_tools::subtitles_find::{Source, langs};

use super::job::{Job, Stage};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

const W: f32 = 640.0;
const H: f32 = 400.0;
const ROW: f32 = 22.0;
const LIST_Y: f32 = 112.0;
const LIST_H: f32 = H - LIST_Y - 52.0;
/// The columns (English x within a row): the synced mark, language, release, downloads (its
/// right edge), source.
const COL_LANG: f32 = 10.0;
const COL_RELEASE: f32 = 132.0;
const COL_DOWNLOADS: f32 = 486.0;
const COL_SOURCE: f32 = 496.0;
/// The most languages the picker offers (the wanted ones first): a menu fits the screen.
const PICKER: usize = 20;
/// While the sites are asked, the rows to come in the columns' places: a language, a release,
/// a count, a site.
const BONES: [crate::loading::Col; 4] = [
    crate::loading::Col::text(COL_LANG, 90.0),
    crate::loading::Col::text(COL_RELEASE, 280.0),
    crate::loading::Col::text(COL_DOWNLOADS - 44.0, 40.0),
    crate::loading::Col::text(COL_SOURCE, 84.0),
];

/// The window's own state.
#[derive(Default)]
pub struct Ui {
    pub rows: winui::RowList,
    /// The OpenSubtitles account's window is open.
    pub account: Option<super::account::Form>,
}

/// What the person did.
pub enum Act {
    Close,
    Pick(usize),
    Language(String),
    Account,
}

/// "S02E05 · 2017 · 1080p · WEB-DL · NTb": what was read from the video's name.
fn details(job: &Job) -> String {
    let Some(q) = &job.query else {
        return String::new();
    };
    let n = &q.name;
    let mut parts: Vec<String> = Vec::new();
    if let Some((s, e)) = n.episode {
        parts.push(format!("S{s:02}E{e:02}"));
    }
    if let Some(y) = n.year {
        parts.push(y.to_string());
    }
    if let Some(r) = n.resolution {
        parts.push(format!("{r}p"));
    }
    if let Some(s) = n.source {
        parts.push(
            match s {
                Source::Web => "WEB",
                Source::BluRay => "BluRay",
                Source::Tv => "HDTV",
                Source::Dvd => "DVD",
            }
            .to_owned(),
        );
    }
    if let Some(g) = &n.group {
        parts.push(g.clone());
    }
    parts.join(" · ")
}

/// The languages offered: those searched first, then the others in the table's order.
fn picker(job: &Job) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = job
        .langs
        .iter()
        .filter_map(|code| langs::all().find(|c| c == code))
        .collect();
    for c in langs::all() {
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v.truncate(PICKER);
    v
}

/// The outcome line: what it does now, or how it ended; its colour.
fn status(job: &Job) -> (String, egui::Color32) {
    match &job.stage {
        // i18n: Find subtitles window, while the subtitle sites are asked
        Stage::Searching => (crate::i18n::t("Searching...").to_owned(), winui::MUTED()),
        Stage::Choosing => {
            let synced = job
                .ui
                .rows
                .selected
                .and_then(|i| job.found.get(i))
                .is_some_and(|c| c.hash_match);
            if synced {
                (
                    // i18n: Find subtitles window: the subtitle selected was found by the video file's own fingerprint, so it is timed to this very file
                    crate::i18n::t("Synced to this file").to_owned(),
                    winui::SUCCESS(),
                )
            } else {
                (
                    crate::i18n::tn(
                        job.found.len() as u64,
                        // i18n: Find subtitles window: how many subtitles were found
                        "{n} found",
                        "{n} found",
                    ),
                    winui::MUTED(),
                )
            }
        }
        // i18n: Find subtitles window, while the subtitle picked is downloaded
        Stage::Fetching(_) => (
            crate::i18n::t("Getting subtitles...").to_owned(),
            winui::MUTED(),
        ),
        Stage::Done(lang) => (super::job::done_words(lang), winui::SUCCESS()),
        Stage::Nothing(why) => (why.clone(), winui::MUTED()),
        Stage::Failed(why) => (why.clone(), winui::ERROR()),
    }
}

/// Draw the window; what the person did.
pub fn draw(ctx: &egui::Context, job: &mut Job) -> Option<Act> {
    let mut act = None;
    let name = job.target.as_ref().map(|t| t.name()).unwrap_or_default();
    let details = details(job);
    let codes = picker(job);
    let names: Vec<&str> = codes.iter().map(|c| langs::native(c)).collect();
    let current = job
        .langs
        .first()
        .and_then(|l| codes.iter().position(|c| c == l))
        .unwrap_or(0);
    let (line, ink) = status(job);
    let choosing = job.stage == Stage::Choosing;
    let out = window(
        ctx,
        "find-subtitles",
        // i18n: window title: subtitles looked for on subtitle sites for a video (the list's right-click, D in the Dannex Player)
        "Find subtitles",
        [W, H],
        false,
        winui::BG(),
        |ui, o| {
            let p = ui.painter().clone();
            // The video, and what its name says.
            let shown = winui::ellipsize(&p, &winui::tahoma_bold(), &name, W - 32.0);
            winui::text_font(
                &p,
                winui::tahoma_bold(),
                o.x + 16.0,
                o.y + 26.0,
                &shown,
                winui::TEXT(),
            );
            winui::text_fit(
                &p,
                o.x + 16.0,
                o.y + 46.0,
                &details,
                winui::MUTED(),
                o.x + W - 16.0,
            );
            // The language.
            // i18n: Find subtitles window: label before the drop-down of the subtitles' language
            let label = crate::i18n::t("Language");
            winui::text(&p, o.x + 16.0, o.y + 82.0, label, winui::TEXT());
            let combo_x = 16.0 + winui::text_width(&p, label).ceil() + 10.0;
            let busy = matches!(job.stage, Stage::Searching | Stage::Fetching(_));
            if let Some(i) = winui::combo_light(
                ui,
                r(o, combo_x, 68.0, 200.0, 24.0),
                &names,
                current,
                !busy,
                "find-subtitles-language",
            ) && let Some(code) = codes.get(i)
            {
                act = Some(Act::Language((*code).to_owned()));
            }
            // The person's own OpenSubtitles account (films need it: Gestdown has series).
            let link = if job.account {
                // i18n: Find subtitles window: link to the person's OpenSubtitles account settings (an account is set)
                "OpenSubtitles account"
            } else {
                // i18n: Find subtitles window: link that adds the person's own OpenSubtitles API key (needed for films)
                "Add OpenSubtitles..."
            };
            let lw = winui::text_width(&p, crate::i18n::t(link));
            if winui::link(
                ui,
                &p,
                o.x + W - 16.0 - lw,
                o.y + 82.0,
                link,
                "find-subtitles-account",
            ) {
                act = Some(Act::Account);
            }
            // The column titles.
            let heads = [
                (COL_LANG, crate::i18n::t("Language")),
                // i18n: Find subtitles window: column title, the release (copy of the video) a subtitle was made for
                (COL_RELEASE, crate::i18n::t("Release")),
                // i18n: Find subtitles window: column title, the subtitle site it comes from
                (COL_SOURCE, crate::i18n::t("Source")),
            ];
            for (x, h) in heads {
                winui::text(&p, o.x + 16.0 + x, o.y + LIST_Y - 6.0, h, winui::MUTED());
            }
            // i18n: Find subtitles window: column title, how many people downloaded a subtitle
            let dl = crate::i18n::t("Downloads");
            winui::text_right(
                &p,
                o.x + 16.0 + COL_DOWNLOADS,
                o.y + LIST_Y - 6.0,
                dl,
                winui::MUTED(),
            );
            // The subtitles found.
            job.ui.rows.name = crate::i18n::t("Subtitles");
            let found = &job.found;
            let fetching = match job.stage {
                Stage::Fetching(i) => Some(i),
                _ => None,
            };
            let ev = winui::row_list(
                ui,
                "find-subtitles-list",
                r(o, 16.0, LIST_Y, W - 32.0, LIST_H),
                found.len(),
                ROW,
                &mut job.ui.rows,
                |_ui, clip, i, row, look| {
                    let c = &found[i];
                    let base = row.top() + 15.0;
                    let dim = |col| if look.selected { look.ink } else { col };
                    let lang = langs::native(&c.lang);
                    look.name = format!("{lang}, {}", c.release);
                    let mut x = row.left() + COL_LANG;
                    let drawn = winui::text(clip, x, base, lang, look.ink);
                    x += drawn.width() + 6.0;
                    if c.hearing_impaired {
                        // i18n: Find subtitles window: a short mark beside a subtitle's language: made for the hearing impaired (sound descriptions); keep it two or three letters
                        let hi = crate::i18n::t("HI");
                        winui::text_fit(
                            clip,
                            x,
                            base,
                            hi,
                            dim(winui::MUTED()),
                            row.left() + COL_RELEASE - 6.0,
                        );
                    }
                    let mut rx = row.left() + COL_RELEASE;
                    if c.hash_match {
                        // i18n: Find subtitles window: a short mark before a subtitle timed to this very video file (found by its fingerprint)
                        let mark = crate::i18n::t("Synced");
                        let drawn = winui::text(clip, rx, base, mark, dim(winui::SUCCESS()));
                        rx += drawn.width() + 8.0;
                    }
                    let release = if c.release.is_empty() {
                        &c.title
                    } else {
                        &c.release
                    };
                    winui::text_fit(
                        clip,
                        rx,
                        base,
                        release,
                        look.ink,
                        row.left() + COL_DOWNLOADS - 64.0,
                    );
                    let count = match (c.downloads, c.rating) {
                        (Some(d), _) => crate::i18n::integer(d),
                        (None, Some(r)) => format!("★ {}", crate::i18n::decimal(f64::from(r), 1)),
                        _ => String::new(),
                    };
                    let count = if fetching == Some(i) {
                        "…".to_owned()
                    } else {
                        count
                    };
                    winui::text_right(
                        clip,
                        row.left() + COL_DOWNLOADS,
                        base,
                        &count,
                        dim(winui::MUTED()),
                    );
                    winui::text_fit(
                        clip,
                        row.left() + COL_SOURCE,
                        base,
                        c.source(),
                        dim(winui::MUTED()),
                        row.right() - 8.0,
                    );
                },
            );
            // Asking the sites: the rows to come, as bones with the sheen (not an empty list
            // over a bare "Searching...").
            let searching = job.stage == Stage::Searching && job.found.is_empty();
            if let Some(alpha) =
                crate::loading::shown(ui, egui::Id::unique("find-subtitles-searching"), searching)
            {
                let inner = r(o, 16.0, LIST_Y, W - 32.0, LIST_H).shrink(1.0);
                crate::loading::rows(ui, &p, inner, ROW, &BONES, winui::FIELD(), alpha);
            }
            // The outcome, and what went wrong at a provider.
            let mut text = line.clone();
            for n in &job.notes {
                text.push_str(" · ");
                text.push_str(n);
            }
            let (ux, uw) = winui::buttons_to_right(
                &p,
                W - 16.0,
                8.0,
                &[("Use", 87.0), ("Close", 87.0)],
                160.0,
            )[0];
            winui::text_fit(&p, o.x + 16.0, o.y + H - 22.0, &text, ink, o.x + ux - 12.0);
            let closes = winui::buttons_to_right(
                &p,
                W - 16.0,
                8.0,
                &[("Use", 87.0), ("Close", 87.0)],
                160.0,
            )[1];
            let picked = job.ui.rows.selected.filter(|i| *i < job.found.len());
            if winui::button(
                ui,
                r(o, ux, H - 36.0, uw, 23.0),
                // i18n: Find subtitles window: button that downloads the subtitle selected, saves it beside the video and shows it in the player
                "Use",
                if choosing && picked.is_some() {
                    ButtonKind::Default
                } else {
                    ButtonKind::Disabled
                },
                false,
                None,
            )
            .clicked()
                && let Some(i) = picked
            {
                act = Some(Act::Pick(i));
            }
            if winui::button(
                ui,
                r(o, closes.0, H - 36.0, closes.1, 23.0),
                "Close",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked()
            {
                act = Some(Act::Close);
            }
            if choosing && let Some(i) = ev.double_clicked.or(ev.entered) {
                act = Some(Act::Pick(i));
            }
            if choosing
                && act.is_none()
                && winui::enter_pressed(ui)
                && let Some(i) = picked
            {
                act = Some(Act::Pick(i));
            }
            if winui::escape_pressed(ui) {
                return Outcome::<()>::Closed;
            }
            Outcome::Open
        },
    );
    if matches!(out, Outcome::Closed) {
        return Some(Act::Close);
    }
    act
}
