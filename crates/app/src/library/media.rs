//! One video or song of the Library (`Media`): the file, the download it came from, the key the
//! Dannex Player remembers it by, and what it is (an episode of a show, a film, a clip, a track
//! of an album), read from its name and folders and from what is really in it (`Facts`: its
//! header's tracks and length, the download's own choice of sound only). A song is a song
//! whatever its container; a short video that isn't named as a film is a clip.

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
    /// A short video that isn't named as a film (a music video, a YouTube clip).
    Clip {
        title: String,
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
    /// It has a picture to show (a song in a video's container hasn't).
    pub video: bool,
    pub size: u64,
    /// When its download finished (unix seconds; 0: unknown).
    pub added: i64,
    /// A torrent's file: its hash and index.
    pub torrent: Option<(String, usize)>,
    /// A torrent's subtitle files for it.
    pub subs: Vec<PathBuf>,
    /// Its length in seconds, when its header said it.
    pub length: Option<f64>,
    pub what: What,
}

/// What is known of a file besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    /// It has a picture to show (Some(false): only sound), as its header says.
    pub video: Option<bool>,
    /// Its length in seconds.
    pub length: Option<f64>,
    /// Its download kept only the sound (a video page's "audio only" choice).
    pub sound: bool,
    /// It came from a video page (yt-dlp, a stream DDM read): a web video, not a release.
    pub web: bool,
}

/// A video shorter than this that isn't named as a film is a clip ("Videos").
pub const CLIP_MAX: f64 = 20.0 * 60.0;

/// A sound this long (an audiobook, a podcast) is continued as a video is; a song isn't.
pub const LONG_SOUND: f64 = 20.0 * 60.0;

impl Media {
    /// The file at `path` of download `item`, known by `key`, and what it is from its name and
    /// `facts`.
    pub fn new(item: u64, key: String, path: PathBuf, facts: &Facts) -> Media {
        Media {
            id: id_of(&key),
            item,
            video: is_video(&path, facts),
            what: classify_with(&path, facts),
            key,
            path,
            size: 0,
            added: 0,
            torrent: None,
            subs: Vec::new(),
            length: facts.length,
        }
    }

    /// Its file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// The name a tile shows first: the show, the film, the clip, the track.
    pub fn title(&self) -> &str {
        match &self.what {
            What::Episode { show, .. } => show,
            What::Movie { title, .. } | What::Clip { title } => title,
            What::Track { title, .. } => title,
        }
    }

    /// A sound that is spoken more than sung: a podcast (its name or folders say so), or one
    /// long enough to be one or an audiobook.
    pub fn is_podcast(&self) -> bool {
        matches!(self.what, What::Track { .. })
            && (self.length.is_some_and(|l| l >= LONG_SOUND)
                || self
                    .path
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("podcast"))
    }
}

/// A key's stable number (FNV-1a): the same in every run, for commands and textures.
pub fn id_of(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The file at `path` has a picture to show: a video file, unless its header or its download
/// says it holds only sound.
pub fn is_video(path: &Path, facts: &Facts) -> bool {
    media::kind(path) == Kind::Video && facts.video != Some(false) && !facts.sound
}

/// What the file at `path` is from its name alone ([`classify_with`] knowing nothing more).
#[cfg(test)]
pub fn classify(path: &Path) -> What {
    classify_with(path, &Facts::default())
}

/// What the video or song at `path` is: a song when it holds only sound (whatever its
/// container), a track of its folder's album; an episode when its name says so and a show is
/// found for it; a clip when it is short (or a web video of unknown length) and not named as a
/// film; else a film.
pub fn classify_with(path: &Path, facts: &Facts) -> What {
    if !is_video(path, facts) {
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
    let short = match facts.length {
        Some(l) => l < CLIP_MAX,
        None => facts.web,
    };
    if short && (facts.web || !naming::film_like(path)) {
        return What::Clip {
            title: naming::clip_title(path),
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

    /// What is in the file decides: sound alone is a song in any container, a short video not
    /// named as a film is a clip, a film stays a film, an episode an episode.
    #[test]
    fn what_is_inside_decides() {
        let sound = Facts {
            video: Some(false),
            length: Some(215.0),
            ..Facts::default()
        };
        let clip = Facts {
            video: Some(true),
            length: Some(6.0 * 60.0),
            ..Facts::default()
        };
        let long = Facts {
            video: Some(true),
            length: Some(2.0 * 3600.0),
            ..Facts::default()
        };
        // YouTube's "audio only" saved as .webm (Opus) and .mp4 (AAC): songs.
        for name in [
            "Downloads/Video/Night Drive [abcdefghijk].webm",
            "Downloads/Video/Night Drive.mp4",
        ] {
            let p = Path::new(name);
            assert!(!is_video(p, &sound), "{name}");
            match classify_with(p, &sound) {
                What::Track { title, .. } => assert!(title.starts_with("Night Drive"), "{title}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        // The download chose the sound only, the header unread: a song too.
        let chosen = Facts {
            sound: true,
            ..Facts::default()
        };
        assert!(matches!(
            classify_with(Path::new("D/Song.webm"), &chosen),
            What::Track { .. }
        ));
        // A short video: a clip, its yt-dlp id off its title.
        assert_eq!(
            classify_with(Path::new("D/Paper Crane [dQw4w9WgXcQ].mp4"), &clip),
            What::Clip {
                title: "Paper Crane".into()
            }
        );
        // A web video of unknown length: a clip.
        let web = Facts {
            web: true,
            ..Facts::default()
        };
        assert!(matches!(
            classify_with(Path::new("D/Talk.flv"), &web),
            What::Clip { .. }
        ));
        // A short film named as one stays a film; a long video is a film whatever its name.
        assert!(matches!(
            classify_with(Path::new("M/Spring.2019.1080p.mkv"), &clip),
            What::Movie {
                year: Some(2019),
                ..
            }
        ));
        assert!(matches!(
            classify_with(Path::new("D/Home video.mp4"), &long),
            What::Movie { .. }
        ));
        // An episode stays one, however short.
        assert!(matches!(
            classify_with(Path::new("T/Show.S01E02.mkv"), &clip),
            What::Episode { .. }
        ));
        // Nothing known but the name: a film, as before.
        assert!(matches!(
            classify(Path::new("D/Home video.avi")),
            What::Movie { .. }
        ));
    }
}
