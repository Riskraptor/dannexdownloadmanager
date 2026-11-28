//! Each file said in a few words (an episode, a sample, subtitles and their language), and
//! Quick select's menu: the choices that make sense for what the torrent holds.

use super::*;

/// "Quick select" with room for its menu's arrow (`menu_arrow`), in this language.
pub(crate) fn quick_label() -> String {
    // i18n: Add torrent, a button opening a menu of quick choices (a season, the videos only, without samples and extras...)
    format!("{}    ", crate::i18n::t("Quick select"))
}

/// The arrow of a button that opens a menu, at its trailing edge (`rc` on screen).
pub(crate) fn menu_arrow(p: &egui::Painter, rc: Rect, on: bool) {
    let x = if winui::rtl() {
        rc.left() + 11.0
    } else {
        rc.right() - 11.0
    };
    let y = rc.center().y + 1.0;
    let color = if on { winui::TEXT() } else { winui::MUTED() };
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(x - 3.5, y - 2.0),
            pos2(x + 3.5, y - 2.0),
            pos2(x, y + 2.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// What a file is, said plainly (the file lists' Type column, `media::label`).
pub(crate) fn label_text(label: Label) -> String {
    use crate::i18n::{fmt, integer, t};
    match label {
        Label::Episode(e) if e.season == 0 => fmt(
            // i18n: a torrent's file: a series' special episode (not in a season); {episode} = its number
            t("Special {episode}"),
            &[("episode", &integer(e.episode.into()))],
        ),
        Label::Episode(e) if e.last > e.episode => fmt(
            // i18n: a torrent's file, short: episodes {first} to {last} of season {season} in one video ("S1 · E1–2")
            t("S{season} · E{first}–{last}"),
            &[
                ("season", &integer(e.season.into())),
                ("first", &integer(e.episode.into())),
                ("last", &integer(e.last.into())),
            ],
        ),
        Label::Episode(e) => fmt(
            // i18n: a torrent's file, short: season {season}, episode {episode} of a series ("S1 · E2")
            t("S{season} · E{episode}"),
            &[
                ("season", &integer(e.season.into())),
                ("episode", &integer(e.episode.into())),
            ],
        ),
        // i18n: a torrent's file: a video (not a series' episode, sample or extra)
        Label::Video => t("Video").to_owned(),
        // i18n: a torrent's file: the few seconds of a video a release comes with to show its quality
        Label::Sample => t("Sample").to_owned(),
        // i18n: a torrent's file: a bonus (a trailer, a featurette, a creditless opening, screenshots...)
        Label::Extra => t("Extra").to_owned(),
        Label::Subtitle(Some(code)) => fmt(
            // i18n: a torrent's file: subtitles in a language ("Subtitles · English")
            t("Subtitles · {language}"),
            &[("language", language_name(code))],
        ),
        // i18n: a torrent's file: subtitles whose language its name doesn't say
        Label::Subtitle(None) => t("Subtitles").to_owned(),
        // i18n: a torrent's file: music or other sound
        Label::Audio => t("Sound").to_owned(),
        // i18n: a torrent's file: a picture (a cover, a poster)
        Label::Image => t("Picture").to_owned(),
        // i18n: a torrent's file: text (release notes, checksums)
        Label::Text => t("Text").to_owned(),
        // i18n: a torrent's file: an archive (zip, rar, 7z, a disc image...)
        Label::Archive => t("Archive").to_owned(),
        Label::Other => String::new(),
    }
}

/// A language's name, from its code (`media::subtitle_language`).
pub(super) fn language_name(code: &str) -> &'static str {
    use crate::i18n::t;
    // i18n: a language's name, after "Subtitles · "
    match code {
        "en" => t("English"),
        "fr" => t("French"),
        "es" => t("Spanish"),
        "pt" => t("Portuguese"),
        "de" => t("German"),
        "it" => t("Italian"),
        "nl" => t("Dutch"),
        "ru" => t("Russian"),
        "ar" => t("Arabic"),
        "zh" => t("Chinese"),
        "ja" => t("Japanese"),
        "ko" => t("Korean"),
        "tr" => t("Turkish"),
        "pl" => t("Polish"),
        "sv" => t("Swedish"),
        "da" => t("Danish"),
        "fi" => t("Finnish"),
        "no" => t("Norwegian"),
        "hi" => t("Hindi"),
        "id" => t("Indonesian"),
        "vi" => t("Vietnamese"),
        "he" => t("Hebrew"),
        "el" => t("Greek"),
        "cs" => t("Czech"),
        "hu" => t("Hungarian"),
        "ro" => t("Romanian"),
        "uk" => t("Ukrainian"),
        "fa" => t("Persian"),
        "th" => t("Thai"),
        "ms" => t("Malay"),
        "bn" => t("Bengali"),
        "sw" => t("Swahili"),
        _ => "",
    }
}

/// A menu entry's label made at run time (a season's), kept for good: a menu takes labels that
/// last (`MenuEntry`). Each one is made once.
pub(super) fn kept(label: String) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = kept.iter().find(|k| **k == label) {
        return k;
    }
    let k: &'static str = Box::leak(label.into_boxed_str());
    kept.push(k);
    k
}

/// A season's name in the Quick select menu: "Season 2", or "Specials" (season 0).
pub(super) fn season_label(season: u32) -> &'static str {
    if season == 0 {
        // i18n: Quick select menu: a series' special episodes (season 0)
        return kept(crate::i18n::t("Specials").to_owned());
    }
    kept(crate::i18n::fmt(
        // i18n: Quick select menu: one season of a series
        crate::i18n::t("Season {n}"),
        &[("n", &crate::i18n::integer(season.into()))],
    ))
}

/// Quick select's menu (Add torrent's, the Files tab's): the choices that make sense for what
/// the torrent holds. `select_all`: Select all first (the Files tab has no button for it; never
/// Select none there, a torrent downloads at least one file).
pub(crate) fn quick_entries(c: &Contents, select_all: bool) -> Vec<crate::chrome::MenuEntry<Pick>> {
    use crate::chrome::MenuEntry;
    let mut v = Vec::new();
    if select_all {
        // i18n: Quick select (a torrent's Files tab): tick every file
        v.push(MenuEntry::Item("Select &all", Pick::All, true, false));
        v.push(MenuEntry::Sep);
    }
    if c.videos == 0 && c.audio > 0 {
        // i18n: Quick select: only the music (the torrent has no videos)
        v.push(MenuEntry::Item("&Audio only", Pick::Videos, true, false));
    } else {
        // i18n: Quick select: only the videos, not their samples, extras, subtitles or texts
        v.push(MenuEntry::Item(
            "&Videos only",
            Pick::Videos,
            c.videos > 0,
            false,
        ));
    }
    v.push(MenuEntry::Item(
        // i18n: Quick select: the videos and the subtitles that go with each
        "Videos + s&ubtitles",
        Pick::VideosAndSubtitles,
        c.videos > 0 && c.subtitles > 0,
        false,
    ));
    v.push(MenuEntry::Item(
        // i18n: Quick select: untick the samples, trailers, featurettes and other bonuses
        "No samples or &extras",
        Pick::NoExtras,
        c.extras > 0,
        false,
    ));
    if c.seasons.len() > 1 {
        let seasons = c
            .seasons
            .iter()
            .map(|s| MenuEntry::Item(season_label(*s), Pick::Season(*s), true, false))
            .collect();
        // i18n: Quick select: a submenu of the series' seasons, to choose one
        v.push(MenuEntry::Sub("&Season", true, seasons));
    }
    v.push(MenuEntry::Sep);
    v.push(MenuEntry::Item(
        // i18n: Quick select: tick what isn't ticked, untick what is
        "&Invert",
        Pick::Invert,
        true,
        false,
    ));
    v
}
