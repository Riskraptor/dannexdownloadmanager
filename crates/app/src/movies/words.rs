//! The Movies page's words.

use mdm_films::{Genre, Shelf};

use super::rows::Row;

/// A kind of film, as the drop-down and a row's heading call it.
pub fn genre(g: Genre) -> &'static str {
    use crate::i18n::t;
    match g {
        // i18n: Movies: a kind of film, in a drop-down and as a row's heading; keep it short (all of these kinds)
        Genre::Comedy => t("Comedy"),
        // i18n: Movies: a kind of film
        Genre::Drama => t("Drama"),
        // i18n: Movies: a kind of film
        Genre::Horror => t("Horror"),
        // i18n: Movies: a kind of film
        Genre::ScienceFiction => t("Science fiction"),
        // i18n: Movies: a kind of film (cowboys, the American West)
        Genre::Western => t("Westerns"),
        // i18n: Movies: a kind of film
        Genre::Crime => t("Crime"),
        // i18n: Movies: a kind of film
        Genre::Mystery => t("Mystery"),
        // i18n: Movies: a kind of film
        Genre::Thriller => t("Thrillers"),
        // i18n: Movies: a kind of film
        Genre::Adventure => t("Adventure"),
        // i18n: Movies: a kind of film
        Genre::Action => t("Action"),
        // i18n: Movies: a kind of film
        Genre::Fantasy => t("Fantasy"),
        // i18n: Movies: a kind of film
        Genre::Romance => t("Romance"),
        // i18n: Movies: a kind of film (drawn or computer-made)
        Genre::Animation => t("Animation"),
        // i18n: Movies: a kind of film
        Genre::Documentary => t("Documentaries"),
        // i18n: Movies: a kind of film (musicals, concerts)
        Genre::Music => t("Music"),
        // i18n: Movies: a kind of film
        Genre::War => t("War"),
        // i18n: Movies: a kind of film (about past times or real people)
        Genre::History => t("History"),
        // i18n: Movies: a kind of film (for children and their parents)
        Genre::Family => t("Family"),
        // i18n: Movies: a kind of film
        Genre::Sport => t("Sport"),
    }
}

/// The drop-down's first choice.
pub fn every_kind() -> &'static str {
    // i18n: Movies: the drop-down's first choice: films of every kind
    crate::i18n::t("All kinds")
}

/// A row's heading.
pub fn row(r: Row) -> &'static str {
    use crate::i18n::t;
    match r {
        Row::Going => crate::library::words::resume(),
        Row::Later => later(),
        // i18n: Movies: heading of the films anyone may share, which can be watched at once
        Row::Free(None) => t("Free to watch"),
        Row::Free(Some(g)) => genre(g),
        // i18n: Movies: heading of the films and series people look at most this week
        Row::Shelf(Shelf::Trending) => t("This week"),
        // i18n: Movies: heading of the films in cinemas now
        Row::Shelf(Shelf::InCinemas) => t("In cinemas"),
        // i18n: Movies: heading of the films that come to cinemas soon
        Row::Shelf(Shelf::ComingSoon) => t("Coming soon"),
        // i18n: Movies: heading of the films people gave the best marks
        Row::Shelf(Shelf::BestFilms) => t("Best films"),
        // i18n: Movies: heading of the series people gave the best marks
        Row::Shelf(Shelf::BestSeries) => t("Best series"),
    }
}

pub fn later() -> &'static str {
    // i18n: the list of films and torrents the person saved to watch another time (heading, button, menu)
    crate::i18n::t("Watch later")
}

/// The search box's grey hint.
pub fn hint() -> &'static str {
    // i18n: Movies: the grey hint in the empty search box
    crate::i18n::t("Search films: a title, a director, a year")
}

/// Over the films found that aren't free to share.
pub fn described() -> &'static str {
    // i18n: Movies: heading over the films and series found that DDM can only describe (they aren't free to share)
    crate::i18n::t("Films and series")
}

/// Nothing found: its title and line.
pub fn nothing() -> (&'static str, &'static str) {
    (
        // i18n: Movies: title when no film has the words searched
        crate::i18n::t("No film found"),
        // i18n: Movies: under it when no film has the words searched
        crate::i18n::t("Look at the spelling, or try fewer words."),
    )
}

/// Watch later with nothing in it: its title and line.
pub fn nothing_later() -> (&'static str, &'static str) {
    (
        // i18n: Movies: title of the empty Watch later list
        crate::i18n::t("Nothing saved yet"),
        // i18n: Movies: the empty Watch later list: how to fill it
        crate::i18n::t("Press Watch later on a film or a torrent, and it waits for you here."),
    )
}

/// A row that couldn't be fetched.
pub fn failed() -> String {
    crate::i18n::fmt(
        // i18n: beside a torrent's files: the picture and story couldn't be fetched now ({name} = The Movie Database)
        crate::i18n::t("{name} didn't answer. DDM asks again in a moment."),
        &[("name", crate::films::draw::TMDB)],
    )
}

/// The mark on a film anyone may share, among others.
pub fn free() -> &'static str {
    // i18n: Movies: a small mark on the picture of a film that is free to share and can be watched from here; one short word
    crate::i18n::t("Free")
}

/// The way back to the page before.
pub fn back() -> &'static str {
    // i18n: Movies: the button at the top of a film's page: back to the page before
    crate::i18n::t("Back")
}

/// Why a film can be watched here.
pub fn why_free(licence: &str) -> String {
    if licence.is_empty() {
        // i18n: Movies: on a film's page: why it can be watched and downloaded (nobody owns its rights any more)
        return crate::i18n::t("Free to share: this film is in the public domain.").to_owned();
    }
    crate::i18n::fmt(
        // i18n: Movies: on a film's page: why it can be watched and downloaded; {licence} = the licence's name ("CC BY 3.0")
        crate::i18n::t("Free to share: its makers published it under {licence}."),
        &[("licence", licence)],
    )
}

/// What may be different where the person lives.
pub fn other_countries() -> &'static str {
    // i18n: Movies: on the page of a film in the public domain: a short warning that another country's law may differ
    crate::i18n::t("The rules can differ in your country.")
}

/// Where the copy is.
pub fn archive() -> &'static str {
    // i18n: Movies: link on a film's page to the copy's own page at the Internet Archive ("Internet Archive" is a name)
    crate::i18n::t("Its page at the Internet Archive")
}

/// A film there is no copy of here.
pub fn not_free() -> &'static str {
    // i18n: Movies: on the page of a film that isn't free to share: why there is no Watch button, and what DDM does once the person has the film
    crate::i18n::t(
        "This film isn't free to share, so there is no copy to watch here. Once you have it, it plays from your Library.",
    )
}

/// As [`not_free`], of a series.
pub fn not_free_series() -> &'static str {
    // i18n: Movies: on the page of a series that isn't free to share: why there is no Watch button, and what DDM does once the person has episodes
    crate::i18n::t(
        "This series isn't free to share, so there is nothing to watch here. Once you have episodes of it, they play from your Library.",
    )
}

/// "By Ada Example, Ben Example".
pub fn by(names: &str) -> String {
    crate::i18n::fmt(
        // i18n: Movies: on a film's page: who directed it (a series: who made it); {names} one or more names
        crate::i18n::t("By {names}"),
        &[("names", names)],
    )
}

/// "With Ada Example, Ben Example".
pub fn with(names: &str) -> String {
    crate::i18n::fmt(
        // i18n: Movies: on a film's page: who plays in it; {names} the actors' names
        crate::i18n::t("With {names}"),
        &[("names", names)],
    )
}

/// While the torrent's files are asked for.
pub fn getting() -> &'static str {
    // i18n: Movies: on a film's page, after Watch now: DDM is getting the film's file list, the player opens in a moment
    crate::i18n::t("Getting the film ready...")
}
