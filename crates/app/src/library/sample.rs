//! A made-up Library for screenshots and checks (`/show library:sample`): two shows, Blender's
//! open films, two albums, a song and clips from a video site, a podcast; some started, some
//! watched. Nothing of it is on the disk: what a file's header would say is made up too.

use std::path::PathBuf;

use super::media::{Facts, Media};
use super::shelves::{Snapshot, build};
use crate::app::player::memory::{Memory, Place, file_key};

/// The made-up files, their folder `root`: (path under it, size in MB, minutes ago it finished,
/// its length in seconds). Those under `Downloads/Video` came from a video site; one of them
/// holds only sound.
const FILES: &[(&str, u64, i64, u32)] = &[
    (
        "Northern Lights/Season 1/Northern.Lights.S01E01.Arrival.1080p.mkv",
        1400,
        9000,
        3065,
    ),
    (
        "Northern Lights/Season 1/Northern.Lights.S01E02.The.Long.Night.1080p.mkv",
        1350,
        9000,
        2856,
    ),
    (
        "Northern Lights/Season 1/Northern.Lights.S01E03.Thaw.1080p.mkv",
        1380,
        9000,
        3026,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E01.Signals.1080p.mkv",
        1420,
        600,
        3065,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E02.Drift.1080p.mkv",
        1410,
        600,
        3039,
    ),
    (
        "Northern Lights/Season 2/Northern.Lights.S02E03.Polaris.1080p.mkv",
        1390,
        600,
        3065,
    ),
    (
        "Harbor City/Harbor.City.S01E01.Pilot.720p.mp4",
        620,
        300,
        3105,
    ),
    (
        "Harbor City/Harbor.City.S01E02.Low.Tide.720p.mp4",
        610,
        300,
        2844,
    ),
    (
        "Harbor City/Harbor.City.S01E03.Fog.720p.mp4",
        640,
        300,
        3079,
    ),
    ("Movies/Sintel.2010.1080p.mkv", 1180, 2000, 888),
    ("Movies/Big.Buck.Bunny.2008.1080p.mp4", 690, 4000, 596),
    ("Movies/Tears.of.Steel.2012.1080p.mkv", 1530, 120, 734),
    ("Movies/Elephants.Dream.2006.1080p.mkv", 840, 7000, 653),
    ("Movies/Cosmos.Laundromat.2015.1080p.mkv", 1210, 60, 730),
    ("Movies/Spring.2019.1080p.mkv", 560, 30, 464),
    ("Music/Night Drive/01 - City Lights.flac", 32, 1500, 203),
    ("Music/Night Drive/02 - Overpass.flac", 28, 1500, 272),
    ("Music/Night Drive/03 - Neon Rain.flac", 35, 1500, 279),
    ("Music/Morning Coffee/01 - First Light.mp3", 9, 800, 217),
    ("Music/Morning Coffee/02 - Steam.mp3", 8, 800, 265),
    (
        "Downloads/Video/Night Drive (Official Audio) [k3Lm9QpX2aB].webm",
        4,
        90,
        214,
    ),
    (
        "Downloads/Video/Paper Cranes in Five Minutes [q8Wn2ZrT4yC].mp4",
        38,
        45,
        312,
    ),
    (
        "Downloads/Video/Timelapse - A Night of Aurora [a1B2c3D4e5F].mp4",
        120,
        20,
        185,
    ),
    (
        "Podcasts/Field Notes/Field Notes - Episode 41.mp3",
        48,
        2400,
        3050,
    ),
    (
        "Podcasts/Field Notes/Field Notes - Episode 42.mp3",
        51,
        15,
        3310,
    ),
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
        .map(|(n, (rel, mb, ago, secs))| {
            let path = root.join(rel);
            let facts = Facts {
                video: Some(!rel.contains("Official Audio")),
                length: (*secs > 0).then_some(f64::from(*secs)),
                sound: false,
                web: rel.starts_with("Downloads/Video"),
            };
            Media {
                size: mb << 20,
                added: now - ago * 60,
                ..Media::new(n as u64 + 1, file_key(&path), path, &facts)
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
