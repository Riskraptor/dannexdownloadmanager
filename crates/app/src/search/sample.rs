//! Made-up results for the screenshots (`/show search:sample`): open films, a Linux
//! distribution and public-domain recordings, none of them asked of the network.

use mdm_search::{Details, File, Hit, Id, Kind};

use super::service::State;

#[derive(Clone)]
pub struct Sample {
    pub hits: Vec<Hit>,
    pub details: Vec<Details>,
    pub state: State,
    pub torrents: u64,
    pub bytes: u64,
    pub rate: f64,
    pub per_hour: f64,
}

/// A made-up row: name, type, size, files, seeds, found how long ago (seconds), times named.
type Row = (
    &'static str,
    Kind,
    u64,
    &'static [(&'static str, u64)],
    Option<u32>,
    i64,
    u32,
);

pub fn results() -> Sample {
    let now = mdm_search::crawler::now();
    let rows: [Row; 6] = [
        (
            "Big Buck Bunny (2008) 1080p",
            Kind::Video,
            725_000_000,
            &[
                ("Big Buck Bunny 1080p.mp4", 724_000_000),
                ("Big Buck Bunny.en.srt", 3_000),
                ("poster.jpg", 210_000),
            ],
            Some(48),
            7_200,
            31,
        ),
        (
            "Big Buck Bunny 4K 60fps",
            Kind::Video,
            3_400_000_000,
            &[("bbb_sunflower_2160p_60fps.mp4", 3_400_000_000)],
            Some(12),
            86_400 * 2,
            9,
        ),
        (
            "Big Buck Bunny - Original Soundtrack",
            Kind::Audio,
            98_000_000,
            &[
                ("01 - Big Buck Bunny Theme.flac", 41_000_000),
                ("02 - Meadow.flac", 30_000_000),
                ("03 - The Chase.flac", 27_000_000),
            ],
            None,
            86_400 * 6,
            2,
        ),
        (
            "Big Buck Bunny (Blender Foundation) DVD",
            Kind::Software,
            4_300_000_000,
            &[("big_buck_bunny_dvd.iso", 4_300_000_000)],
            Some(3),
            86_400 * 12,
            4,
        ),
        (
            "Open Movies: Big Buck Bunny, Sintel, Tears of Steel",
            Kind::Video,
            5_100_000_000,
            &[
                ("Big Buck Bunny/bbb_1080p.mp4", 724_000_000),
                ("Sintel/sintel_1080p.mkv", 1_200_000_000),
                ("Tears of Steel/tos_1080p.mkv", 3_176_000_000),
            ],
            Some(22),
            3_600 * 5,
            17,
        ),
        (
            "Big Buck Bunny - storyboards and artwork",
            Kind::Image,
            310_000_000,
            &[
                ("storyboards/sb_001.png", 2_100_000),
                ("artwork/bunny_concept.jpg", 1_400_000),
            ],
            None,
            86_400 * 20,
            1,
        ),
    ];
    let mut hits = Vec::new();
    let mut details = Vec::new();
    for (i, (name, kind, size, files, seeds, ago, seen)) in rows.into_iter().enumerate() {
        let hit = Hit {
            id: i as i64 + 1,
            hash: Id([i as u8 + 1; 20]),
            name: name.to_owned(),
            size,
            files: files.len() as u64,
            kind,
            adult: false,
            verified: true,
            added: now - ago,
            seen: now - 600,
            times_seen: seen,
            seeds,
            leechers: seeds.map(|s| s * 3),
            checked: seeds.map(|_| now - 300),
            score: 10.0 - i as f64,
            source: None,
            link: None,
        };
        details.push(Details {
            hit: hit.clone(),
            files: files
                .iter()
                .map(|(p, s)| File {
                    path: (*p).to_owned(),
                    size: *s,
                })
                .collect(),
        });
        hits.push(hit);
    }
    // A source's result beside the index's (the Internet Archive's own torrent of the film).
    hits.push(Hit {
        id: -1,
        hash: Id([0xaa; 20]),
        name: "Big Buck Bunny (Blender Foundation, 2008)".to_owned(),
        size: 1_250_000_000,
        files: 0,
        kind: Kind::Video,
        adult: false,
        verified: true,
        added: now - 86_400 * 400,
        seen: now - 86_400 * 400,
        times_seen: 0,
        seeds: None,
        leechers: None,
        checked: None,
        score: 4.5,
        source: Some(super::sources::ARCHIVE.to_owned()),
        link: Some(
            "https://archive.org/download/BigBuckBunny_124/BigBuckBunny_124_archive.torrent"
                .to_owned(),
        ),
    });
    Sample {
        hits,
        details,
        state: State::Crawling,
        torrents: 18_423,
        bytes: 61_000_000,
        rate: 15_800.0,
        per_hour: 640.0,
    }
}
