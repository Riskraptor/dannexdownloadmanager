//! Films and series as people know them.
//!
//! The Movie Database (TMDB) says what one is: its picture, its story, who plays in it. This
//! crate writes the questions ([`Service`]), reads the answers ([`read`]),
//! keeps them for a while ([`Kept`]: TMDB allows six months at most) and finds which film a
//! file's name means ([`pick`]). It opens no connection itself: the app asks, through the
//! person's own proxy and DNS.
//!
//! TMDB only describes films: nothing it answers says where a file of one could be had. The only
//! files this crate knows of are those of films anyone may share ([`free()`]).

mod free;
mod kept;
mod pick;
mod read;
mod service;

use serde::{Deserialize, Serialize};

pub use free::{Free, Genre, free, free_film, named};
pub use kept::{FRESH, Kept};
pub use pick::{Wanted, best, key, known_as, may_be, released};
pub use read::{details, found, season};
pub use service::{Ask, Service, Shelf, Size};

/// What TMDB asks every program that uses it to say (its API's terms), beside its logo. Never
/// translated.
pub const NOTICE: &str = "This product uses the TMDB API but is not endorsed or certified by TMDB.";

/// A film, or a series.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Film,
    Series,
}

impl Kind {
    /// Its name in TMDB's addresses.
    pub fn path(self) -> &'static str {
        match self {
            Kind::Film => "movie",
            Kind::Series => "tv",
        }
    }
}

/// A film or series as a list shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Film {
    pub id: u64,
    pub kind: Kind,
    /// Its title in the person's language, and the one it was made under.
    pub title: String,
    pub original: String,
    pub year: Option<u16>,
    /// Where a series is from: "US", "GB".
    pub countries: Vec<String>,
    pub story: String,
    /// TMDB's path of its poster, and of a wide picture from it ([`Service::picture`]).
    pub poster: Option<String>,
    pub wide: Option<String>,
    /// People's mark, 0 to 10, and how many gave one.
    pub mark: f32,
    pub marks: u32,
    pub popularity: f32,
}

impl Film {
    /// Its page at TMDB, for the browser.
    pub fn page(&self) -> String {
        format!(
            "https://www.themoviedb.org/{}/{}",
            self.kind.path(),
            self.id
        )
    }
}

/// Someone who plays in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    /// Whom they play.
    pub role: String,
    pub picture: Option<String>,
}

/// A season of a series.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Season {
    pub number: u16,
    pub name: String,
    pub episodes: u16,
    pub poster: Option<String>,
}

/// An episode.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub number: u16,
    pub name: String,
    pub story: String,
    /// "2019-04-14".
    pub date: String,
    pub minutes: Option<u16>,
    pub picture: Option<String>,
}

/// All a film's page shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub film: Film,
    pub tagline: String,
    pub minutes: Option<u16>,
    pub genres: Vec<String>,
    /// Who directed it (a series: who made it).
    pub by: Vec<String>,
    pub cast: Vec<Person>,
    /// Its trailer on YouTube: the video's id.
    pub trailer: Option<String>,
    pub imdb: Option<String>,
    pub seasons: Vec<Season>,
    /// The titles it has elsewhere, in other languages and in Latin letters.
    pub also: Vec<String>,
}
