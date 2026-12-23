//! The Library's grouping, its incremental updates and files that went, against a made-up disk.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_torrent::FileEntry;

use super::filter::{self, Filter, Query};
use super::layout::{self, Block, Heading, Page};
use super::media::{Facts, Media, What, id_of};
use super::probe::{self, Probe};
use super::scan::{Disk, RealDisk, Source, TorrentSource, scan};
use super::shelves::{Snapshot, build, next_episode};
use super::worker::{Job, Ran, Steps, Worker, coalesce};
use crate::app::player::memory::{Memory, file_key, torrent_key};

/// A disk of made-up files: their sizes, torrents' file lists, and how often a torrent's list
/// was read (each read is a scan).
#[derive(Clone, Default)]
struct FakeDisk {
    files: Arc<Mutex<HashMap<PathBuf, u64>>>,
    torrents: Arc<Mutex<HashMap<String, Vec<FileEntry>>>>,
    reads: Arc<Mutex<usize>>,
    /// What each file's header says (nothing for the others).
    probes: Arc<Mutex<HashMap<PathBuf, Probe>>>,
    /// How long each look at a download's place takes (a slow disk), and how many were made.
    delay: Arc<Mutex<Duration>>,
    dirs: Arc<Mutex<usize>>,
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
        *self.dirs.lock().unwrap() += 1;
        let delay = *self.delay.lock().unwrap();
        std::thread::sleep(delay);
        false
    }
    fn size(&self, path: &Path) -> Option<u64> {
        self.files.lock().unwrap().get(path).copied()
    }
    fn walk(&self, _: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
    fn probe(&self, path: &Path) -> Probe {
        self.probes
            .lock()
            .unwrap()
            .get(path)
            .copied()
            .unwrap_or_default()
    }
}

fn file(item: u64, path: &str, added: i64) -> Media {
    let path = PathBuf::from(path);
    Media {
        added,
        ..Media::new(item, file_key(&path), path, &Facts::default())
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
        sound: false,
        web: false,
    };
    let plain = Source {
        item: 2,
        dest: movie.clone(),
        added: 60,
        torrent: None,
        files: None,
        sound: false,
        web: false,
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
        sound: false,
        web: false,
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

/// Thousands of finished downloads (read on several threads at once): each one's file found
/// once, with its size, and the ones gone counted, whatever thread read them.
#[test]
fn thousands_of_downloads_are_read_on_several_threads() {
    let disk = FakeDisk::default();
    let sources: Vec<Source> = (0..3000u64)
        .map(|k| {
            let dest = PathBuf::from(format!(
                "D:/V/Show {} S01E{:02} Episode {k}.mp4",
                k % 50,
                k % 24 + 1
            ));
            if k % 10 != 0 {
                disk.add(&dest);
            }
            Source {
                item: k,
                dest,
                added: k as i64,
                torrent: None,
                files: None,
                sound: false,
                web: false,
            }
        })
        .collect();
    let mut w = Worker::new(None, Box::new(disk.clone()));
    let t = std::time::Instant::now();
    assert!(w.take(Job::Sources(sources.clone())));
    println!("3000 downloads read in {:?}", t.elapsed());
    let snap = w.snapshot();
    assert_eq!(snap.media.len(), 2700);
    assert_eq!(snap.gone, 300);
    assert!(snap.media.iter().all(|m| m.size == 100));
    // Again: nothing read, nothing changed.
    assert!(!w.take(Job::Sources(sources)));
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
        sound: false,
        web: false,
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
        sound: false,
        web: false,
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

/// The first page: a row of Continue watching, then the All view's list whole; Continue
/// watching's page; a show's page by season; a gone show falls back; nothing matching says so.
#[test]
fn pages_laid_out_in_blocks() {
    let snap = super::sample::snapshot(1_000_000);
    let width = 1000.0;
    let q = Query::default();
    let list = filter::list(&snap, &q);
    let home = layout::layout(&snap, &Page::Home, &list, &q, width);
    assert!(!home.fell_back);
    let headings: Vec<Heading> = home
        .blocks
        .iter()
        .filter_map(|(b, _)| match b {
            Block::Heading { title, .. } => Some(*title),
            _ => None,
        })
        .collect();
    assert_eq!(headings, [Heading::Resume, Heading::List(Filter::All)]);
    assert!(home.cols >= 4, "{}", home.cols);
    let resume_rows = home
        .blocks
        .iter()
        .skip(1)
        .take_while(|(b, _)| matches!(b, Block::Tiles { .. }))
        .count();
    assert_eq!(resume_rows, 1);
    // The list whole after it, every tile once.
    let listed = home.tiles.len() - snap.shelves.resume.len().min(home.cols);
    assert_eq!(listed, list.len());
    let total: f32 = home.blocks.iter().map(|(_, h)| h).sum::<f32>() + 2.0 * layout::PAD;
    assert!((home.total - total).abs() < 0.5);
    // Filtered or searched: the list alone, under its filter's name.
    let movies = Query {
        filter: Filter::Movies,
        ..Query::default()
    };
    let l = layout::layout(
        &snap,
        &Page::Home,
        &filter::list(&snap, &movies),
        &movies,
        width,
    );
    assert!(matches!(
        l.blocks[0].0,
        Block::Heading {
            title: Heading::List(Filter::Movies),
            count: 6,
            ..
        }
    ));
    let none = Query {
        search: "no such words".into(),
        ..Query::default()
    };
    let l = layout::layout(
        &snap,
        &Page::Home,
        &filter::list(&snap, &none),
        &none,
        width,
    );
    assert!(l.blocks.iter().any(|(b, _)| matches!(b, Block::NoMatch)));
    // Continue watching whole.
    let resume = layout::layout(&snap, &Page::Resume, &list, &q, width);
    assert_eq!(resume.tiles.len(), snap.shelves.resume.len());
    let key = snap.shelves.series[0].key.clone();
    let show = layout::layout(&snap, &Page::Show(key), &list, &q, width);
    assert!(matches!(show.blocks[0].0, Block::Hero));
    assert!(
        show.blocks
            .iter()
            .any(|(b, _)| matches!(b, Block::Season(_)))
    );
    let gone = layout::layout(&snap, &Page::Show("no such show".into()), &list, &q, width);
    assert!(gone.fell_back);
    // Narrow: one column at least, nothing wider than the room.
    let narrow = layout::layout(&snap, &Page::Home, &list, &q, 200.0);
    assert!(narrow.cols >= 1 && narrow.tile_w <= 200.0);
    // Empty: one empty block.
    let empty = layout::layout(&Snapshot::default(), &Page::Home, &[], &q, width);
    assert!(matches!(empty.blocks[0].0, Block::Empty));
}

/// What a file holds decides what it is, its header read as it is scanned: a song saved as
/// .webm or .mp4 (only Opus or AAC in it) is Music, a short clip is a Video, a film stays a
/// Movie and an episode an episode; a download that chose the sound only is a song too.
#[test]
fn what_a_file_holds_decides_its_shelf() {
    let disk = FakeDisk::default();
    let probes = [
        ("D:/V/Night Drive [abcdefghijk].webm", Some(false), 214.0),
        ("D:/V/Night Drive.mp4", Some(false), 214.0),
        ("D:/V/Paper Cranes.mp4", Some(true), 312.0),
        ("D:/M/The.Film.2019.1080p.mkv", Some(true), 6000.0),
        ("D:/M/A Long Home Video.mp4", Some(true), 3000.0),
        ("D:/T/Show.S01E01.mkv", Some(true), 300.0),
    ];
    for (p, video, secs) in probes {
        disk.add(Path::new(p));
        disk.probes.lock().unwrap().insert(
            PathBuf::from(p),
            Probe {
                video,
                length: Some(secs),
            },
        );
    }
    let source = |item: u64, p: &str, sound: bool| Source {
        item,
        dest: PathBuf::from(p),
        added: item as i64,
        torrent: None,
        files: None,
        sound,
        web: false,
    };
    let kind = |src: &Source| {
        let found = scan(src, &disk);
        assert_eq!(found.len(), 1);
        (Filter::of(&found[0]), found[0].video, found[0].length)
    };
    assert_eq!(
        kind(&source(1, probes[0].0, false)),
        (Filter::Music, false, Some(214.0))
    );
    assert_eq!(kind(&source(2, probes[1].0, false)).0, Filter::Music);
    assert_eq!(kind(&source(3, probes[2].0, false)).0, Filter::Videos);
    assert_eq!(kind(&source(4, probes[3].0, false)).0, Filter::Movies);
    assert_eq!(kind(&source(5, probes[4].0, false)).0, Filter::Movies);
    assert_eq!(kind(&source(6, probes[5].0, false)).0, Filter::Series);
    // Its header unread (a file of its kind DDM can't read), its download kept only the sound.
    assert_eq!(
        kind(&source(7, "D:/V/Chosen.webm", true)),
        (Filter::Music, false, None)
    );
    // A real file on the disk: an MP4 of sound alone (its moov at its end) is a song.
    let dir = tempfile::tempdir().unwrap();
    let song = dir.path().join("Night Drive.mp4");
    std::fs::write(&song, probe::fake::mp4(false, 214, true)).unwrap();
    let clip = dir.path().join("Clip.webm");
    std::fs::write(&clip, probe::fake::webm(true, 95.0)).unwrap();
    let real = |p: &Path| {
        let src = Source {
            dest: p.to_owned(),
            ..source(8, "", false)
        };
        let found = scan(&src, &RealDisk);
        (Filter::of(&found[0]), found[0].length.map(f64::round))
    };
    assert_eq!(real(&song), (Filter::Music, Some(214.0)));
    assert_eq!(real(&clip), (Filter::Videos, Some(95.0)));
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
    let q = Query {
        filter: Filter::Movies,
        ..Query::default()
    };
    let list = filter::list(&snap, &q);
    let listed = started.elapsed();
    let started = std::time::Instant::now();
    let l = layout::layout(&snap, &Page::Home, &list, &q, 1200.0);
    let laid = started.elapsed();
    assert_eq!(l.tiles.len(), 3000);
    println!(
        "4000 files: made in {built:?}, the movies listed in {listed:?}, laid out in {laid:?}"
    );
    assert!(listed.as_millis() < 500, "{listed:?}");
    assert!(built.as_millis() < 2000, "{built:?}");
    assert!(laid.as_millis() < 50, "{laid:?}");
}

fn films(disk: &FakeDisk, n: u64) -> Vec<Source> {
    (0..n)
        .map(|k| {
            let dest = PathBuf::from(format!("D:/V/Film {k} (2001).mkv"));
            disk.add(&dest);
            Source {
                item: k,
                dest,
                added: k as i64,
                torrent: None,
                files: None,
                sound: false,
                web: false,
            }
        })
        .collect()
}

/// A disk that takes its time (a network folder that stopped answering): a pass reads only
/// within its time, what is left waits for the next pass (at once), and each download is read
/// once.
#[test]
fn a_slow_disk_never_holds_a_pass_long() {
    let disk = FakeDisk::default();
    let sources = films(&disk, 300);
    *disk.delay.lock().unwrap() = Duration::from_millis(15);
    let budget = Duration::from_millis(150);
    let mut w = Worker::new(None, Box::new(disk.clone())).with_budget(budget);
    let t = Instant::now();
    let first = w
        .pass(vec![Job::Sources(sources.clone())])
        .expect("some read");
    let took = t.elapsed();
    // The reads under way when its time ran out finish; none starts after.
    assert!(took < budget + Duration::from_millis(600), "{took:?}");
    assert!(w.behind());
    assert!(
        !first.media.is_empty() && first.media.len() < 300,
        "{}",
        first.media.len()
    );
    let mut passes = 1;
    while w.behind() {
        w.pass(Vec::new());
        passes += 1;
        assert!(passes < 200, "it keeps up");
    }
    assert_eq!(w.snapshot().media.len(), 300);
    assert_eq!(*disk.dirs.lock().unwrap(), 300, "each download read once");
    println!("300 downloads on a slow disk: {passes} passes, the first {took:?}");
    // The same list again: nothing to read.
    assert!(w.pass(vec![Job::Sources(sources)]).is_none());
    assert_eq!(*disk.dirs.lock().unwrap(), 300);
}

/// A computer so busy that a pass's time is over before its first read: each pass still reads one,
/// so the Library fills.
#[test]
fn a_pass_out_of_time_still_reads_one() {
    let disk = FakeDisk::default();
    let sources = films(&disk, 5);
    let mut w = Worker::new(None, Box::new(disk.clone())).with_budget(Duration::ZERO);
    let first = w.pass(vec![Job::Sources(sources)]).expect("one read");
    assert_eq!(first.media.len(), 1);
    let mut passes = 1;
    while w.behind() {
        w.pass(Vec::new());
        passes += 1;
    }
    assert_eq!((passes, w.snapshot().media.len()), (5, 5));
}

/// The jobs that piled up while a pass was slow, taken as one: the last list of downloads
/// only (the others are stale), the player's memory read once, the files looked at once, the
/// marks and the Library's showing in order.
#[test]
fn a_backlog_of_jobs_is_taken_as_one() {
    let disk = FakeDisk::default();
    let (one, two) = (films(&disk, 1), films(&disk, 2));
    let out = coalesce(vec![
        Job::Sources(one.clone()),
        Job::Memory,
        Job::Watched("k".into(), true),
        Job::Sources(two),
        Job::Recheck,
        Job::Memory,
        Job::Sources(one),
        Job::Recheck,
        Job::Forget("j".into()),
        Job::Shown(true),
    ]);
    let said: Vec<String> = out
        .iter()
        .map(|j| match j {
            Job::Sources(s) => format!("sources {}", s.len()),
            Job::Memory => "memory".into(),
            Job::Shown(on) => format!("shown {on}"),
            Job::Recheck => "recheck".into(),
            Job::Watched(k, on) => format!("watched {k} {on}"),
            Job::Forget(k) => format!("forget {k}"),
        })
        .collect();
    assert_eq!(
        said,
        [
            "sources 1",
            "memory",
            "watched k true",
            "recheck",
            "forget j",
            "shown true"
        ]
    );
}

/// Each snapshot shares the player's memory with the Library's thread (copying it for each, at
/// the thread's lowest priority, is what took 344 s); a mark makes a new one for the snapshots
/// after, those before keep theirs.
#[test]
fn snapshots_share_the_players_memory() {
    let mut w = Worker::new(None, Box::new(FakeDisk::default()));
    let (a, b) = (w.snapshot(), w.snapshot());
    assert!(Arc::ptr_eq(&a.memory, &b.memory));
    assert!(Arc::ptr_eq(&a.memory, w.memory()));
    w.take(Job::Watched("k".into(), true));
    let c = w.snapshot();
    assert!(c.memory.is_watched("k"));
    assert!(!a.memory.is_watched("k"));
    assert!(Arc::ptr_eq(&c.memory, w.memory()));
}

/// A slow pass says in the log where its time went: its slowest step, what its thread got of
/// the processor, the page faults, the system's memory.
#[test]
fn a_slow_pass_says_where_its_time_went() {
    let mut steps = Steps::default();
    steps.add("reading the downloads' files", Duration::from_millis(1200));
    steps.add("making the snapshot", Duration::from_millis(300));
    steps.add("reading the downloads' files", Duration::from_millis(800));
    let ran = Ran {
        cpu_ms: 15,
        faults: Some(91_000),
    };
    assert_eq!(
        steps.slow_pass(
            Duration::from_secs(344),
            Some(ran),
            Some("97% in use, 410 MB of 15.8 GB free")
        ),
        "library: a pass took 344.0 s, most of it reading the downloads' files (2.0 s); its \
         thread ran 15 ms of it, 91000 page faults meanwhile; memory: 97% in use, 410 MB of \
         15.8 GB free"
    );
    let waited = Steps::default().slow_pass(Duration::from_secs(5), None, None);
    assert_eq!(
        waited,
        "library: a pass took 5.0 s, in none of its steps (waiting for the system)"
    );
}

/// A look at a long list goes on where it stopped, and says the same as one made at once.
#[test]
fn a_look_at_the_downloads_goes_a_part_at_a_time() {
    let mut items: Vec<_> = (0..600)
        .map(|id| {
            let mut i = crate::model::Item::new(
                id,
                "https://example.com/a.mp4".parse().unwrap(),
                format!("C:/Films/{id}.mp4").into(),
                crate::model::Category::General,
            );
            i.status = crate::model::Status::Complete;
            i
        })
        .collect();
    let at_once =
        |items: &[crate::model::Item]| super::Look::default().go_on(items, || true).unwrap();
    let whole = at_once(&items);
    // 256 rows, 256 more, the last 88.
    let mut look = super::Look::default();
    assert_eq!(look.go_on(&items, || false), None);
    assert_eq!(look.go_on(&items, || false), None);
    assert_eq!(look.go_on(&items, || false), Some(whole));
    // The last one counts too.
    items[599].missing = true;
    assert_ne!(at_once(&items), whole);
    // Most of them deleted between two parts: it ends.
    let mut look = super::Look::default();
    assert_eq!(look.go_on(&items, || false), None);
    items.truncate(10);
    assert!(look.go_on(&items, || false).is_some());
    assert!(super::Look::default().go_on(&[], || false).is_some());
}
