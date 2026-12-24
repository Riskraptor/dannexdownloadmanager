//! Films and series as people know them: a picture, a story, who plays in it
//! (crates/films: The Movie Database). The Movies page looks them up by name; a torrent's
//! page shows what its film is beside its files.
//!
//! **Asked only with the person's word.** A film's title and year go to TMDB when the person
//! searches for it on the Movies page, or presses Show on a torrent's page (once, or always:
//! [`Ask`]). Nothing else of a torrent is ever sent. Without a key there is no look-up, and
//! nothing on the page speaks of one: a torrent still shows what its name and files say.
//!
//! Its parts: `about` (what a torrent is, from its names), `card` (how Add torrent shows that),
//! `beside` (the same in little, in Search's details), `draw` (what the Movies page draws the same
//! way),
//! `service` (the questions, off the window's thread, each answer kept on this computer),
//! `pictures` (their textures), `settings` (Movies settings).

mod about;
mod beside;
mod card;
pub mod draw;
mod pictures;
mod service;
mod settings;

use serde::{Deserialize, Serialize};

pub use about::{About, What};
pub use beside::beside;
pub use card::{Card, Pressed, Series, WIDTH, poster_in};
pub use pictures::Picture;
pub use service::{
    Answer, configure, details, forget_all, found, picture, picture_at, ready, season, shelf,
};
pub use settings::FilmOptions;

/// When a torrent's film is looked up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    /// When the person presses Show, each time.
    #[default]
    Each,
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
