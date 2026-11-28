//! The Library organized the way people think (`Snapshot`, made off the window's thread from
//! the files found and the Dannex Player's memory): Continue watching (started, not finished,
//! the most recent first), Series (by show and season, the next episode offered), Movies,
//! Music (by album), Recently added; and what plays after a file (its show's episodes in
//! order, its album's tracks).

use std::collections::HashMap;
use std::path::PathBuf;

use mdm_torrent::media::natural_cmp;

use super::media::{Media, What};
use super::naming;
use crate::app::player::memory::{Memory, Place};

/// A sound this long (an audiobook, a podcast) is continued as a video is; a song isn't.
const LONG_SOUND: f64 = 20.0 * 60.0;

/// How many downloads Recently added shows.
pub const RECENT: usize = 24;

/// A show: its seasons in order (the specials last), the episode to play next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    /// What it is grouped by ([`naming::key`]).
    pub key: String,
    pub seasons: Vec<Season>,
    /// The episode in progress, else the one after the last watched, else the first; None once
    /// every episode is watched.
    pub next: Option<usize>,
    pub episodes: usize,
    pub watched: usize,
    /// When something of it was last played or added (unix seconds): the most recent first.
    pub active: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Season {
    pub number: u32,
    pub episodes: Vec<usize>,
}

/// An album: a folder's tracks in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Album {
    pub name: String,
    pub folder: PathBuf,
    pub tracks: Vec<usize>,
}

/// The shelves (indexes into [`Snapshot::media`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelves {
    pub resume: Vec<usize>,
    pub series: Vec<Series>,
    pub movies: Vec<usize>,
    pub albums: Vec<Album>,
    pub recent: Vec<usize>,
}

/// The Library as last made.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// The files there (those gone left out).
    pub media: Vec<Media>,
    pub by_id: HashMap<u64, usize>,
    /// The player's memory it was made with: places and watched marks.
    pub memory: Memory,
    pub shelves: Shelves,
    /// How many downloads it comes from.
    pub downloads: usize,
    /// How many files of finished downloads are gone (moved or deleted).
    pub gone: usize,
}

impl Snapshot {
    pub fn get(&self, id: u64) -> Option<&Media> {
        self.by_id.get(&id).map(|&i| &self.media[i])
    }

    /// Where `m` was left, when it was.
    pub fn place(&self, m: &Media) -> Option<&Place> {
        self.memory.places.get(&m.key)
    }

    pub fn watched(&self, m: &Media) -> bool {
        self.memory.is_watched(&m.key)
    }

    /// How far along `m` is (0..1), when it was left in the middle.
    pub fn progress(&self, m: &Media) -> Option<f32> {
        let p = self.place(m)?;
        (p.len > 0.0).then(|| (p.pos / p.len).clamp(0.0, 1.0) as f32)
    }

    /// What plays with media `at`, and where it starts in it: its show's episodes in order, its
    /// album's tracks, else it alone.
    pub fn playlist_for(&self, at: usize) -> (Vec<usize>, usize) {
        let m = &self.media[at];
        let group: Option<Vec<usize>> = match &m.what {
            What::Episode { show, .. } => {
                let key = naming::key(show);
                self.shelves
                    .series
                    .iter()
                    .find(|s| s.key == key)
                    .map(|s| s.seasons.iter().flat_map(|e| e.episodes.clone()).collect())
            }
            What::Track { folder, .. } => self
                .shelves
                .albums
                .iter()
                .find(|a| &a.folder == folder)
                .map(|a| a.tracks.clone()),
            What::Movie { .. } => None,
        };
        let group = group
            .filter(|g| g.contains(&at))
            .unwrap_or_else(|| vec![at]);
        let start = group.iter().position(|&i| i == at).unwrap_or(0);
        (group, start)
    }
}

/// The Library of `media` (files that are there) with the player's `memory`.
pub fn build(mut media: Vec<Media>, memory: Memory, gone: usize) -> Snapshot {
    // One entry per file (two downloads of the same file: the latest).
    media.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.key.cmp(&b.key)));
    let mut seen = std::collections::HashSet::new();
    media.retain(|m| seen.insert(m.id));
    let by_id = media.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
    let downloads = media
        .iter()
        .map(|m| m.item)
        .collect::<std::collections::HashSet<_>>()
        .len();
    let shelves = Shelves {
        resume: resume(&media, &memory),
        series: series(&media, &memory),
        movies: movies(&media),
        albums: albums(&media),
        recent: recent(&media),
    };
    Snapshot {
        media,
        by_id,
        memory,
        shelves,
        downloads,
        gone,
    }
}

/// Started and not finished, the most recently left first: videos, and long sounds.
fn resume(media: &[Media], memory: &Memory) -> Vec<usize> {
    let mut out: Vec<(i64, usize)> = media
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let p = memory.places.get(&m.key)?;
            let continued = m.video || p.len >= LONG_SOUND;
            (continued && !memory.is_watched(&m.key)).then_some((p.at, i))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|(_, i)| i).collect()
}

/// Each show's episodes by season (the specials last) and episode, its next episode; the most
/// recently active show first.
fn series(media: &[Media], memory: &Memory) -> Vec<Series> {
    let mut shows: HashMap<String, Series> = HashMap::new();
    let mut by_show: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in media.iter().enumerate() {
        if let What::Episode { show, .. } = &m.what {
            let key = naming::key(show);
            shows.entry(key.clone()).or_insert_with(|| Series {
                name: show.clone(),
                key: key.clone(),
                ..Default::default()
            });
            by_show.entry(key).or_default().push(i);
        }
    }
    let order = |i: usize| match &media[i].what {
        What::Episode {
            season,
            episode,
            last,
            ..
        } => (
            if *season == 0 { u32::MAX } else { *season },
            *episode,
            *last,
        ),
        _ => (u32::MAX, u32::MAX, u32::MAX),
    };
    let mut out: Vec<Series> = Vec::new();
    for (key, mut eps) in by_show {
        let Some(mut s) = shows.remove(&key) else {
            continue;
        };
        eps.sort_by(|&a, &b| {
            order(a)
                .cmp(&order(b))
                .then_with(|| natural_cmp(&media[a].name(), &media[b].name()))
        });
        for &i in &eps {
            let season = match media[i].what {
                What::Episode { season, .. } => season,
                _ => 0,
            };
            match s.seasons.last_mut() {
                Some(last) if last.number == season => last.episodes.push(i),
                _ => s.seasons.push(Season {
                    number: season,
                    episodes: vec![i],
                }),
            }
        }
        let key_of = |i: usize| media[i].key.as_str();
        s.episodes = eps.len();
        s.watched = eps
            .iter()
            .filter(|&&i| memory.is_watched(key_of(i)))
            .count();
        s.active = eps
            .iter()
            .map(|&i| {
                let k = key_of(i);
                let played = memory.places.get(k).map_or(0, |p| p.at);
                let watched = memory.watched.get(k).copied().unwrap_or(0);
                played.max(watched).max(media[i].added)
            })
            .max()
            .unwrap_or(0);
        s.next = next_episode(&eps, |i| key_of(i), memory);
        out.push(s);
    }
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    out
}

/// Of a show's episodes in order: the one in progress (the most recently left), else the first
/// unwatched after the last watched (else the first unwatched at all), else none.
pub fn next_episode<'a>(
    eps: &[usize],
    key: impl Fn(usize) -> &'a str,
    memory: &Memory,
) -> Option<usize> {
    if let Some(k) = memory.latest(eps.iter().map(|&i| key(i))) {
        return eps.iter().copied().find(|&i| key(i) == k);
    }
    let unwatched = |i: usize| !memory.is_watched(key(i));
    match eps.iter().rposition(|&i| memory.is_watched(key(i))) {
        Some(last) => eps[last + 1..]
            .iter()
            .copied()
            .find(|&i| unwatched(i))
            .or_else(|| eps.iter().copied().find(|&i| unwatched(i))),
        None => eps.first().copied(),
    }
}

/// The films (videos that aren't episodes), by title.
fn movies(media: &[Media]) -> Vec<usize> {
    let mut out: Vec<usize> = (0..media.len())
        .filter(|&i| media[i].video && !media[i].is_episode())
        .collect();
    out.sort_by(|&a, &b| natural_cmp(media[a].title(), media[b].title()));
    out
}

/// The songs, by their folder: each album's tracks in order; the albums by name.
fn albums(media: &[Media]) -> Vec<Album> {
    let mut by_folder: HashMap<PathBuf, Album> = HashMap::new();
    for (i, m) in media.iter().enumerate() {
        if let What::Track { album, folder, .. } = &m.what {
            by_folder
                .entry(folder.clone())
                .or_insert_with(|| Album {
                    name: album.clone(),
                    folder: folder.clone(),
                    tracks: Vec::new(),
                })
                .tracks
                .push(i);
        }
    }
    let mut out: Vec<Album> = by_folder.into_values().collect();
    for a in &mut out {
        a.tracks
            .sort_by(|&x, &y| natural_cmp(&media[x].name(), &media[y].name()));
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.folder.cmp(&b.folder)));
    out
}

/// The latest downloads, each once (its first file: a season's first episode, an album's first
/// track).
fn recent(media: &[Media]) -> Vec<usize> {
    let mut first: HashMap<u64, usize> = HashMap::new();
    for (i, m) in media.iter().enumerate() {
        first
            .entry(m.item)
            .and_modify(|f| {
                if natural_cmp(&m.name(), &media[*f].name()) == std::cmp::Ordering::Less {
                    *f = i;
                }
            })
            .or_insert(i);
    }
    let mut out: Vec<usize> = first.into_values().collect();
    out.sort_by(|&a, &b| {
        media[b]
            .added
            .cmp(&media[a].added)
            .then(media[a].item.cmp(&media[b].item))
    });
    out.truncate(RECENT);
    out
}
