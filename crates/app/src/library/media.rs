//! One video or song of the Library (`Media`): the file, the download it came from, the key the
//! Dannex Player remembers it by, and what it is (an episode of a show, a film, a track of an
//! album), read from its name and folders.

use std::path::{Path, PathBuf};

use mdm_torrent::media::{self, Kind};

use super::naming;

/// What a file is, as the Library groups it.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// An episode of `show` (`season` 0: a special; `last` past `episode` for a double).
    Episode {
        show: String,
        season: u32,
        episode: u32,
        last: u32,
        title: Option<String>,
    },
    Movie {
        title: String,
        year: Option<u32>,
    },
    /// A track of the album in `folder`.
    Track {
        album: String,
        folder: PathBuf,
        title: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    /// Stable across runs ([`id_of`] its key).
    pub id: u64,
    /// The download it came from.
    pub item: u64,
    /// What the Dannex Player remembers it by (`player::memory::torrent_key`, `file_key`).
    pub key: String,
    pub path: PathBuf,
    pub video: bool,
    pub size: u64,
    /// When its download finished (unix seconds; 0: unknown).
    pub added: i64,
    /// A torrent's file: its hash and index.
    pub torrent: Option<(String, usize)>,
    /// A torrent's subtitle files for it.
    pub subs: Vec<PathBuf>,
    pub what: What,
}

impl Media {
    /// Its file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// The name a tile shows first: the show, the film, the track.
    pub fn title(&self) -> &str {
        match &self.what {
            What::Episode { show, .. } => show,
            What::Movie { title, .. } => title,
            What::Track { title, .. } => title,
        }
    }

    pub fn is_episode(&self) -> bool {
        matches!(self.what, What::Episode { .. })
    }
}

/// A key's stable number (FNV-1a): the same in every run, for commands and textures.
pub fn id_of(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// What the video or song at `path` is: an episode when its name says so and a show is found
/// for it, else a film; a song is a track of its folder's album.
pub fn classify(path: &Path) -> What {
    if media::kind(path) == Kind::Audio {
        return What::Track {
            album: naming::album_name(path),
            folder: path.parent().map(Path::to_owned).unwrap_or_default(),
            title: naming::track_title(path),
        };
    }
    if let Some(e) = media::episode(path)
        && let Some(show) = naming::show_name(path)
    {
        return What::Episode {
            show,
            season: e.season,
            episode: e.episode,
            last: e.last,
            title: naming::episode_title(path),
        };
    }
    let (title, year) = naming::movie_title(path);
    What::Movie { title, year }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_films_and_tracks() {
        match classify(Path::new("T/Show.Name.S02E05.The.Title.1080p.mkv")) {
            What::Episode {
                show,
                season,
                episode,
                title,
                ..
            } => {
                assert_eq!((show.as_str(), season, episode), ("Show Name", 2, 5));
                assert_eq!(title.as_deref(), Some("The Title"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            classify(Path::new("Movies/The.Film.2019.1080p.mkv")),
            What::Movie {
                title: "The Film".into(),
                year: Some(2019)
            }
        );
        // An episode with no show to group it under: a film of its own.
        assert!(matches!(
            classify(Path::new("Downloads/Episode 5.mp4")),
            What::Movie { .. }
        ));
        match classify(Path::new("Music/Album/02 - Song.flac")) {
            What::Track { album, title, .. } => {
                assert_eq!((album.as_str(), title.as_str()), ("Album", "Song"))
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(id_of("f:a"), id_of("f:a"));
        assert_ne!(id_of("f:a"), id_of("f:b"));
    }
}
