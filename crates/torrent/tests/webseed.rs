//! Web seeds (BEP 19) end to end: torrents whose `url-list` is the lab server download with no
//! peer at all, from the web seed alone, which DDM serves to librqbit as a peer of its own
//! (`mdm_torrent::webseed`); librqbit checks every piece. A web seed's damaged copy never
//! finishes the torrent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mdm_labserver::{Config as Lab, LabServer, content};
use mdm_torrent::{Config, Phase, Torrents, librqbit};

/// File `seed`'s first `len` bytes (the lab's generator).
fn data(seed: u64, len: usize) -> Vec<u8> {
    let mut v = vec![0; len];
    content::fill(seed, 0, &mut v);
    v
}

/// A torrent of `path` (a file or a folder), made by librqbit.
async fn make_torrent(path: &Path, name: &str, piece_length: u32) -> Vec<u8> {
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
    let made = librqbit::create_torrent(
        path,
        librqbit::CreateTorrentOptions {
            name: Some(name),
            trackers: Vec::new(),
            piece_length: Some(piece_length),
        },
        &spawner,
    )
    .await
    .unwrap();
    made.as_bytes().unwrap().to_vec()
}

/// A multi-file torrent named `name` of `files` (path, bytes) in this order. librqbit's own
/// (`make_torrent`) lists a folder's files in the order the file system gives them:
/// alphabetical on Windows, not on Linux or macOS, where a file meant to be last came first or
/// in the middle.
fn torrent_in_order(name: &str, files: &[(&str, &[u8])], piece_length: usize) -> Vec<u8> {
    use sha1::Digest;
    fn string(out: &mut Vec<u8>, s: &[u8]) {
        out.extend_from_slice(format!("{}:", s.len()).as_bytes());
        out.extend_from_slice(s);
    }
    let mut info = b"d5:filesl".to_vec();
    let mut all = Vec::new();
    for (path, bytes) in files {
        info.extend_from_slice(format!("d6:lengthi{}e4:pathl", bytes.len()).as_bytes());
        string(&mut info, path.as_bytes());
        info.extend_from_slice(b"ee");
        all.extend_from_slice(bytes);
    }
    info.push(b'e');
    // A dictionary's keys in order: files, name, piece length, pieces.
    string(&mut info, b"name");
    string(&mut info, name.as_bytes());
    string(&mut info, b"piece length");
    info.extend_from_slice(format!("i{piece_length}e").as_bytes());
    let hashes: Vec<u8> = all
        .chunks(piece_length)
        .flat_map(|piece| sha1::Sha1::digest(piece).to_vec())
        .collect();
    string(&mut info, b"pieces");
    string(&mut info, &hashes);
    info.push(b'e');
    let mut torrent = b"d4:info".to_vec();
    torrent.extend_from_slice(&info);
    torrent.push(b'e');
    torrent
}

/// A session of its own: no DHT, no trackers, everything on this computer (web seeds there
/// too, which a real session never asks).
async fn session(state: PathBuf) -> Torrents {
    Torrents::start(Config {
        dht: false,
        offline: true,
        ..Config::new(state)
    })
    .await
    .unwrap()
}

/// Waits until torrent `hash` is finished, or `wait` has passed: its last stats.
async fn wait_finished(t: &Torrents, hash: &str, wait: Duration) -> mdm_torrent::Stats {
    let until = Instant::now() + wait;
    loop {
        let s = t.stats(hash).unwrap();
        if s.phase == Phase::Finished || Instant::now() > until {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A multi-file torrent (its files under the web seed's address, in a folder of the torrent's
/// name, BEP 19) and a single-file one (the web seed's address is the file's): both download
/// whole from the web seed, with no peer, byte for byte.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn torrents_download_from_their_web_seed_alone() {
    let files = tempfile::tempdir().unwrap();
    let set = files.path().join("set");
    std::fs::create_dir_all(set.join("docs")).unwrap();
    let (a, b) = (data(7, 700_001), data(8, 123_457));
    std::fs::write(set.join("a.bin"), &a).unwrap();
    std::fs::write(set.join("docs").join("b.bin"), &b).unwrap();
    let one = data(9, 333_333);
    std::fs::write(files.path().join("one.iso"), &one).unwrap();
    let lab = LabServer::start(Lab {
        files: Some(files.path().to_owned()),
        ..Lab::default()
    })
    .await
    .unwrap();

    let multi = make_torrent(&set, "set", 32 * 1024).await;
    let multi = mdm_torrent::webseed::with_web_seeds(&multi, &[lab.url("/files/")]).unwrap();
    assert_eq!(mdm_torrent::webseed::listed(&multi), [lab.url("/files/")]);
    let single = make_torrent(&files.path().join("one.iso"), "one.iso", 16 * 1024).await;
    let single =
        mdm_torrent::webseed::with_web_seeds(&single, &[lab.url("/files/one.iso")]).unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let out = tmp.path().join("out");
    let multi_hash = t.add(&multi, &out, None, Vec::new(), false).await.unwrap();
    let single_hash = t
        .add(&single, &out.join("single"), None, Vec::new(), false)
        .await
        .unwrap();
    for hash in [&multi_hash, &single_hash] {
        let s = wait_finished(&t, hash, Duration::from_secs(90)).await;
        assert_eq!(s.phase, Phase::Finished, "{s:?}");
    }
    assert!(std::fs::read(out.join("a.bin")).unwrap() == a);
    assert!(std::fs::read(out.join("docs").join("b.bin")).unwrap() == b);
    assert!(std::fs::read(out.join("single").join("one.iso")).unwrap() == one);
    // The web seed was asked in ranges, at the addresses BEP 19 makes.
    let log = lab.log();
    for path in [
        "/files/set/a.bin",
        "/files/set/docs/b.bin",
        "/files/one.iso",
    ] {
        assert!(
            log.iter()
                .any(|e| e.path == path && e.status == 206 && e.range.is_some()),
            "{path} asked in ranges"
        );
    }
    t.stop().await;
}

/// A real torrent with web seeds on the internet: a small public-domain book at the Internet
/// Archive, whose torrents list `https://archive.org/download/` and its storage servers in
/// `url-list`. No trackers, no DHT (the session's offline mode, listening on this computer
/// only): its web seeds are its only source. Needs the internet: `cargo test -p mdm-torrent
/// --test webseed -- --ignored`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "downloads from archive.org"]
async fn a_public_torrent_downloads_from_its_web_seeds() {
    const TORRENT: &str = "https://archive.org/download/pierreandhispeop06178gut/pierreandhispeop06178gut_archive.torrent";
    let bytes = reqwest::get(TORRENT)
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap()
        .to_vec();
    let seeds = mdm_torrent::webseed::listed(&bytes);
    assert!(
        seeds.iter().any(|s| s.starts_with("https://archive.org/")),
        "{seeds:?}"
    );
    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let out = tmp.path().join("out");
    let hash = t.add(&bytes, &out, None, Vec::new(), false).await.unwrap();
    let s = wait_finished(&t, &hash, Duration::from_secs(180)).await;
    assert_eq!(s.phase, Phase::Finished, "{s:?}");
    assert!(s.done > 0 && s.done == s.total, "{s:?}");
    t.stop().await;
}

/// A web seed whose copy has one damaged byte: librqbit's check refuses that piece every time,
/// so the torrent never finishes from it (the other pieces do come).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_web_seed_never_finishes_a_torrent() {
    let files = tempfile::tempdir().unwrap();
    let good = data(11, 200_000);
    let src = files.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("d.bin"), &good).unwrap();
    let torrent = make_torrent(&src.join("d.bin"), "d.bin", 16 * 1024).await;
    let mut bad = good.clone();
    bad[100_000] ^= 0xff;
    std::fs::write(files.path().join("d.bin"), &bad).unwrap();
    let lab = LabServer::start(Lab {
        files: Some(files.path().to_owned()),
        ..Lab::default()
    })
    .await
    .unwrap();
    let torrent =
        mdm_torrent::webseed::with_web_seeds(&torrent, &[lab.url("/files/d.bin")]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let hash = t
        .add(&torrent, &tmp.path().join("out"), None, Vec::new(), false)
        .await
        .unwrap();
    // Every piece but the damaged one (piece 6 of 16 KiB pieces) comes and checks out: waited
    // for as they arrive (a slow runner took over 20 s for the last good one), up to a minute.
    let damaged = [100_000 / 16_384];
    let until = Instant::now() + Duration::from_secs(60);
    let pieces = loop {
        let pieces = t.pieces(&hash);
        let missing: Vec<usize> = (0..pieces.len()).filter(|i| !pieces[*i]).collect();
        // (No pieces yet: the torrent is still starting.)
        if (pieces.len() == 13 && missing == damaged) || Instant::now() > until {
            break pieces;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(pieces.len(), 13);
    let missing: Vec<usize> = (0..pieces.len()).filter(|i| !pieces[*i]).collect();
    assert_eq!(missing, damaged, "{pieces:?}");
    // And the damaged one never finishes the torrent, however long it runs.
    let s = wait_finished(&t, &hash, Duration::from_secs(3)).await;
    assert_ne!(s.phase, Phase::Finished, "{s:?}");
    // DDM saw the piece differ and stopped offering it: the web seed was asked for it once,
    // not again and again (each time failing librqbit's check and ending the connection).
    let at = format!("bytes={}-", damaged[0] * 16_384);
    let asked = lab
        .log()
        .iter()
        .filter(|e| e.range.as_deref().is_some_and(|r| r.starts_with(&at)))
        .count();
    assert_eq!(asked, 1, "the damaged piece was asked {asked} times");
    t.stop().await;
}

/// A web seed whose answers are cut short (archive.org's drop long ones under load: "early
/// eof"): each piece goes on from the byte it got to, so the torrent finishes from it at its
/// pace, instead of each cut failing a piece and leaving the seed alone for 15 s and more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_web_seed_that_cuts_its_answers_short_still_finishes() {
    let files = tempfile::tempdir().unwrap();
    let len = 2_000_000;
    let good = data(21, len);
    std::fs::write(files.path().join("c.bin"), &good).unwrap();
    let torrent = make_torrent(&files.path().join("c.bin"), "c.bin", 256 * 1024).await;
    let lab = LabServer::start(Lab::default()).await.unwrap();
    // The same bytes from the lab's generator, every second answer cut after 100 KB.
    let seed = lab.url(&format!(
        "/gen/{len}/c.bin?seed=21&drop_after=100000&drop_every=2"
    ));
    let torrent = mdm_torrent::webseed::with_web_seeds(&torrent, &[seed]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let out = tmp.path().join("out");
    let started = Instant::now();
    let hash = t
        .add(&torrent, &out, None, Vec::new(), false)
        .await
        .unwrap();
    let s = wait_finished(&t, &hash, Duration::from_secs(60)).await;
    assert_eq!(s.phase, Phase::Finished, "{s:?}");
    assert!(std::fs::read(out.join("c.bin")).unwrap() == good);
    let log = lab.log();
    let cut = log.iter().filter(|e| e.outcome == "dropped").count();
    assert!(cut > 0, "the seed cut answers: {log:?}");
    // Under the first back-off a failed piece would have cost.
    assert!(
        started.elapsed() < Duration::from_secs(14),
        "{:?} with {cut} answers cut",
        started.elapsed()
    );
    t.stop().await;
}

/// Streams opened while the torrent downloads (a player seeking, subtitles, two players) never
/// stop its pieces from being written: each holds one of the session's blocking permits for as
/// long as it lives, and every write takes one too. With librqbit's eight, twelve streams held
/// them all and the torrent never finished; the session has [`mdm_torrent::BLOCKING_PERMITS`].
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streams_held_open_never_stop_the_pieces_coming() {
    let files = tempfile::tempdir().unwrap();
    let len = 1_500_000;
    let good = data(31, len);
    std::fs::write(files.path().join("s.bin"), &good).unwrap();
    let torrent = make_torrent(&files.path().join("s.bin"), "s.bin", 64 * 1024).await;
    let lab = LabServer::start(Lab {
        files: Some(files.path().to_owned()),
        ..Lab::default()
    })
    .await
    .unwrap();
    let torrent =
        mdm_torrent::webseed::with_web_seeds(&torrent, &[lab.url("/files/s.bin")]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let out = tmp.path().join("out");
    let hash = t
        .add(&torrent, &out, None, Vec::new(), false)
        .await
        .unwrap();
    // Twelve streams held open from the start, as the player keeps at most.
    let held = mdm_torrent::BLOCKING_PERMITS / 2;
    let mut streams = Vec::new();
    for _ in 0..held {
        let stream = tokio::time::timeout(Duration::from_secs(20), t.stream(&hash, 0))
            .await
            .expect("a stream opens while others are held")
            .unwrap();
        streams.push(stream);
    }
    let s = wait_finished(&t, &hash, Duration::from_secs(60)).await;
    assert_eq!(s.phase, Phase::Finished, "{s:?}");
    assert!(std::fs::read(out.join("s.bin")).unwrap() == good);
    drop(streams);
    t.stop().await;
}

/// Only the files ticked are fetched from a web seed: the bytes the server sent are the ticked
/// file's and, at most, the pieces it shares with its neighbours (no bandwidth on the others).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_web_seed_is_asked_for_the_ticked_files_only() {
    const PIECE: u32 = 32 * 1024;
    let files = tempfile::tempdir().unwrap();
    let set = files.path().join("pack");
    std::fs::create_dir_all(&set).unwrap();
    let sizes = [300_000usize, 250_001, 400_000, 123_457];
    for (k, len) in sizes.iter().enumerate() {
        std::fs::write(set.join(format!("e{k}.bin")), data(20 + k as u64, *len)).unwrap();
    }
    let lab = LabServer::start(Lab {
        files: Some(files.path().to_owned()),
        ..Lab::default()
    })
    .await
    .unwrap();
    let torrent = make_torrent(&set, "pack", PIECE).await;
    let torrent = mdm_torrent::webseed::with_web_seeds(&torrent, &[lab.url("/files/")]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let t = session(tmp.path().join("state")).await;
    let meta = t
        .metadata(
            &mdm_torrent::Source::File(torrent.clone()),
            Duration::from_secs(5),
            None,
        )
        .await
        .unwrap();
    let e1 = meta
        .files
        .iter()
        .position(|f| f.path.ends_with("e1.bin"))
        .unwrap();
    let out = meta.folder_in(&tmp.path().join("out"));
    let hash = t
        .add(&torrent, &out, Some(vec![e1]), Vec::new(), false)
        .await
        .unwrap();
    let s = wait_finished(&t, &hash, Duration::from_secs(60)).await;
    assert_eq!(s.phase, Phase::Finished, "{s:?}");
    assert_eq!((s.done, s.total), (sizes[1] as u64, sizes[1] as u64));
    assert!(std::fs::read(out.join("e1.bin")).unwrap() == data(21, sizes[1]));
    for k in [0, 2, 3] {
        assert!(
            !out.join(format!("e{k}.bin")).exists(),
            "e{k}.bin isn't there"
        );
    }
    // What the server sent: the ticked file and the parts of the two pieces it shares.
    let sent: u64 = lab
        .log()
        .iter()
        .filter(|e| e.path.starts_with("/files/pack/"))
        .filter_map(|e| e.range.as_deref())
        .filter_map(|r| {
            let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
            Some(b.parse::<u64>().ok()? + 1 - a.parse::<u64>().ok()?)
        })
        .sum();
    let most = sizes[1] as u64 + 2 * u64::from(PIECE);
    assert!(
        sent >= sizes[1] as u64 && sent <= most,
        "{sent} bytes asked of the web seed (the ticked file is {}, with its shared pieces at most {most})",
        sizes[1]
    );
    t.stop().await;
}

/// How long a torrent takes from its web seed alone over a slow link (every request waits
/// `latency_ms` before it is answered, as far servers do), for a few piece sizes: the numbers
/// the web seed's settings are tuned with. Prints, checks nothing: `cargo test -p mdm-torrent
/// --test webseed web_seed_speed -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measure, not a check"]
async fn web_seed_speed() {
    let lab = LabServer::start(Lab::default()).await.unwrap();
    for (size, piece, latency) in [
        (24usize << 20, 256u32 << 10, 100u64),
        (24 << 20, 1 << 20, 100),
        (8 << 20, 64 << 10, 100),
        (24 << 20, 256 << 10, 300),
    ] {
        let files = tempfile::tempdir().unwrap();
        let seed = 77u64;
        std::fs::write(files.path().join("f.bin"), data(seed, size)).unwrap();
        let torrent = make_torrent(&files.path().join("f.bin"), "f.bin", piece).await;
        let url = lab.url(&format!(
            "/gen/{size}/f.bin?seed={seed}&latency_ms={latency}"
        ));
        let torrent = mdm_torrent::webseed::with_web_seeds(&torrent, &[url]).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let t = session(tmp.path().join("state")).await;
        let t0 = Instant::now();
        let hash = t
            .add(&torrent, &tmp.path().join("out"), None, Vec::new(), false)
            .await
            .unwrap();
        let mut first = None;
        let until = Instant::now() + Duration::from_secs(300);
        let s = loop {
            let s = t.stats(&hash).unwrap();
            if first.is_none() && s.phase != Phase::Checking && s.done > 0 {
                first = Some(t0.elapsed());
            }
            if s.phase == Phase::Finished || Instant::now() > until {
                break s;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let secs = t0.elapsed().as_secs_f64();
        assert_eq!(s.phase, Phase::Finished, "{s:?}");
        assert!(std::fs::read(tmp.path().join("out").join("f.bin")).unwrap() == data(seed, size));
        println!(
            "web seed: {} MiB, {} KiB pieces, {latency} ms a request: first bytes after {:.1} s, \
             all in {secs:.1} s ({:.1} MB/s)",
            size >> 20,
            piece >> 10,
            first.unwrap_or_default().as_secs_f64(),
            size as f64 / secs / 1e6
        );
        t.stop().await;
    }
}

/// An Internet Archive item looked up by magnet links (the Archive here the lab server). One
/// that names the Archive's tracker, with no peer at all: its file list comes from the item's
/// own .torrent at once, with its web seeds and trackers. A bare one (hash and name only) that a
/// peer answers: the metadata names no web seed and no tracker, and the torrent found no one to
/// download from; DDM knows the item by its `<id>_meta.xml` and gives it the Archive's web seed
/// and trackers, asking nothing. With the peer gone, the files download from the Archive's web
/// seed alone, at BEP 19's addresses (spaces and accents in the names). The item's metadata file
/// changed on the Archive since its torrent was made: its piece is asked for once, never
/// offered, and the rest finish.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bare_magnet_of_an_archive_item_downloads_from_the_archive() {
    const ID: &str = "ddm_test_item";
    const PIECE: usize = 32 * 1024;
    let tmp = tempfile::tempdir().unwrap();
    // The item as its torrent was made: each file a whole number of pieces (the Archive pads
    // its files to a piece's end), the metadata file last, so its piece (the last) is its own on
    // every system (a folder's order put it in a piece of a book's on Linux and macOS).
    let src = tmp.path().join("made").join(ID);
    std::fs::create_dir_all(&src).unwrap();
    let book = data(41, 3 * PIECE);
    let other = data(42, 2 * PIECE);
    let meta_xml: &[u8] = b"<metadata><identifier>ddm_test_item</identifier></metadata>";
    let meta_name = format!("{ID}_meta.xml");
    std::fs::write(src.join("A book - vol 1.pdf"), &book).unwrap();
    std::fs::write(src.join("Café notes.epub"), &other).unwrap();
    std::fs::write(src.join(&meta_name), meta_xml).unwrap();
    let torrent = torrent_in_order(
        ID,
        &[
            ("A book - vol 1.pdf", &book),
            ("Café notes.epub", &other),
            (&meta_name, meta_xml),
        ],
        PIECE,
    );
    let hash = librqbit::torrent_from_bytes(&torrent)
        .unwrap()
        .info_hash
        .as_string();

    // The Archive: the item's files under download/<id>/ (its metadata since changed), and its
    // own .torrent there, naming its web seed and a tracker.
    let archive = tempfile::tempdir().unwrap();
    let item = archive.path().join("download").join(ID);
    std::fs::create_dir_all(&item).unwrap();
    std::fs::write(item.join("A book - vol 1.pdf"), &book).unwrap();
    std::fs::write(item.join("Café notes.epub"), &other).unwrap();
    std::fs::write(
        item.join(format!("{ID}_meta.xml")),
        b"<metadata><identifier>ddm_test_item</identifier><updated/></metadata>",
    )
    .unwrap();
    let lab = LabServer::start(Lab {
        files: Some(archive.path().to_owned()),
        ..Lab::default()
    })
    .await
    .unwrap();
    let base = url::Url::parse(&lab.url("/files/")).unwrap();
    let own_tracker = "http://bt9.example:6969/announce".to_owned();
    let own = mdm_torrent::webseed::with_web_seeds(&torrent, &[lab.url("/files/download/")])
        .and_then(|t| mdm_torrent::trackers::add(&t, std::slice::from_ref(&own_tracker)))
        .unwrap();
    std::fs::write(item.join(format!("{ID}_archive.torrent")), &own).unwrap();
    let own_path = format!("/files/download/{ID}/{ID}_archive.torrent");
    let asked = |path: &str| lab.log().iter().filter(|e| e.path == path).count();

    let t = Torrents::start(Config {
        dht: false,
        offline: true,
        archive: Some(base),
        ..Config::new(tmp.path().join("state"))
    })
    .await
    .unwrap();
    let same = |meta: &mdm_torrent::Meta| {
        assert_eq!(
            mdm_torrent::archive::identifier(&meta.torrent).as_deref(),
            Some(ID)
        );
        assert_eq!(
            librqbit::torrent_from_bytes(&meta.torrent)
                .unwrap()
                .info_hash
                .as_string(),
            hash,
            "the same torrent"
        );
        assert_eq!(
            mdm_torrent::webseed::listed(&meta.torrent),
            [lab.url("/files/download/")]
        );
        let trackers = mdm_torrent::trackers::listed(&meta.torrent);
        for known in mdm_torrent::archive::TRACKERS {
            assert!(trackers.iter().any(|t| t == known), "{trackers:?}");
        }
        trackers
    };

    // A link naming the Archive's tracker (the test's Archive is on 127.0.0.1), no peer at all:
    // the item's own torrent gives the file list at once.
    let t0 = Instant::now();
    let named = t
        .metadata(
            &mdm_torrent::Source::Magnet(format!(
                "magnet:?xt=urn:btih:{hash}&dn={ID}&tr=http%3A%2F%2F127.0.0.1%3A6969%2Fannounce"
            )),
            Duration::from_secs(30),
            None,
        )
        .await
        .unwrap();
    let secs = t0.elapsed().as_secs_f64();
    println!("a link naming the Archive: its file list in {secs:.2} s");
    assert!(
        secs < 5.0,
        "at once, not after the peers' rounds: {secs:.1} s"
    );
    assert!(
        same(&named).contains(&own_tracker),
        "its own torrent's tracker"
    );
    assert_eq!(asked(&own_path), 1, "its own torrent fetched once");

    // A peer that has the torrent (and its files): it sends the metadata of a bare link.
    let seeder = session(tmp.path().join("seed-state")).await;
    seeder
        .add(&torrent, &src, None, Vec::new(), false)
        .await
        .unwrap();
    wait_finished(&seeder, &hash, Duration::from_secs(20)).await;
    let peer = seeder.listen_addr().expect("the seeder listens");
    let t0 = Instant::now();
    let magnet = format!("magnet:?xt=urn:btih:{hash}&dn={ID}&x.pe={peer}");
    let meta = t
        .metadata(
            &mdm_torrent::Source::Magnet(magnet),
            Duration::from_secs(30),
            None,
        )
        .await
        .unwrap();
    let trackers = same(&meta);
    // The peer answered before the Archive is asked for a bare link: nothing asked of it.
    if t0.elapsed() < mdm_torrent::archive::BARE_WAIT {
        assert!(!trackers.contains(&own_tracker), "{trackers:?}");
        assert_eq!(asked(&own_path), 1, "nothing more asked of the Archive");
    }
    // The peer leaves: the Archive's web seed is all there is.
    seeder.stop().await;

    let out = meta.folder_in(&tmp.path().join("out"));
    let added = t
        .add(&meta.torrent, &out, None, Vec::new(), false)
        .await
        .unwrap();
    // Every piece but the metadata file's (the last) comes and checks out.
    let until = Instant::now() + Duration::from_secs(60);
    let missing = loop {
        let pieces = t.pieces(&added);
        let missing: Vec<usize> = (0..pieces.len()).filter(|i| !pieces[*i]).collect();
        if (pieces.len() == 6 && missing == [5]) || Instant::now() > until {
            break missing;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(missing, [5]);
    assert!(std::fs::read(out.join("A book - vol 1.pdf")).unwrap() == book);
    assert!(std::fs::read(out.join("Café notes.epub")).unwrap() == other);
    assert!(asked(&format!("/files/download/{ID}/A book - vol 1.pdf")) >= 1);
    assert!(asked(&format!("/files/download/{ID}/Café notes.epub")) >= 1);
    // The changed file: asked for once, then no longer offered (no loop).
    tokio::time::sleep(Duration::from_secs(2)).await;
    let changed = lab
        .log()
        .iter()
        .filter(|e| e.path == format!("/files/download/{ID}/{ID}_meta.xml"))
        .count();
    assert_eq!(changed, 1, "the changed file was asked {changed} times");
    t.stop().await;
}
