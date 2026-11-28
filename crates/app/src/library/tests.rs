//! The Library's grouping, its incremental updates and files that went, against a made-up disk.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mdm_torrent::FileEntry;

use super::layout::{self, Block, Page, Tile};
use super::media::{Media, What, classify, id_of};
use super::scan::{Disk, Source, TorrentSource, scan};
use super::shelves::{Snapshot, build, next_episode};
use super::words::Shelf;
use super::worker::{Job, Worker};
use crate::app::player::memory::{Memory, file_key, torrent_key};

/// A disk of made-up files: their sizes, torrents' file lists, and how often a torrent's list
/// was read (each read is a scan).
#[derive(Clone, Default)]
struct FakeDisk {
    files: Arc<Mutex<HashMap<PathBuf, u64>>>,
    torrents: Arc<Mutex<HashMap<String, Vec<FileEntry>>>>,
    reads: Arc<Mutex<usize>>,
}

impl FakeDisk {
    fn add(&self, p: &Path) {
        self.files.lock().unwrap().insert(p.to_owned(), 100);
    }
    fn remove(&self, p: &Path) {
        self.files.lock().unwrap().remove(p);
    }
}

impl Disk for FakeDisk {
    fn torrent_files(&self, hash: &str) -> Option<Vec<FileEntry>> {
        *self.reads.lock().unwrap() += 1;
        self.torrents.lock().unwrap().get(hash).cloned()
    }
    fn is_file(&self, path: &Path) -> bool {
        self.files.lock().unwrap().contains_key(path)
    }
    fn is_dir(&self, _: &Path) -> bool {
        false
    }
    fn size(&self, path: &Path) -> Option<u64> {
        self.files.lock().unwrap().get(path).copied()
    }
    fn walk(&self, _: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
}

fn file(item: u64, path: &str, added: i64) -> Media {
    let path = PathBuf::from(path);
    let key = file_key(&path);
    Media {
        id: id_of(&key),
        item,
        video: !path.to_string_lossy().ends_with(".flac"),
        what: classify(&path),
        key,
        path,
        size: 0,
        added,
        torrent: None,
        subs: Vec::new(),
    }
}

fn names(snap: &Snapshot, list: &[usize]) -> Vec<String> {
    list.iter().map(|&i| snap.media[i].name()).collect()
}

/// Shows by season (the specials last) and episode, each show's next episode, films by title,
/// albums by folder with their tracks in order, Recently added once per download.
#[test]
fn series_seasons_films_and_albums() {
    let media = vec![
        file(1, "T/Show/Show.S02E01.mkv", 30),
        file(1, "T/Show/Show.S01E02.mkv", 30),
        file(1, "T/Show/Show.S01E01.mkv", 30),
        file(1, "T/Show/Show.S00E01.Special.mkv", 30),
        file(2, "T/Other.Show.S01E01.mkv", 20),
        file(3, "M/The.Film.2019.1080p.mkv", 10),
        file(4, "M/Another Film.mp4", 40),
        file(5, "A/Album/02 - Two.flac", 5),
        file(5, "A/Album/01 - One.flac", 5),
        file(5, "A/Album/10 - Ten.flac", 5),
    ];
    let snap = build(media, Memory::default(), 0);
    let s = &snap.shelves;
    assert_eq!(s.series.len(), 2);
    let show = s.series.iter().find(|x| x.name == "Show").unwrap();
    assert_eq!(
        show.seasons.iter().map(|x| x.number).collect::<Vec<_>>(),
        [1, 2, 0],
        "the specials last"
    );
    assert_eq!(
        names(&snap, &show.seasons[0].episodes),
        ["Show.S01E01.mkv", "Show.S01E02.mkv"]
    );
    assert_eq!(show.episodes, 4);
    // Nothing watched: the first episode is next.
    assert_eq!(snap.media[show.next.unwrap()].name(), "Show.S01E01.mkv");
    assert_eq!(
        names(&snap, &s.movies),
        ["Another Film.mp4", "The.Film.2019.1080p.mkv"]
    );
    assert_eq!(s.albums.len(), 1);
    assert_eq!(
        names(&snap, &s.albums[0].tracks),
        ["01 - One.flac", "02 - Two.flac", "10 - Ten.flac"]
    );
    // Recently added: each download once, the latest first.
    assert_eq!(
        s.recent
            .iter()
            .map(|&i| snap.media[i].item)
            .collect::<Vec<_>>(),
        [4, 1, 2, 3, 5]
    );
    // What plays with an episode: the show's episodes in order, from it.
    let at = snap.by_id[&id_of(&file_key(Path::new("T/Show/Show.S01E02.mkv")))];
    let (list, start) = snap.playlist_for(at);
    assert_eq!(
        names(&snap, &list),
        [
            "Show.S01E01.mkv",
            "Show.S01E02.mkv",
            "Show.S02E01.mkv",
            "Show.S00E01.Special.mkv"
        ]
    );
    assert_eq!(start, 1);
    // A track: its album from it; a film: alone.
    let track = snap.by_id[&id_of(&file_key(Path::new("A/Album/02 - Two.flac")))];
    assert_eq!(snap.playlist_for(track).1, 1);
    assert_eq!(snap.playlist_for(s.movies[0]).0.len(), 1);
}

/// The next episode: the one in progress, else after the last watched, else the first
/// unwatched at all; none once all are watched.
#[test]
fn the_next_episode() {
    let keys = ["e1", "e2", "e3", "e4"];
    let eps = [0, 1, 2, 3];
    let key = |i: usize| keys[i];
    let mut m = Memory::default();
    assert_eq!(next_episode(&eps, key, &m), Some(0));
    m.watch("e1", 1);
    m.watch("e2", 2);
    assert_eq!(next_episode(&eps, key, &m), Some(2));
    // Started further on: that one.
    m.left("e4", 300.0, 1500.0, 3);
    assert_eq!(next_episode(&eps, key, &m), Some(3));
    m.places.clear();
    // The last ones watched, an earlier one not: that one.
    m.watch("e4", 4);
    assert_eq!(next_episode(&eps, key, &m), Some(2));
    m.watch("e3", 5);
    assert_eq!(next_episode(&eps, key, &m), None, "all watched");
}

/// Continue watching: videos started and not finished, the most recently left first; a song
/// left in the middle isn't there, a long sound is; watched files and shows marked.
#[test]
fn continue_watching_in_order_and_watched() {
    let media = vec![
        file(1, "M/A.mkv", 1),
        file(2, "M/B.mkv", 1),
        file(3, "M/C.mkv", 1),
        file(4, "A/Song.flac", 1),
        file(5, "A/Book.flac", 1),
    ];
    let k = |i: usize| media[i].key.clone();
    let mut mem = Memory::default();
    mem.left(&k(0), 100.0, 1000.0, 10);
    mem.left(&k(1), 200.0, 1000.0, 30);
    mem.left(&k(2), 300.0, 1000.0, 20);
    mem.left(&k(3), 60.0, 200.0, 40);
    mem.left(&k(4), 600.0, 3.0 * 3600.0, 5);
    mem.watch(&k(2), 25);
    let snap = build(media, mem, 0);
    assert_eq!(
        names(&snap, &snap.shelves.resume),
        ["B.mkv", "A.mkv", "Book.flac"]
    );
    let b = &snap.media[snap.shelves.resume[0]];
    assert!((snap.progress(b).unwrap() - 0.2).abs() < 1e-6);
    let c = snap.get(id_of(&file_key(Path::new("M/C.mkv")))).unwrap();
    assert!(snap.watched(c));
    assert_eq!(snap.progress(c), None);
}

/// The worker scans only what is new or changed, drops what left the list, and leaves out the
/// files that went (back when they come back).
#[test]
fn incremental_updates_and_files_that_went() {
    let disk = FakeDisk::default();
    let hash = "abcd".to_owned();
    let folder = PathBuf::from("D:/T/Show");
    let files = vec![
        FileEntry {
            path: PathBuf::from("Show/Show.S01E01.mkv"),
            size: 900,
            padding: false,
        },
        FileEntry {
            path: PathBuf::from("Show/Show.S01E02.mkv"),
            size: 900,
            padding: false,
        },
        FileEntry {
            path: PathBuf::from("Show/Show.S01E01.en.srt"),
            size: 1,
            padding: false,
        },
        FileEntry {
            path: PathBuf::from("Show/Sample/sample.mkv"),
            size: 10,
            padding: false,
        },
    ];
    for f in &files {
        disk.add(&folder.join(&f.path));
    }
    disk.torrents.lock().unwrap().insert(hash.clone(), files);
    let movie = PathBuf::from("D:/M/The.Film.2019.mkv");
    disk.add(&movie);
    let torrent = Source {
        item: 1,
        dest: folder.join("Show"),
        added: 50,
        torrent: Some(TorrentSource {
            hash: hash.clone(),
            folder: folder.clone(),
            chosen: None,
        }),
        files: None,
    };
    let plain = Source {
        item: 2,
        dest: movie.clone(),
        added: 60,
        torrent: None,
        files: None,
    };
    let mut w = Worker::new(None, Box::new(disk.clone()));
    assert!(w.take(Job::Sources(vec![torrent.clone(), plain.clone()])));
    let snap = w.snapshot();
    // The sample left out; the episode's subtitles found; keys by hash and index.
    assert_eq!(snap.media.len(), 3);
    let e1 = snap.get(id_of(&torrent_key(&hash, 0))).unwrap();
    assert_eq!(e1.subs, [folder.join("Show/Show.S01E01.en.srt")]);
    assert!(matches!(e1.what, What::Episode { episode: 1, .. }));
    assert_eq!(snap.get(id_of(&file_key(&movie))).unwrap().size, 100);
    assert_eq!(*disk.reads.lock().unwrap(), 1);
    // The same downloads again: nothing scanned, nothing changed.
    assert!(!w.take(Job::Sources(vec![torrent.clone(), plain.clone()])));
    assert_eq!(*disk.reads.lock().unwrap(), 1);
    // A new one finished: only it is scanned.
    let song = PathBuf::from("D:/A/Album/01 - Song.flac");
    disk.add(&song);
    let third = Source {
        item: 3,
        dest: song.clone(),
        added: 70,
        torrent: None,
        files: None,
    };
    assert!(w.take(Job::Sources(vec![
        torrent.clone(),
        plain.clone(),
        third.clone()
    ])));
    assert_eq!(
        *disk.reads.lock().unwrap(),
        1,
        "the torrent wasn't read again"
    );
    assert_eq!(w.snapshot().shelves.albums.len(), 1);
    // Its files chosen again (its stamp changed): it alone scanned again.
    let mut fewer = torrent.clone();
    fewer.torrent.as_mut().unwrap().chosen = Some(vec![1]);
    assert!(w.take(Job::Sources(vec![
        fewer.clone(),
        plain.clone(),
        third.clone()
    ])));
    assert_eq!(*disk.reads.lock().unwrap(), 2);
    assert_eq!(w.snapshot().shelves.series[0].episodes, 1);
    // A file deleted: left out at the next look, counted as gone; back when it comes back.
    disk.remove(&movie);
    assert!(w.take(Job::Recheck));
    let snap = w.snapshot();
    assert!(snap.shelves.movies.is_empty());
    assert_eq!(snap.gone, 1);
    assert!(!w.take(Job::Recheck), "nothing else changed");
    disk.add(&movie);
    assert!(w.take(Job::Recheck));
    assert_eq!(w.snapshot().shelves.movies.len(), 1);
    // A download removed from the list: its files go with it.
    assert!(w.take(Job::Sources(vec![plain.clone()])));
    let snap = w.snapshot();
    assert_eq!(snap.media.len(), 1);
    assert_eq!(snap.downloads, 1);
}

/// Marks and places written by the worker into the player's memory: watched, unwatched,
/// Continue watching's entry taken off; the player's changes read again.
#[test]
fn marks_go_to_the_players_memory() {
    let dir = tempfile::tempdir().unwrap();
    let disk = FakeDisk::default();
    let movie = PathBuf::from("D:/M/Film.mkv");
    disk.add(&movie);
    let key = file_key(&movie);
    Memory::edit(dir.path(), |m| m.left(&key, 300.0, 3000.0, 1)).unwrap();
    let mut w = Worker::new(Some(dir.path().to_owned()), Box::new(disk));
    w.take(Job::Sources(vec![Source {
        item: 1,
        dest: movie.clone(),
        added: 1,
        torrent: None,
        files: None,
    }]));
    assert_eq!(w.snapshot().shelves.resume.len(), 1);
    w.take(Job::Forget(key.clone()));
    assert!(w.snapshot().shelves.resume.is_empty());
    assert_eq!(Memory::load(dir.path()).start(&key), None);
    w.take(Job::Watched(key.clone(), true));
    assert!(Memory::load(dir.path()).is_watched(&key));
    w.take(Job::Watched(key.clone(), false));
    assert!(!Memory::load(dir.path()).is_watched(&key));
    // The player wrote: read again.
    Memory::edit(dir.path(), |m| m.left(&key, 500.0, 3000.0, 9)).unwrap();
    w.take(Job::Memory);
    let snap = w.snapshot();
    assert_eq!(snap.place(&snap.media[0]).map(|p| p.pos), Some(500.0));
}

/// A finished download's files: a plain file that plays, a torrent's chosen files with its
/// extras left out, nothing for a file that doesn't play.
#[test]
fn what_a_download_holds() {
    let disk = FakeDisk::default();
    let files = vec![
        FileEntry {
            path: PathBuf::from("Film/Film.mkv"),
            size: 4000,
            padding: false,
        },
        FileEntry {
            path: PathBuf::from("Film/Featurettes/Making.mkv"),
            size: 300,
            padding: false,
        },
        FileEntry {
            path: PathBuf::from("Film/Soundtrack/01 - Theme.flac"),
            size: 30,
            padding: false,
        },
    ];
    disk.torrents.lock().unwrap().insert("h".into(), files);
    let t = Source {
        item: 1,
        dest: PathBuf::from("D:/T/Film"),
        added: 1,
        torrent: Some(TorrentSource {
            hash: "h".into(),
            folder: PathBuf::from("D:/T"),
            chosen: None,
        }),
        files: None,
    };
    let found: HashSet<String> = scan(&t, &disk).iter().map(|m| m.name()).collect();
    assert_eq!(
        found,
        ["Film.mkv", "01 - Theme.flac"].map(String::from).into()
    );
    let only = Source {
        torrent: Some(TorrentSource {
            chosen: Some(vec![2]),
            ..t.torrent.clone().unwrap()
        }),
        ..t.clone()
    };
    assert_eq!(scan(&only, &disk).len(), 1);
}

/// The first page: a row of Continue watching, two rows at most of each other shelf with its
/// "See all"; a shelf's page whole; a show's page by season; a gone show falls back.
#[test]
fn pages_laid_out_in_blocks() {
    let snap = super::sample::snapshot(1_000_000);
    let width = 1000.0;
    let home = layout::layout(&snap, &Page::Home, width);
    assert!(!home.fell_back);
    let headings: Vec<Shelf> = home
        .blocks
        .iter()
        .filter_map(|(b, _)| match b {
            Block::Heading { shelf, .. } => Some(*shelf),
            _ => None,
        })
        .collect();
    assert_eq!(
        headings,
        [
            Shelf::Resume,
            Shelf::Series,
            Shelf::Movies,
            Shelf::Music,
            Shelf::Recent
        ]
    );
    assert!(home.cols >= 4, "{}", home.cols);
    let resume_rows = home
        .blocks
        .iter()
        .skip(1)
        .take_while(|(b, _)| matches!(b, Block::Tiles { .. }))
        .count();
    assert_eq!(resume_rows, 1);
    let total: f32 = home.blocks.iter().map(|(_, h)| h).sum::<f32>() + 2.0 * layout::PAD;
    assert!((home.total - total).abs() < 0.5);
    let movies = layout::layout(&snap, &Page::Shelf(Shelf::Movies), width);
    let tiles = movies
        .tiles
        .iter()
        .filter(|t| matches!(t, Tile::Media(_)))
        .count();
    assert_eq!(tiles, snap.shelves.movies.len());
    let key = snap.shelves.series[0].key.clone();
    let show = layout::layout(&snap, &Page::Show(key), width);
    assert!(matches!(show.blocks[0].0, Block::Hero));
    assert!(
        show.blocks
            .iter()
            .any(|(b, _)| matches!(b, Block::Season(_)))
    );
    let gone = layout::layout(&snap, &Page::Show("no such show".into()), width);
    assert!(gone.fell_back);
    // Narrow: one column at least, nothing wider than the room.
    let narrow = layout::layout(&snap, &Page::Home, 200.0);
    assert!(narrow.cols >= 1 && narrow.tile_w <= 200.0);
    // Empty: one empty block.
    let empty = layout::layout(&Snapshot::default(), &Page::Home, width);
    assert!(matches!(empty.blocks[0].0, Block::Empty));
}

/// Thousands of files: the Library is made fast enough for its thread, and a page's layout
/// for every frame.
#[test]
fn thousands_of_files_quickly() {
    let mut media = Vec::new();
    for s in 0..40 {
        for e in 1..=25 {
            media.push(file(
                s,
                &format!("T/Show {s}/Show {s} S01E{e:02}.mkv"),
                i64::from(e),
            ));
        }
    }
    for n in 0..3000 {
        media.push(file(1000 + n, &format!("M/Film {n}.mp4"), n as i64));
    }
    let started = std::time::Instant::now();
    let snap = build(media, Memory::default(), 0);
    let built = started.elapsed();
    assert_eq!(snap.shelves.series.len(), 40);
    assert_eq!(snap.shelves.movies.len(), 3000);
    let started = std::time::Instant::now();
    let l = layout::layout(&snap, &Page::Shelf(Shelf::Movies), 1200.0);
    let laid = started.elapsed();
    assert_eq!(l.tiles.len(), 3000);
    println!("4000 files: made in {built:?}, the movies' page laid out in {laid:?}");
    assert!(built.as_millis() < 2000, "{built:?}");
    assert!(laid.as_millis() < 50, "{laid:?}");
}
