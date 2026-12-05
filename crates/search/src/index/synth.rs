//! Made-up torrents for the index's measurements (`bench`): names and file lists shaped like
//! what the DHT gives (films and episodes with their release tags, albums of tracks, programs,
//! books, archives), words drawn from a made-up vocabulary of a few thousand, the frequent ones
//! far more often (as real names: "1080p" in many, a title's own word in few), and file counts
//! with the DHT's long tail (most torrents one file, a few hundreds). Same seed, same torrents.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::id::Id;
use crate::info::{File, Torrent};

/// Made-up words: syllables joined, so none is a real title.
fn vocabulary(n: usize) -> Vec<String> {
    const SYL: &[&str] = &[
        "ka", "lo", "mi", "ra", "ten", "sor", "vel", "dan", "ix", "or", "bel", "nu", "sha", "tri",
        "gon", "pe", "lar", "zu", "fen", "dro", "mar", "kel", "vo", "sin", "tal", "ber", "qui",
        "ro", "nex", "ul",
    ];
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while out.len() < n {
        let a = SYL[i % SYL.len()];
        let b = SYL[(i / SYL.len()) % SYL.len()];
        let c = SYL[(i / (SYL.len() * SYL.len())) % SYL.len()];
        let w = match i % 3 {
            0 => format!("{a}{b}"),
            1 => format!("{a}{b}{c}"),
            _ => format!("{b}{a}n"),
        };
        if !out.contains(&w) {
            out.push(w);
        }
        i += 1;
    }
    out
}

pub struct Synth {
    rng: StdRng,
    words: Vec<String>,
    n: u64,
}

const TAGS: &[&str] = &["1080p", "720p", "2160p", "480p"];
const SOURCES: &[&str] = &["WEB-DL", "BluRay", "WEBRip", "HDTV", "DVDRip"];
const CODECS: &[&str] = &["x264", "x265", "HEVC", "AV1"];
const GROUPS: &[&str] = &["NTb", "FLUX", "SPARKS", "RARBG", "YTS", "GalaxyRG", "EDITH"];

impl Synth {
    pub fn new(seed: u64) -> Synth {
        Synth {
            rng: StdRng::seed_from_u64(seed),
            words: vocabulary(6_000),
            n: 0,
        }
    }

    /// A word, the first ones far more often (Zipf-like).
    fn word(&mut self) -> String {
        let u: f64 = self.rng.random::<f64>();
        let i = ((self.words.len() as f64).powf(u) as usize).saturating_sub(1);
        self.words[i.min(self.words.len() - 1)].clone()
    }

    fn title(&mut self, min: usize, max: usize) -> String {
        let n = self.rng.random_range(min..=max);
        (0..n)
            .map(|_| {
                let w = self.word();
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => w,
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.rng.random_range(0..list.len())]
    }

    /// How many files: most one, a long tail to the hundreds.
    fn file_count(&mut self) -> usize {
        let u: f64 = self.rng.random::<f64>();
        if u < 0.55 {
            1
        } else if u < 0.85 {
            self.rng.random_range(2..=12)
        } else if u < 0.97 {
            self.rng.random_range(13..=80)
        } else {
            self.rng.random_range(81..=1000)
        }
    }

    /// The next torrent and its hash.
    pub fn next_torrent(&mut self) -> (Id, Torrent) {
        self.n += 1;
        let mut h = [0u8; 20];
        self.rng.fill(&mut h[..]);
        let count = self.file_count();
        let roll: f64 = self.rng.random::<f64>();
        let year = self.rng.random_range(1950..=2026);
        let (name, files): (String, Vec<File>) = if roll < 0.5 {
            // Films and episodes.
            let title = self.title(1, 4).replace(' ', ".");
            let tag = self.pick(TAGS);
            let src = self.pick(SOURCES);
            let codec = self.pick(CODECS);
            let group = self.pick(GROUPS);
            if count == 1 {
                let name = format!("{title}.{year}.{tag}.{src}.{codec}-{group}");
                let f = File {
                    path: format!("{name}.mkv"),
                    size: self.rng.random_range(300u64 << 20..8u64 << 30),
                };
                (name, vec![f])
            } else {
                let season = self.rng.random_range(1..=12);
                let name = format!("{title}.S{season:02}.{tag}.{src}.{codec}-{group}");
                let files = (1..=count)
                    .map(|e| File {
                        path: format!("{name}/{title}.S{season:02}E{e:02}.{tag}.{codec}.mkv"),
                        size: self.rng.random_range(200u64 << 20..2u64 << 30),
                    })
                    .collect();
                (name, files)
            }
        } else if roll < 0.65 {
            // Albums.
            let artist = self.title(1, 2);
            let album = self.title(1, 3);
            let name = format!("{artist} - {album} ({year}) [FLAC]");
            let files = (1..=count)
                .map(|t| {
                    let song = self.title(1, 3);
                    File {
                        path: format!("{t:02} - {song}.flac"),
                        size: self.rng.random_range(10u64 << 20..60u64 << 20),
                    }
                })
                .collect();
            (name, files)
        } else if roll < 0.75 {
            // Programs.
            let prog = self.title(1, 2);
            let v = self.rng.random_range(1..30);
            let name = format!("{prog} {v}.{} x64", self.rng.random_range(0..10));
            let files = (0..count)
                .map(|i| File {
                    path: if i == 0 {
                        "setup.exe".to_owned()
                    } else {
                        format!("data/{}.dll", self.word())
                    },
                    size: self.rng.random_range(1u64 << 10..200u64 << 20),
                })
                .collect();
            (name, files)
        } else if roll < 0.85 {
            // Books.
            let author = self.title(2, 2);
            let book = self.title(2, 5);
            let name = format!("{author} - {book} ({year})");
            let files = (0..count)
                .map(|i| File {
                    path: format!("{book} {i}.{}", if i % 2 == 0 { "epub" } else { "pdf" }),
                    size: self.rng.random_range(100u64 << 10..30u64 << 20),
                })
                .collect();
            (name, files)
        } else {
            // Archives, pictures, the rest.
            let name = format!("{} {}", self.title(1, 3), self.rng.random_range(1..999));
            let files = (0..count)
                .map(|i| File {
                    path: format!("{}/{} {i:03}.jpg", self.word(), self.word()),
                    size: self.rng.random_range(100u64 << 10..10u64 << 20),
                })
                .collect();
            (name, files)
        };
        let size = files.iter().map(|f| f.size).sum();
        let t = Torrent {
            name,
            size,
            file_count: files.len() as u64,
            files,
        };
        (Id(h), t)
    }

    /// A word of the vocabulary by rank (0: the most frequent), for the queries.
    pub fn word_at(&self, rank: usize) -> &str {
        &self.words[rank.min(self.words.len() - 1)]
    }
}
