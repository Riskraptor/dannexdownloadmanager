//! Films and series as people know them: a picture, a story, who plays in it
//! (crates/films: The Movie Database). The Movies page looks them up by name; a torrent's
//! page shows what its film is beside its files.
//!
//! **What is asked.** The title and the year a torrent's names say, by itself for the torrent a
//! person looks at (Movies settings turn it off: [`Ask`]), and what they search for on the Movies
//! page. Nothing else of a torrent is ever sent, and nothing at all about a private one or one
//! whose names say it is adult. Without a key there is no look-up, and nothing on the page speaks
//! of one: a torrent still shows what its name and files say.
//!
//! Its parts: `about` (what a torrent is, from its names), `names` (every title a name may mean),
//! `find` (which film that is), `card` (how Add torrent shows it), `beside` (the same in little,
//! in Search's details and the list's), `held` (the cards of the list's torrents and Watch
//! later's), `draw` (what the Movies page draws the same way),
//! `service` (the questions, off the window's thread, each answer kept on this computer),
//! `pictures` (their textures), `settings` (Movies settings).

mod about;
mod beside;
mod card;
pub mod draw;
mod find;
mod held;
mod names;
mod pictures;
mod service;
mod settings;

use serde::{Deserialize, Serialize};

pub use about::{About, What};
pub use beside::{beside, over};
pub use card::{Card, Series, WIDTH, poster_in};
pub use held::{of_name, of_torrent, open_link};
pub use pictures::Picture;
pub use service::{
    Answer, configure, details, forget_all, found, picture, picture_at, ready, season, shelf,
};
pub use settings::FilmOptions;

/// Whether a torrent's film is looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    /// By itself. "each": DDM 2.5.0 asked with a button first.
    #[default]
    #[serde(alias = "each")]
    Always,
    Never,
}

/// Its settings (in `Settings`, flattened: `films_*`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmSettings {
    #[serde(rename = "films_ask")]
    pub ask: Ask,
    /// The person's own TMDB key ("API Read Access Token"), used instead of DDM's. In the
    /// system's keychain, as DDM's other secrets.
    #[serde(rename = "films_key", with = "crate::settings::sealed")]
    pub key: String,
}

impl FilmSettings {
    /// The key asked with: the person's own, else the one DDM was built with, if it was.
    fn token(&self) -> &str {
        let own = self.key.trim();
        if own.is_empty() {
            option_env!("DDM_TMDB_TOKEN").unwrap_or_default().trim()
        } else {
            own
        }
    }
}
