//! The Library's words: short, in the interface's language (each through `crate::i18n`).

use super::media::{Media, What};
use super::shelves::Snapshot;

/// The shelves and pages, as their headings and the header's chips name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shelf {
    Resume,
    Series,
    Movies,
    Music,
    Recent,
}

impl Shelf {
    pub fn title(self) -> &'static str {
        match self {
            // i18n: Library: heading of the videos started and not finished (as streaming apps say it); keep it short
            Shelf::Resume => crate::i18n::t("Continue watching"),
            // i18n: Library: heading and tab of the TV shows (episodes grouped by show and season)
            Shelf::Series => crate::i18n::t("Series"),
            // i18n: Library: heading and tab of the films (videos that aren't episodes)
            Shelf::Movies => crate::i18n::t("Movies"),
            // i18n: Library: heading and tab of the songs, by album
            Shelf::Music => crate::i18n::t("Music"),
            // i18n: Library: heading of the latest finished downloads
            Shelf::Recent => crate::i18n::t("Recently added"),
        }
    }
}

/// The header's first chip: the whole Library.
pub fn all() -> &'static str {
    // i18n: Library: the header's first tab, every shelf at once; keep it short
    crate::i18n::t("All")
}

/// A shelf's link to its whole page.
pub fn see_all() -> &'static str {
    // i18n: Library: link after a shelf's heading that shows all of it on its own page
    crate::i18n::t("See all")
}

/// "S01E02", a double "S01E01–02", a special "S00E02".
pub fn episode_code(season: u32, episode: u32, last: u32) -> String {
    let code = crate::i18n::fmt(
        // i18n: Library: an episode's short code, as TV apps write it: {season} and {episode} are two-digit numbers ("S01E02"); keep the form your language's viewers know
        crate::i18n::t("S{season}E{episode}"),
        &[
            ("season", &format!("{season:02}")),
            ("episode", &format!("{episode:02}")),
        ],
    );
    if last > episode {
        format!("{code}\u{2013}{last:02}")
    } else {
        code
    }
}

/// "1 h 42 min", "42 min" (a minute at least).
pub fn length(secs: f64) -> String {
    let mins = (secs / 60.0).round().max(1.0) as u64;
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        crate::i18n::fmt(
            // i18n: Library: a video's length, hours and minutes ("1 h 42 min"); keep it short
            crate::i18n::t("{hours} h {minutes} min"),
            &[("hours", &h.to_string()), ("minutes", &m.to_string())],
        )
    } else {
        crate::i18n::fmt(
            // i18n: Library: a video's length in minutes ("42 min"); keep it short
            crate::i18n::t("{minutes} min"),
            &[("minutes", &m.to_string())],
        )
    }
}

/// "23 min left", "1 h 5 min left".
pub fn left(secs: f64) -> String {
    crate::i18n::fmt(
        // i18n: Library: how much of a video is left to watch; {time} is "23 min" or "1 h 5 min"
        crate::i18n::t("{time} left"),
        &[("time", &length(secs))],
    )
}

/// "Season 2"; the specials.
pub fn season(n: u32) -> String {
    if n == 0 {
        // i18n: Library: heading of a show's special episodes (season 0)
        return crate::i18n::t("Specials").to_owned();
    }
    crate::i18n::fmt(
        // i18n: Library: heading of a show's season; {n} its number
        crate::i18n::t("Season {n}"),
        &[("n", &n.to_string())],
    )
}

pub fn episodes(n: usize) -> String {
    crate::i18n::tn(n as u64, "{n} episode", "{n} episodes")
}

pub fn tracks(n: usize) -> String {
    crate::i18n::tn(n as u64, "{n} track", "{n} tracks")
}

pub fn seasons(n: usize) -> String {
    crate::i18n::tn(n as u64, "{n} season", "{n} seasons")
}

/// How many of a show's episodes were watched: "4 watched".
pub fn watched_count(n: usize) -> String {
    crate::i18n::tn(n as u64, "{n} watched", "{n} watched")
}

/// A watched file's or show's mark, said.
pub fn watched() -> &'static str {
    // i18n: Library: a video (or every episode of a show) played to its end
    crate::i18n::t("Watched")
}

/// The next episode a show's tile offers: "Next: S01E03".
pub fn next(code: &str) -> String {
    crate::i18n::fmt(
        // i18n: Library: under a show's name, the episode it plays next; {episode} is "S01E03"
        crate::i18n::t("Next: {episode}"),
        &[("episode", code)],
    )
}

/// A show page's button: "Resume S01E03" (left in it), "Play S01E03".
pub fn play_episode(code: &str, resume: bool) -> String {
    if resume {
        crate::i18n::fmt(
            // i18n: Library: a show page's button that goes on with the episode left in the middle; {episode} is "S01E03"
            crate::i18n::t("Resume {episode}"),
            &[("episode", code)],
        )
    } else {
        crate::i18n::fmt(
            // i18n: Library: a show page's button that plays its next episode; {episode} is "S01E03"
            crate::i18n::t("Play {episode}"),
            &[("episode", code)],
        )
    }
}

/// An album page's button.
pub fn play() -> &'static str {
    // i18n: Library: an album page's button that plays it from its first track
    crate::i18n::t("Play")
}

/// A detail page's way back to the whole Library.
pub fn back() -> &'static str {
    // i18n: Library: the link at the top of a show's or album's page back to the whole Library
    crate::i18n::t("Library")
}

/// The empty Library's title and line.
pub fn empty() -> (&'static str, &'static str) {
    (
        // i18n: Library: title when no finished download is a video or a song yet
        crate::i18n::t("Nothing to watch yet"),
        // i18n: Library: under its title when it's empty
        crate::i18n::t("Finished videos and music show here."),
    )
}

/// The line under a tile's title: an episode's code and how far along, a film's year and
/// length, an album's tracks.
pub fn subtitle(snap: &Snapshot, m: &Media, duration: Option<f64>) -> String {
    let mut parts: Vec<String> = Vec::new();
    match &m.what {
        What::Episode {
            season,
            episode,
            last,
            ..
        } => parts.push(episode_code(*season, *episode, *last)),
        What::Movie { year: Some(y), .. } => parts.push(y.to_string()),
        _ => {}
    }
    if let Some(p) = snap.place(m).filter(|p| p.len > 0.0) {
        parts.push(left(p.len - p.pos));
    } else if snap.watched(m) {
        parts.push(watched().to_owned());
    } else if let Some(d) = duration {
        parts.push(length(d));
    } else if m.size > 0 {
        parts.push(crate::model::size(m.size));
    }
    parts.join(" \u{00b7} ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_lengths_and_whats_left() {
        crate::i18n::set_lang(Some("en"));
        assert_eq!(episode_code(1, 2, 2), "S01E02");
        assert_eq!(episode_code(1, 1, 2), "S01E01\u{2013}02");
        assert_eq!(length(42.0 * 60.0), "42 min");
        assert_eq!(length(102.0 * 60.0), "1 h 42 min");
        assert_eq!(length(10.0), "1 min");
        assert_eq!(left(23.0 * 60.0 + 10.0), "23 min left");
        assert_eq!(season(2), "Season 2");
        assert_eq!(season(0), "Specials");
        assert_eq!(episodes(1), "1 episode");
        assert_eq!(episodes(12), "12 episodes");
    }
}
