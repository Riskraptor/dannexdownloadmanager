//! The index: torrents in, searches out, ranked and filtered; checked metadata replacing
//! unchecked; the size kept down. Legal content only.

use super::*;
use crate::info::File;

fn torrent(name: &str, files: &[(&str, u64)]) -> Torrent {
    Torrent {
        name: name.into(),
        size: files.iter().map(|f| f.1).sum(),
        files: files
            .iter()
            .map(|(p, s)| File {
                path: (*p).into(),
                size: *s,
            })
            .collect(),
        file_count: files.len() as u64,
    }
}

fn id(n: u8) -> Id {
    Id([n; 20])
}

fn library() -> Index {
    let ix = Index::in_memory().unwrap();
    let films = [
        (
            1,
            "Big Buck Bunny",
            &[("big_buck_bunny_1080p.mp4", 700 << 20)][..],
        ),
        (
            2,
            "Sintel",
            &[("Sintel.mp4", 130 << 20), ("Sintel.en.srt", 2 << 10)][..],
        ),
        (
            3,
            "Tears of Steel 4K",
            &[("tears_of_steel_2160p.mov", 6 << 30)][..],
        ),
        (
            4,
            "Cosmos Laundromat",
            &[("cosmos_laundromat.mkv", 900 << 20)][..],
        ),
        (
            5,
            "Night of the Living Dead (1968)",
            &[("Night.of.the.Living.Dead.1968.avi", 700 << 20)][..],
        ),
        (
            6,
            "ubuntu-24.04.1-desktop-amd64.iso",
            &[("ubuntu-24.04.1-desktop-amd64.iso", 6 << 30)][..],
        ),
        (
            7,
            "Open Movies Collection",
            &[
                ("Elephants Dream/ed_1024.ogv", 400 << 20),
                ("Big Buck Bunny/bbb_sunflower.mp4", 300 << 20),
            ][..],
        ),
        (
            8,
            "Musopen - Beethoven Symphonies",
            &[
                ("01 Symphony 1.flac", 50 << 20),
                ("02 Symphony 2.flac", 60 << 20),
            ][..],
        ),
    ];
    for (n, name, files) in films {
        ix.add(&id(n), &torrent(name, files), true, 1_000 + n as i64, None)
            .unwrap();
    }
    ix
}

fn names(r: &Results) -> Vec<&str> {
    r.hits.iter().map(|h| h.name.as_str()).collect()
}

#[test]
fn every_word_must_match_a_name_or_a_file() {
    let ix = library();
    let r = ix
        .search("buck bunny", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(
        names(&r),
        ["Big Buck Bunny", "Open Movies Collection"],
        "the name first"
    );
    let r = ix
        .search("elephants", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(
        names(&r),
        ["Open Movies Collection"],
        "found by a file's folder"
    );
    let r = ix
        .search("sintel srt", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(names(&r), ["Sintel"]);
    assert!(
        ix.search(
            "sintel dragon",
            &Filters::default(),
            Order::Relevance,
            false
        )
        .unwrap()
        .hits
        .is_empty()
    );
}

#[test]
fn the_last_word_matches_as_it_is_typed() {
    let ix = library();
    for typed in ["cosm", "Cosmos laund", "night living de"] {
        let r = ix
            .search(typed, &Filters::default(), Order::Relevance, false)
            .unwrap();
        assert_eq!(r.hits.len(), 1, "{typed}");
    }
    // Earlier words are whole words.
    assert!(
        ix.search(
            "cosm laundromat",
            &Filters::default(),
            Order::Relevance,
            false
        )
        .unwrap()
        .hits
        .is_empty()
    );
}

/// One or two letters typed aren't looked up (every word starting so would be read): the
/// matches of the other words are checked for one, in the name or a file's name; typed alone,
/// the most seen names holding one.
#[test]
fn one_or_two_letters_typed_find_the_words_starting_so() {
    let ix = library();
    let any = Filters::default();
    let find = |typed: &str| ix.search(typed, &any, Order::Relevance, false).unwrap();
    assert_eq!(
        names(&find("night living d")),
        ["Night of the Living Dead (1968)"]
    );
    assert_eq!(
        names(&find("open bb")),
        ["Open Movies Collection"],
        "a file's"
    );
    assert!(find("night living x").hits.is_empty());
    let mut alone = names(&find("s"))
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    alone.sort();
    assert_eq!(
        alone,
        [
            "Musopen - Beethoven Symphonies",
            "Sintel",
            "Tears of Steel 4K"
        ]
    );
    assert_eq!(find("s").total, 3);
    // Case and accents set aside, as the full-text index sets them.
    ix.add(
        &id(21),
        &torrent("Évasion", &[("Évasion.mkv", 1 << 20)]),
        true,
        2_000,
        None,
    )
    .unwrap();
    for typed in ["ev", "Év", "big ÉV"] {
        let want: &[&str] = if typed.starts_with("big") {
            &[]
        } else {
            &["Évasion"]
        };
        assert_eq!(names(&find(typed)), want, "{typed}");
    }
}

/// A search never waits for another one, nor for the details: the readers held elsewhere.
#[test]
fn a_search_answers_while_other_readers_are_busy() {
    let ix = library();
    let _searching = ix.pool.hold();
    let _details = ix.pool.hold();
    let r = ix
        .search("sintel", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(names(&r), ["Sintel"]);
}

/// A next page comes from the results kept for the first: no search again, and the same answer
/// though the crawl found more since; the first page asked again is searched again.
#[test]
fn a_next_page_comes_from_the_results_kept() {
    let ix = library();
    let any = Filters::default();
    let page = |first: bool| {
        ix.search_page(first, "bunny", &any, Order::Relevance, false)
            .unwrap()
    };
    let first = page(true);
    ix.add(
        &id(30),
        &torrent("Bunny Tales", &[("tales.mkv", 1 << 20)]),
        true,
        2_000,
        None,
    )
    .unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &page(false)));
    let other = ix
        .search_page(false, "bunny", &any, Order::Name, false)
        .unwrap();
    assert_eq!(other.hits.len(), 3, "another order: searched");
    assert_eq!(page(true).hits.len(), 3);
    ix.clear().unwrap();
    assert!(page(false).hits.is_empty(), "the emptied index's");
}

#[test]
fn accents_case_and_punctuation_dont_matter() {
    let ix = library();
    ix.add(
        &id(20),
        &torrent("Café Society Ostinato", &[("a.flac", 1)]),
        true,
        5,
        None,
    )
    .unwrap();
    for typed in [
        "cafe society",
        "CAFÉ",
        "ubuntu 24.04",
        "night-of-the-living-dead",
    ] {
        assert!(
            !ix.search(typed, &Filters::default(), Order::Relevance, false)
                .unwrap()
                .hits
                .is_empty(),
            "{typed}"
        );
    }
}

#[test]
fn filters_by_kind_size_date_and_adult() {
    let ix = library();
    let f = Filters {
        kinds: vec![Kind::Audio],
        ..Filters::default()
    };
    let r = ix.search("symphony", &f, Order::Relevance, false).unwrap();
    assert_eq!(names(&r), ["Musopen - Beethoven Symphonies"]);
    let f = Filters {
        kinds: vec![Kind::Video],
        ..Filters::default()
    };
    assert!(
        ix.search("symphony", &f, Order::Relevance, false)
            .unwrap()
            .hits
            .is_empty()
    );
    let f = Filters {
        min_size: 1 << 30,
        ..Filters::default()
    };
    let r = ix.search("steel", &f, Order::Relevance, false).unwrap();
    assert_eq!(r.hits.len(), 1);
    let f = Filters {
        max_size: 1 << 30,
        ..Filters::default()
    };
    assert!(
        ix.search("steel", &f, Order::Relevance, false)
            .unwrap()
            .hits
            .is_empty()
    );
    let f = Filters {
        since: 1_006,
        ..Filters::default()
    };
    let r = ix.search("bunny", &f, Order::Relevance, false).unwrap();
    assert_eq!(
        names(&r),
        ["Open Movies Collection"],
        "added at 1007; Big Buck Bunny at 1001"
    );
    // Adult content: only with the filter off (a made-up name).
    ix.add(
        &id(30),
        &torrent("Bunny XXX", &[("x.mp4", 1)]),
        true,
        9,
        None,
    )
    .unwrap();
    let r = ix
        .search("bunny", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert!(!names(&r).contains(&"Bunny XXX"));
    let f = Filters {
        adult: true,
        ..Filters::default()
    };
    assert!(
        names(&ix.search("bunny", &f, Order::Relevance, false).unwrap()).contains(&"Bunny XXX")
    );
}

#[test]
fn popular_torrents_rank_higher_among_equal_matches() {
    let ix = Index::in_memory().unwrap();
    let t = torrent("Sintel 1080p", &[("Sintel.mkv", 1)]);
    ix.add(&id(1), &t, true, 1, None).unwrap();
    ix.add(&id(2), &t, true, 1, None).unwrap();
    for _ in 0..20 {
        ix.seen(&[id(2)], 2).unwrap();
    }
    let r = ix
        .search("sintel", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(r.hits[0].hash, id(2));
    assert_eq!(r.hits[0].times_seen, 21);
    ix.set_swarm(&id(1), 500, 20, 3).unwrap();
    let r = ix
        .search("sintel", &Filters::default(), Order::Seeds, false)
        .unwrap();
    assert_eq!(r.hits[0].hash, id(1));
    assert_eq!((r.hits[0].seeds, r.hits[0].checked), (Some(500), Some(3)));
}

#[test]
fn sorting_by_column() {
    let ix = library();
    let f = Filters::default();
    let r = ix.search("b", &f, Order::Name, false).unwrap();
    let n = names(&r);
    let mut sorted = n.clone();
    sorted.sort_by_key(|s| s.to_lowercase());
    assert_eq!(n, sorted);
    let r = ix.search("bunny", &f, Order::Size, false).unwrap();
    assert!(r.hits[0].size >= r.hits[1].size, "the biggest first");
    let r = ix.search("bunny", &f, Order::Size, true).unwrap();
    assert!(
        r.hits[0].size <= r.hits[1].size,
        "turned: the smallest first"
    );
    let r = ix.search("bunny", &f, Order::Added, false).unwrap();
    assert!(r.hits[0].added >= r.hits[1].added, "newest first");
}

#[test]
fn checked_metadata_replaces_unchecked() {
    let ix = Index::in_memory().unwrap();
    let rough = torrent("Sintel (start only)", &[("Sintel.mp4", 1)]);
    assert!(ix.add(&id(1), &rough, false, 1, None).unwrap());
    let full = torrent("Sintel", &[("Sintel.mp4", 1), ("Sintel.srt", 2)]);
    assert!(!ix.add(&id(1), &full, true, 2, None).unwrap(), "not new");
    let d = ix.details(&id(1)).unwrap();
    assert!(d.hit.verified);
    assert_eq!(d.hit.name, "Sintel");
    assert_eq!(d.files.len(), 2);
    assert!(
        ix.search("start", &Filters::default(), Order::Relevance, false)
            .unwrap()
            .hits
            .is_empty()
    );
    // An unchecked copy never replaces a checked one.
    ix.add(&id(1), &rough, false, 3, None).unwrap();
    assert_eq!(ix.details(&id(1)).unwrap().hit.name, "Sintel");
    assert!(ix.has(&id(1)) && !ix.has(&id(2)));
}

#[test]
fn unspaced_scripts_are_found_inside_names() {
    let ix = Index::in_memory().unwrap();
    ix.add(
        &id(1),
        &torrent("青空文庫 夏目漱石 全集", &[("a.epub", 1)]),
        true,
        1,
        None,
    )
    .unwrap();
    ix.add(
        &id(2),
        &torrent("東京 1964", &[("a.mkv", 1)]),
        true,
        1,
        None,
    )
    .unwrap();
    let r = ix
        .search("漱石", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(names(&r), ["青空文庫 夏目漱石 全集"]);
    let r = ix
        .search("東京 1964", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert_eq!(r.hits.len(), 1);
    let r = ix
        .search("100%_", &Filters::default(), Order::Relevance, false)
        .unwrap();
    assert!(r.hits.is_empty(), "LIKE's wildcards typed are only text");
}

#[test]
fn the_index_stays_under_its_size_dropping_the_least_recently_seen() {
    let dir = tempfile::tempdir().unwrap();
    let ix = Index::open(&dir.path().join("index.sqlite")).unwrap();
    for n in 0..2_000u32 {
        let name = format!("Public domain recording {n} of the archive's collection");
        let files: Vec<(String, u64)> = (0..10)
            .map(|f| (format!("disc {f}/track {n}-{f}.flac"), 1))
            .collect();
        let files: Vec<(&str, u64)> = files.iter().map(|(p, s)| (p.as_str(), *s)).collect();
        let mut h = [0u8; 20];
        h[..4].copy_from_slice(&n.to_be_bytes());
        ix.add(&Id(h), &torrent(&name, &files), true, n as i64, None)
            .unwrap();
    }
    let before = ix.totals();
    assert_eq!(before.torrents, 2_000);
    let cap = before.bytes / 2;
    let removed = ix.keep_under(cap).unwrap();
    let after = ix.totals();
    assert!(after.bytes <= cap, "{after:?} over {cap}");
    assert!(removed > 0 && after.torrents == 2_000 - removed);
    // The oldest seen went; the newest stayed.
    let mut newest = [0u8; 20];
    newest[..4].copy_from_slice(&1_999u32.to_be_bytes());
    assert!(ix.has(&Id(newest)));
    assert!(!ix.has(&Id([0u8; 20])));
    // And it still searches.
    assert!(
        !ix.search(
            "recording 1999",
            &Filters::default(),
            Order::Relevance,
            false
        )
        .unwrap()
        .hits
        .is_empty()
    );
}

#[test]
fn an_index_survives_being_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.sqlite");
    {
        let ix = Index::open(&path).unwrap();
        ix.add(
            &id(1),
            &torrent("Sintel", &[("Sintel.mp4", 1)]),
            true,
            1,
            None,
        )
        .unwrap();
    }
    let ix = Index::open(&path).unwrap();
    assert!(ix.has(&id(1)));
    assert_eq!(ix.totals().torrents, 1);
}

/// A search stopped for a newer one ends as stopped, never with part of its answer; a stop
/// asked while no search runs stops nothing (the next question is answered whole).
#[test]
fn a_search_stopped_for_a_newer_one_never_answers_in_part() {
    let ix = std::sync::Arc::new(Index::in_memory().unwrap());
    let mut synth = super::synth::Synth::new(3);
    let batch: Vec<_> = (0..20_000)
        .map(|n| {
            let (id, t) = synth.next_torrent();
            (id, t, 1_700_000_000 + n)
        })
        .collect();
    ix.add_batch(&batch).unwrap();
    let word = synth.word_at(0).to_owned();
    let any = || Filters::default();
    let whole = ix.search(&word, &any(), Order::Relevance, false).unwrap();
    assert!(whole.total > 0);
    // Nothing running: stops nothing.
    ix.stop_older(u64::MAX);
    let again = ix.search(&word, &any(), Order::Relevance, false).unwrap();
    assert_eq!(again, whole);
    // Stopped while it runs (or done before the stop came): never a part.
    let (ix2, w2) = (ix.clone(), word.clone());
    let t = std::thread::spawn(move || {
        ix2.search_as(1, &w2, &Filters::default(), Order::Relevance, false)
    });
    while !t.is_finished() {
        ix.stop_older(2);
        std::thread::yield_now();
    }
    match t.join().unwrap() {
        Err(IndexError::Stopped) => {}
        Ok(r) => assert_eq!(r, whole),
        Err(e) => panic!("{e}"),
    }
    // A search that can't be stopped (a phone's) isn't, and the reader answers on.
    ix.stop_older(u64::MAX);
    let phone = ix.search_as(0, &word, &any(), Order::Relevance, false);
    assert_eq!(phone.unwrap(), whole);
}
