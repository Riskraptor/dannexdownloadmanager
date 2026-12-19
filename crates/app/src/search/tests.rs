//! The Search's app side: its settings (off, their keys, their limits), why the crawl waits,
//! magnet links, the words, and the service answering searches from an index on the disk
//! without asking the network anything while the crawl is off. Legal content only.

use std::time::{Duration, Instant};

use mdm_search::{File, Filters, Id, Index, Order, Torrent};

use super::service::{Config, Service};
use super::*;

#[test]
fn it_is_off_until_turned_on_and_its_keys_are_its_own() {
    let s = SearchSettings::default();
    assert!(!s.on && !s.adult && !s.with_downloads);
    assert_eq!(s.rate(), DEFAULT_RATE_KB * 1024);
    let json = serde_json::to_value(crate::settings::Settings::default()).unwrap();
    for key in [
        "search_on",
        "search_rate_kb",
        "search_disk_mb",
        "search_with_downloads",
        "search_adult",
    ] {
        assert!(json.get(key).is_some(), "{key}");
    }
    // A DDM from before saved none: it reads as off.
    let old: crate::settings::Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.search, SearchSettings::default());
    // Limits hold whatever the file says.
    let wild = SearchSettings {
        rate_kb: 0,
        disk_mb: u64::MAX,
        ..SearchSettings::default()
    };
    assert_eq!(wild.rate(), MIN_RATE_KB * 1024);
    assert_eq!(wild.max_disk(), MAX_DISK_MB << 20);
}

#[test]
fn its_share_grows_while_the_line_is_idle_and_never_past_the_most() {
    let s = SearchSettings::default();
    let set = s.rate();
    assert!(s.grow_idle, "on at first");
    assert_eq!(s.rate_now(None), set, "a download runs");
    assert_eq!(
        s.rate_now(Some(Duration::from_secs(60))),
        set,
        "not idle long enough"
    );
    assert_eq!(s.rate_now(Some(Duration::from_secs(120))), set * 2);
    assert_eq!(s.rate_now(Some(Duration::from_secs(180))), set * 3);
    assert_eq!(
        s.rate_now(Some(Duration::from_secs(3600))),
        set * IDLE_GROWTH
    );
    let off = SearchSettings {
        grow_idle: false,
        ..SearchSettings::default()
    };
    assert_eq!(off.rate_now(Some(Duration::from_secs(3600))), set);
    let big = SearchSettings {
        rate_kb: MAX_RATE_KB,
        ..SearchSettings::default()
    };
    assert_eq!(
        big.rate_now(Some(Duration::from_secs(3600))),
        MAX_RATE_KB * 1024
    );
    // The new keys read from a file without them as their defaults; an indexer's key is sealed.
    let old: crate::settings::Settings = serde_json::from_str("{}").unwrap();
    assert!(old.search.grow_idle && !old.search.archive && old.search.indexers.is_empty());
}

#[test]
fn the_crawl_waits_on_a_metered_line_and_for_downloads() {
    assert_eq!(pause_for(true, false, true, false), Some(Pause::Metered));
    assert_eq!(pause_for(false, true, true, false), Some(Pause::DataPlan));
    assert_eq!(pause_for(false, false, false, true), Some(Pause::Downloads));
    assert_eq!(
        pause_for(false, false, true, true),
        None,
        "the person lets it go on beside them"
    );
    assert_eq!(pause_for(false, false, false, false), None);
}

#[test]
fn a_results_magnet_link_names_it() {
    let hash = Id::from_hex("08ada5a7a6183aae1e09d831df6748d566095a10").unwrap();
    let link = menu::magnet(&hash, "Sintel (2010) & friends");
    assert_eq!(
        link,
        "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel%20%282010%29%20%26%20friends"
    );
    assert!(mdm_torrent::Source::magnet(&link).is_some());
}

#[test]
fn how_long_ago_in_words() {
    let now = 10_000_000;
    assert_eq!(words::ago(now - 5, now), "just now");
    assert_eq!(words::ago(now - 300, now), "5 min ago");
    assert_eq!(words::ago(now - 3 * 3600, now), "3 hours ago");
    assert_eq!(words::ago(now - 86_400, now), "1 day ago");
    // A day without its time: the column has room for no more.
    let day = words::ago(now - 90 * 86_400, now);
    assert!(!day.is_empty() && !day.contains(':'), "{day}");
    assert_eq!(
        words::swarm(Some(12), Some(40)).as_deref(),
        Some("12 seeds, 40 peers")
    );
    assert_eq!(words::swarm(None, Some(3)), None);
}

/// The status line's speed says what it is, short: the look for torrents' own traffic of its
/// share (grown while the line is idle), never a bare speed that reads as a download's.
#[test]
fn the_status_lines_speed_says_what_it_is() {
    let kb = 1024u64;
    assert_eq!(
        words::traffic(75.0 * kb as f64, kb * kb, kb * kb),
        "Using 75 KB/s of 1.0 MB/s"
    );
    assert_eq!(
        words::traffic(300.0 * kb as f64, 4 * kb * kb, kb * kb),
        "Using 300 KB/s of 4.0 MB/s while the line is idle"
    );
}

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

/// The service, its crawl off, answers searches from the index on the disk; nothing goes to
/// the network.
#[test]
fn the_service_answers_from_the_index_and_asks_the_network_nothing_while_off() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("search");
    {
        let ix = Index::open(&dir.join("index.sqlite")).unwrap();
        ix.add(
            &Id([1; 20]),
            &torrent("Sintel (2010) 1080p", &[("Sintel.mkv", 1 << 30)]),
            true,
            100,
            Some((12, 40)),
        )
        .unwrap();
        ix.add(
            &Id([2; 20]),
            &torrent(
                "Night of the Living Dead (1968)",
                &[("notld.avi", 700 << 20)],
            ),
            true,
            100,
            None,
        )
        .unwrap();
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let ctx = egui::Context::default();
    let svc = Service::start(rt.handle(), &ctx, dir);
    svc.configure(Config {
        on: false,
        rate: 16 * 1024,
        set_rate: 16 * 1024,
        max_disk: 64 << 20,
        pause: None,
        sources: Default::default(),
    });
    svc.search(
        1,
        "sintel",
        Filters::default(),
        (Order::Relevance, false),
        true,
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let answer = loop {
        if let Some(a) = svc.read(|s| s.answer.clone()) {
            break a;
        }
        assert!(Instant::now() < deadline, "no answer");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(answer.generation, 1);
    assert_eq!(answer.results.hits.len(), 1);
    assert_eq!(answer.results.hits[0].seeds, Some(12));
    // Typed key by key (each asks the index at once): the last words' answer is the one kept,
    // whatever order the earlier ones would have finished in.
    for (g, words) in [(2, "s"), (3, "si"), (4, "sin"), (5, "sintel")] {
        svc.search(
            g,
            words,
            Filters::default(),
            (Order::Relevance, false),
            false,
        );
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while svc.read(|s| s.answer.as_ref().map(|a| a.generation)) != Some(5) {
        assert!(Instant::now() < deadline, "no answer to the last key");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        svc.read(|s| s.answer.as_ref().unwrap().results.hits.len()),
        1
    );
    // Its details, files and all.
    svc.details(Id([1; 20]));
    let deadline = Instant::now() + Duration::from_secs(20);
    while svc.read(|s| s.details.is_none()) {
        assert!(Instant::now() < deadline, "no details");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(svc.read(|s| s.details.as_ref().unwrap().files.len()), 1);
    // A paired device's question: the same results, by page, with magnet links.
    let ask = |a: service::RemoteAsk| {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        svc.remote(a, tx);
        rx.recv_timeout(Duration::from_secs(20)).unwrap()
    };
    let q = mdm_ipc::api::SearchQuery {
        q: "living dead".into(),
        page: 1,
        ..Default::default()
    };
    let a: mdm_ipc::api::SearchAnswer =
        serde_json::from_str(&ask(service::RemoteAsk::Search(q, false))).unwrap();
    assert_eq!((a.total, a.pages, a.indexed), (1, 1, 2));
    assert_eq!(a.results[0].name, "Night of the Living Dead (1968)");
    assert_eq!(a.results[0].kind, "video");
    assert!(a.results[0].magnet.starts_with("magnet:?xt=urn:btih:0202"));
    let q = mdm_ipc::api::SearchQuery {
        q: "sintel".into(),
        kind: Some("audio".into()),
        page: 1,
        ..Default::default()
    };
    let a: mdm_ipc::api::SearchAnswer =
        serde_json::from_str(&ask(service::RemoteAsk::Search(q, false))).unwrap();
    assert_eq!(a.total, 0, "the type filter applies");
    let d: mdm_ipc::api::SearchDetails =
        serde_json::from_str(&ask(service::RemoteAsk::Details(Id([1; 20])))).unwrap();
    assert_eq!(d.files.len(), 1);
    assert!(d.trackers.is_empty() && d.verified);
    assert_eq!(d.torrent.seeds, Some(12));
    let gone = ask(service::RemoteAsk::Details(Id([9; 20])));
    assert!(gone.contains(mdm_ipc::api::search::NOT_FOUND), "{gone}");
    // The phone's question beside the window (the remote control's door): the same answer;
    // the lane closed, or the remote control off, it is the window's.
    let lane = Lane::default();
    let door = lane.door();
    let cmd = mdm_ipc::Command {
        search: Some(mdm_ipc::api::SearchQuery {
            q: "living dead".into(),
            page: 1,
            ..Default::default()
        }),
        remote: true,
        ..Default::default()
    };
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    assert!(!door(&cmd, &tx), "closed");
    lane.open(Some(svc.asker()), false, true, false);
    assert!(door(&cmd, &tx));
    let a: mdm_ipc::api::SearchAnswer =
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(20)).unwrap()).unwrap();
    assert_eq!(
        (a.total, a.results[0].name.as_str()),
        (1, "Night of the Living Dead (1968)")
    );
    lane.open(Some(svc.asker()), false, false, true);
    assert!(
        !door(&cmd, &tx),
        "the remote control off: the window refuses"
    );
    // A few of its seconds pass: still off, nothing sent or received, the index counted.
    std::thread::sleep(Duration::from_millis(2_500));
    let (state, bytes, torrents) = svc.read(|s| (s.state, s.counters.bytes(), s.totals.torrents));
    assert_eq!(state, service::State::Off);
    assert_eq!(bytes, 0, "nothing asked of the network while off");
    assert_eq!(torrents, 2);
    svc.quit();
    rt.shutdown_timeout(Duration::from_secs(5));
}

/// A paired device asks while torrent search is off: told so, for the phone to say where to
/// turn it on; nothing is started.
#[test]
fn a_question_while_search_is_off_says_so() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut s = Search::default();
    for cmd in [
        mdm_ipc::Command {
            search: Some(mdm_ipc::api::SearchQuery {
                q: "sintel".into(),
                page: 1,
                ..Default::default()
            }),
            ..Default::default()
        },
        mdm_ipc::Command {
            search_now: Some("sintel".into()),
            ..Default::default()
        },
    ] {
        assert!(cmd.wants_reply() && cmd.asks_search());
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        s.answer_remote(
            &cmd,
            &SearchSettings::default(),
            rt.handle(),
            &egui::Context::default(),
            tx,
        );
        let a: mdm_ipc::api::ErrorAnswer = serde_json::from_str(&rx.recv().unwrap()).unwrap();
        assert_eq!(a.code.as_deref(), Some(mdm_ipc::api::search::OFF));
    }
    assert!(s.service.is_none(), "nothing started");
}

/// The look at the DHT goes through the chosen network adapter (here a second address of this
/// computer) and nowhere else: it waits while that one is down, and follows when it changes.
#[cfg(windows)]
#[test]
fn the_look_at_the_dht_keeps_to_the_network_adapter() {
    use std::net::{Ipv4Addr, UdpSocket};
    use std::sync::{Arc, Mutex};

    use mdm_engine::Route;

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let down = Route::Down {
        label: "Lab adapter".into(),
    };
    let route = Arc::new(Mutex::new(down.clone()));
    let now = route.clone();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let svc = Service::start_through(
        rt.handle(),
        &egui::Context::default(),
        dir.clone(),
        Arc::new(move || service::Net {
            route: now.lock().unwrap().clone(),
            dns: Default::default(),
            routers: Vec::new(),
        }),
    );
    let waits = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    svc.configure(Config {
        on: true,
        rate: 16 * 1024,
        set_rate: 16 * 1024,
        max_disk: 64 << 20,
        pause: None,
        sources: Default::default(),
    });
    let waiting = service::State::Waiting(Pause::Network);
    waits("it says why it waits", &|| svc.read(|s| s.state) == waiting);
    // Our node is written down as soon as it has a socket: it never had one.
    let node = dir.join("node.json");
    assert!(!node.exists(), "a socket was opened with the adapter down");

    *route.lock().unwrap() = Route::Bound(Arc::new(mdm_engine::net::Binding {
        label: "Lab adapter".into(),
        v4: Some(Ipv4Addr::new(127, 0, 0, 2)),
        loopback_too: true,
        ..Default::default()
    }));
    svc.network_changed();
    waits("its node started", &|| node.exists());
    let port = mdm_search::dht::Dht::load_myself(&node).unwrap().port;
    assert!(
        UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), port)).is_err(),
        "it waits on the adapter's address"
    );
    assert!(
        UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok(),
        "and on no other"
    );

    *route.lock().unwrap() = down;
    svc.network_changed();
    waits("its socket closed with the adapter", &|| {
        UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), port)).is_ok()
    });
    waits("it says why it waits again", &|| {
        svc.read(|s| s.state) == waiting
    });
    svc.quit();
}

#[test]
fn a_damaged_index_is_set_aside_and_a_new_one_started() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("index.sqlite");
    std::fs::write(
        &path,
        b"not a database, a file cut by a power failure".repeat(100),
    )
    .unwrap();
    let ix = service::open_or_set_aside(&path).unwrap();
    ix.add(
        &Id([7; 20]),
        &torrent("Elephants Dream", &[("ed.ogv", 1)]),
        true,
        1,
        None,
    )
    .unwrap();
    assert!(ix.has(&Id([7; 20])));
    assert!(
        tmp.path().join("index.sqlite.damaged").exists(),
        "kept aside, not deleted"
    );
}

#[test]
fn the_sample_holds_legal_results_only() {
    let s = sample::results();
    assert!(!s.hits.is_empty());
    for h in &s.hits {
        assert!(!h.adult);
        assert!(h.name.contains("Big Buck Bunny"));
    }
    // Each of the index's results has its details; a source's (the Archive's) has none here.
    let local = s.hits.iter().filter(|h| h.source.is_none()).count();
    assert_eq!(local, s.details.len());
    assert_eq!(s.hits.len(), local + 1);
}

#[test]
fn names_say_quality_and_files_make_a_tree() {
    let r = release::of("Big.Buck.Bunny.2008.1080p.BluRay.x264-GROUP");
    assert_eq!(
        (r.quality, r.source, r.year),
        (Some("1080p"), Some("Blu-ray"), Some(2008))
    );
    let files = [
        File {
            path: "Extras/poster.jpg".into(),
            size: 2,
        },
        File {
            path: "film.mkv".into(),
            size: 10,
        },
    ];
    let lines = tree::lines(&files, &Default::default());
    assert_eq!(lines[0].folder.as_ref().map(|f| f.1), Some(1));
    assert_eq!(lines.len(), 3);
}
