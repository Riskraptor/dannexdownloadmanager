//! A made-up Library for screenshots and checks (`/show library:sample`): two shows, Blender's
//! open films, two albums, some started, some watched. Nothing of it is on the disk.

use std::path::PathBuf;

use super::media::{Media, classify, id_of};
use super::shelves::{Snapshot, build};
use crate::app::player::memory::{Memory, Place, file_key};

/// The made-up files, their folder `root`: (path under it, size in MB, minutes ago it finished).
const FILES: &[(&str, u64, i64)] = &[
    (
        "Northern Lights/Season 1/Northern.Lights.S01E01.Arrival.1080p.mkv",
        1400,
        9000,
    ),
    (
        "Northern Lights/Season 1/Northern.Lights.S01E02.The.Long.Night.1080p.mkv",
        1350,
        9000,
    ),
    (
        "Northern Lights/Season 1/Northern.Lights.S01E03.Thaw.1080p.mkv",
        1380,
        9000,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E01.Signals.1080p.mkv",
        1420,
        600,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E02.Drift.1080p.mkv",
        1410,
        600,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E03.Polaris.1080p.mkv",
        1390,
        600,
    ),
    ("Harbor City/Harbor.City.S01E01.Pilot.720p.mp4", 620, 300),
    ("Harbor City/Harbor.City.S01E02.Low.Tide.720p.mp4", 610, 300),
    ("Harbor City/Harbor.City.S01E03.Fog.720p.mp4", 640, 300),
    ("Movies/Sintel.2010.1080p.mkv", 1180, 2000),
    ("Movies/Big.Buck.Bunny.2008.1080p.mp4", 690, 4000),
    ("Movies/Tears.of.Steel.2012.1080p.mkv", 1530, 120),
    ("Movies/Elephants.Dream.2006.1080p.mkv", 840, 7000),
    ("Movies/Cosmos.Laundromat.2015.1080p.mkv", 1210, 60),
    ("Movies/Spring.2019.1080p.mkv", 560, 30),
    ("Music/Night Drive/01 - City Lights.flac", 32, 1500),
    ("Music/Night Drive/02 - Overpass.flac", 28, 1500),
    ("Music/Night Drive/03 - Neon Rain.flac", 35, 1500),
    ("Music/Morning Coffee/01 - First Light.mp3", 9, 800),
    ("Music/Morning Coffee/02 - Steam.mp3", 8, 800),
];

/// The made-up Library, as of `now` (unix seconds).
pub fn snapshot(now: i64) -> Snapshot {
    let root = if cfg!(windows) {
        PathBuf::from("D:\\Media")
    } else {
        PathBuf::from("/home/me/Media")
    };
    let media: Vec<Media> = FILES
        .iter()
        .enumerate()
        .map(|(n, (rel, mb, ago))| {
            let path = root.join(rel);
            let key = file_key(&path);
            Media {
                id: id_of(&key),
                item: n as u64 + 1,
                video: !rel.starts_with("Music"),
                what: classify(&path),
                key,
                path,
                size: mb << 20,
                added: now - ago * 60,
                torrent: None,
                subs: Vec::new(),
            }
        })
        .collect();
    let key = |n: usize| media[n].key.clone();
    let mut memory = Memory::default();
    // Watched: the first season and its next's first episode; a film.
    for (n, mins_ago) in [(0, 5000), (1, 4000), (2, 3000), (3, 400), (10, 3500)] {
        memory.watched.insert(key(n), now - mins_ago * 60);
    }
    // Started: an episode, two films.
    let mut place = |n: usize, pos: f64, len: f64, mins_ago: i64| {
        memory.places.insert(
            key(n),
            Place {
                pos,
                len,
                at: now - mins_ago * 60,
            },
        );
    };
    place(4, 1150.0, 2860.0, 25);
    place(9, 551.0, 888.0, 180);
    place(11, 150.0, 734.0, 1440);
    build(media, memory, 0)
}
