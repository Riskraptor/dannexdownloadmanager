//! The files ticked are the only ones downloaded, end to end, from a local seed: none of the
//! unticked files reaches the torrent's folder, not even the parts of the pieces they share with
//! ticked ones (kept in the session's data, `parking`); the sizes and "done" are the ticked
//! files' to the byte; ticking more later brings them whole; a recheck, a restart and Add
//! trackers keep the choice; unticked before anything of theirs came, files DDM made leave the
//! folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mdm_torrent::{Config, Meta, Phase, Source, Stats, Torrents, librqbit};

const PIECE: u32 = 16 * 1024;

/// Bytes of their own for file `seed`.
fn data(seed: u64, len: usize) -> Vec<u8> {
    (0..len as u64)
        .map(|i| (i.wrapping_mul(31).wrapping_add(seed * 97) % 251) as u8)
        .collect()
}

/// A season pack: three episodes whose pieces they share with each other, a sample and the
/// release notes. Sizes straddle the 16 KiB pieces.
const FILES: &[(&str, usize)] = &[
    ("Season 1/Show.S01E01.mkv", 40_000),
    ("Season 1/Show.S01E02.mkv", 50_000),
    ("Season 1/Show.S01E03.mkv", 30_001),
    ("Sample/show.sample.mkv", 7_000),
    ("Show.nfo", 900),
];

struct Pack {
    _dir: tempfile::TempDir,
    root: PathBuf,
    torrent: Vec<u8>,
    seeder: Torrents,
    seeder_at: std::net::SocketAddr,
}

async fn session(state: PathBuf) -> Torrents {
    Torrents::start(Config {
        dht: false,
        offline: true,
        ..Config::new(state)
    })
    .await
    .unwrap()
}

/// The pack, made into a torrent, and a seeder sharing it whole.
async fn pack() -> Pack {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("seed").join("Show");
    for (k, (name, len)) in FILES.iter().enumerate() {
        let p = root.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, data(k as u64, *len)).unwrap();
    }
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
    let torrent = librqbit::create_torrent(
        &root,
        librqbit::CreateTorrentOptions {
            name: Some("Show"),
            trackers: Vec::new(),
            piece_length: Some(PIECE),
        },
        &spawner,
    )
    .await
    .unwrap()
    .as_bytes()
    .unwrap()
    .to_vec();
    let seeder = session(dir.path().join("s1")).await;
    let hash = seeder
        .add(&torrent, &root, None, Vec::new(), false)
        .await
        .unwrap();
    wait(&seeder, &hash, "the seeder's check", |s| {
        s.phase == Phase::Finished
    })
    .await;
    let seeder_at = seeder.listen_addr().expect("the seeder listens");
    Pack {
        _dir: dir,
        root,
        torrent,
        seeder,
        seeder_at,
    }
}

/// Waits (60 s at most) until `hash`'s stats are as `done` says: its last stats.
async fn wait(t: &Torrents, hash: &str, what: &str, done: impl Fn(&Stats) -> bool) -> Stats {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let s = t.stats(hash).unwrap();
        if done(&s) {
            return s;
        }
        assert!(Instant::now() < until, "{what}: {s:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn index(meta: &Meta, name: &str) -> usize {
    meta.files
        .iter()
        .position(|f| f.path == Path::new(name))
        .unwrap_or_else(|| panic!("{name} in {:?}", meta.files))
}

fn size(name: &str) -> u64 {
    FILES.iter().find(|f| f.0 == name).unwrap().1 as u64
}

/// Whether `name` is in `out` with the seed's bytes.
fn whole(out: &Path, pack: &Pack, name: &str) -> bool {
    std::fs::read(out.join(name))
        .is_ok_and(|got| got == std::fs::read(pack.root.join(name)).unwrap())
}

fn set(v: &[usize]) -> HashSet<usize> {
    v.iter().copied().collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_ticked_files_reach_the_folder() {
    let pack = pack().await;
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("s2");
    let leecher = session(state.clone()).await;
    let meta = leecher
        .metadata(
            &Source::File(pack.torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    let [e1, e2, e3, sample, nfo] = [
        "Season 1/Show.S01E01.mkv",
        "Season 1/Show.S01E02.mkv",
        "Season 1/Show.S01E03.mkv",
        "Sample/show.sample.mkv",
        "Show.nfo",
    ];
    let ix = |n: &str| index(&meta, n);
    let hash = leecher
        .add(
            &pack.torrent,
            &out,
            Some(vec![ix(e2)]),
            vec![pack.seeder_at],
            false,
        )
        .await
        .unwrap();

    // Episode 2 alone: whole, and nothing else in the folder, nor the sample's folder.
    let s = wait(&leecher, &hash, "episode 2", |s| s.phase == Phase::Finished).await;
    assert!(whole(&out, &pack, e2));
    for n in [e1, e3, sample, nfo] {
        assert!(!out.join(n).exists(), "{n} isn't in the folder");
    }
    assert!(
        !out.join("Sample").exists(),
        "nor a folder only unticked files are in"
    );
    assert_eq!(
        (s.done, s.total),
        (size(e2), size(e2)),
        "the ticked file's bytes, to the byte"
    );
    assert_eq!(s.file_done[ix(e2)], size(e2));
    // The parts of episodes 1 and 3 its pieces carry are kept aside, in the session's data.
    let parts = state.join("parts").join(&hash);
    assert!(
        std::fs::read_dir(&parts).unwrap().count() >= 2,
        "{parts:?} holds what the shared pieces brought"
    );

    // Episode 3 ticked later: its file comes with what was kept of it, then the rest.
    leecher
        .choose(&hash, &set(&[ix(e2), ix(e3)]))
        .await
        .unwrap();
    let s = wait(&leecher, &hash, "episode 3", |s| s.phase == Phase::Finished).await;
    assert!(whole(&out, &pack, e3), "the kept part went into it");
    assert_eq!(s.total, size(e2) + size(e3));
    assert_eq!(s.done, s.total);

    // Recheck: every piece read again, the kept parts too; the choice stays.
    leecher.readd(&hash, &pack.torrent, true).await.unwrap();
    let s = wait(&leecher, &hash, "the recheck", |s| {
        s.phase != Phase::Checking && s.done == s.total
    })
    .await;
    assert_eq!(s.total, size(e2) + size(e3));
    // In order (the torrent's order of files is the platform's listing of its folder: macOS
    // lists episode 3 before episode 2).
    let mut both = vec![ix(e2), ix(e3)];
    both.sort_unstable();
    let (_, chosen, _) = leecher.files(&hash).unwrap();
    assert_eq!(chosen, Some(both.clone()));
    // Add trackers (added again, its pieces kept): the same.
    leecher.readd(&hash, &pack.torrent, false).await.unwrap();
    let (_, chosen, _) = leecher.files(&hash).unwrap();
    assert_eq!(chosen, Some(both));
    for n in [e1, sample, nfo] {
        assert!(!out.join(n).exists(), "{n} still isn't in the folder");
    }

    // Episode 3 unticked once downloaded: its file stays (its own pieces are there).
    leecher.choose(&hash, &set(&[ix(e2)])).await.unwrap();
    let s = wait(&leecher, &hash, "unticked", |s| s.total == size(e2)).await;
    assert_eq!(s.done, size(e2));
    assert!(whole(&out, &pack, e3), "what was downloaded stays");

    // DDM again: the choice survives, nothing more is fetched.
    leecher.stop().await;
    let leecher = session(state.clone()).await;
    assert!(leecher.has(&hash));
    let s = wait(&leecher, &hash, "restored", |s| s.phase != Phase::Checking).await;
    let (_, chosen, _) = leecher.files(&hash).unwrap();
    assert_eq!(chosen, Some(vec![ix(e2)]), "the choice is kept");
    assert_eq!((s.done, s.total), (size(e2), size(e2)));
    assert!(!out.join(e1).exists() && !out.join(nfo).exists());

    // Removed with its files: what was kept aside goes too.
    leecher.remove(&hash).await.unwrap();
    let left = mdm_torrent::delete_files(&state, &pack.torrent, &out, Some(&[ix(e2)])).unwrap();
    assert!(left.is_empty(), "{left:?}");
    mdm_torrent::discard_parts(&state, &hash);
    assert!(!parts.exists(), "the kept parts are gone with it");
    assert!(
        !out.exists(),
        "episode 3, unticked once it was there, went too"
    );
    leecher.stop().await;
    pack.seeder.stop().await;
}

/// Every file ticked, then most unticked before anything came (the Files tab of a paused
/// torrent, while it still checks): none of theirs is in the folder, and only the one still
/// ticked downloads.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_unticked_before_anything_came_leave_the_folder() {
    let pack = pack().await;
    let tmp = tempfile::tempdir().unwrap();
    let leecher = session(tmp.path().join("s2")).await;
    let meta = leecher
        .metadata(
            &Source::File(pack.torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    let hash = leecher
        .add(&pack.torrent, &out, None, vec![pack.seeder_at], true)
        .await
        .unwrap();
    // At once, while it may still check its files: the change waits for the check.
    let e2 = index(&meta, "Season 1/Show.S01E02.mkv");
    leecher.choose(&hash, &set(&[e2])).await.unwrap();
    let s = wait(&leecher, &hash, "chosen", |s| s.phase == Phase::Paused).await;
    assert_eq!((s.done, s.total), (0, size("Season 1/Show.S01E02.mkv")));
    for (name, _) in FILES.iter().filter(|f| f.0 != "Season 1/Show.S01E02.mkv") {
        assert!(!out.join(name).exists(), "{name} left the folder");
    }
    assert!(!out.join("Sample").exists());
    assert!(
        !out.join("Season 1/Show.S01E02.mkv").exists(),
        "the ticked one is made when something of it comes"
    );

    leecher.resume(&hash).await.unwrap();
    wait(&leecher, &hash, "episode 2", |s| s.phase == Phase::Finished).await;
    assert!(whole(&out, &pack, "Season 1/Show.S01E02.mkv"));
    for (name, _) in FILES.iter().filter(|f| f.0 != "Season 1/Show.S01E02.mkv") {
        assert!(!out.join(name).exists(), "{name} never came back");
    }
    leecher.stop().await;
    pack.seeder.stop().await;
}

/// A torrent DDM 2.0 started: librqbit made every file, the unticked ones empty. Opened again,
/// the empty unticked files leave the folder (and a folder only they were in); one of the
/// person's with something in it stays as it was, even sharing a piece with the ticked file
/// (it is episode 2's neighbour in the torrent, whose order of files is the platform's listing
/// of its folder: on Linux the release notes followed episode 2, and got its piece's bytes).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_unticked_files_left_by_an_older_version_go() {
    let pack = pack().await;
    let tmp = tempfile::tempdir().unwrap();
    let leecher = session(tmp.path().join("s2")).await;
    let meta = leecher
        .metadata(
            &Source::File(pack.torrent.clone()),
            Duration::from_secs(10),
            None,
        )
        .await
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("got"));
    let e2 = index(&meta, "Season 1/Show.S01E02.mkv");
    // Sizes straddle the pieces: the file after episode 2 (before it, when it is last) starts in
    // its last piece.
    let mine = if e2 + 1 < meta.files.len() {
        e2 + 1
    } else {
        e2 - 1
    };
    for (i, f) in meta.files.iter().enumerate().filter(|(i, _)| *i != e2) {
        let p = out.join(&f.path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let had: &[u8] = if i == mine { b"mine" } else { b"" };
        std::fs::write(&p, had).unwrap();
    }
    let hash = leecher
        .add(
            &pack.torrent,
            &out,
            Some(vec![e2]),
            vec![pack.seeder_at],
            false,
        )
        .await
        .unwrap();
    wait(&leecher, &hash, "episode 2", |s| s.phase == Phase::Finished).await;
    let mine = &meta.files[mine].path;
    for (_, f) in meta.files.iter().enumerate().filter(|(i, _)| *i != e2) {
        if f.path != *mine {
            assert!(
                !out.join(&f.path).exists(),
                "{} (empty) went",
                f.path.display()
            );
        }
    }
    if !mine.starts_with("Sample") {
        assert!(!out.join("Sample").exists(), "its folder went with it");
    }
    assert_eq!(
        std::fs::read(out.join(mine)).unwrap(),
        b"mine",
        "{} isn't written",
        mine.display()
    );
    assert!(whole(&out, &pack, "Season 1/Show.S01E02.mkv"));
    leecher.stop().await;
    pack.seeder.stop().await;
}
