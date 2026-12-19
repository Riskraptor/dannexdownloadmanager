use super::lookup::*;
use super::quick::*;
use super::settings::*;
use super::tree::*;
use super::*;
use mdm_torrent::FileEntry;

/// #92: a magnet's wait says what is happening and where the peers came from; after
/// `HINT_AFTER` without an answer, what may be wrong.
#[test]
fn a_magnets_wait_explains_itself() {
    let none = LookupStatus {
        trackers: 21,
        dht: true,
        dht_nodes: 0,
        ..Default::default()
    };
    let (now, sources, hint) = lookup_lines(&none, 5);
    assert_eq!(now, "Looking for peers...");
    assert_eq!(sources, "21 trackers: 0 peers   ·   DHT, 0 nodes: 0 peers");
    assert_eq!(hint, None, "not before {HINT_AFTER} s");
    let (_, _, hint) = lookup_lines(&none, HINT_AFTER);
    assert!(hint.unwrap().starts_with("The DHT reached no one"));
    let (_, _, hint) = lookup_lines(
        &LookupStatus {
            dht_nodes: 300,
            ..none
        },
        HINT_AFTER,
    );
    assert!(hint.unwrap().starts_with("No peers yet"));
    let (_, sources, hint) = lookup_lines(&LookupStatus::default(), HINT_AFTER);
    assert_eq!(sources, "No trackers   ·   DHT off");
    assert!(hint.unwrap().contains("DHT is off"));
    // Torrent settings' cache websites, only when asked.
    let cache = |cache| LookupStatus {
        cache,
        ..Default::default()
    };
    let (_, sources, _) = lookup_lines(&cache(CacheAsk::Asking), 1);
    assert_eq!(
        sources,
        "No trackers   ·   DHT off   ·   Cache websites: asking..."
    );
    let (_, sources, _) = lookup_lines(&cache(CacheAsk::NotThere), 1);
    assert!(sources.ends_with("   ·   Cache websites: not there"));

    let found = LookupStatus {
        trackers: 1,
        dht: true,
        dht_nodes: 120,
        from_trackers: 1,
        from_dht: 40,
        from_lsd: 2,
        peers: 41,
        ..Default::default()
    };
    let (now, sources, hint) = lookup_lines(&found, HINT_AFTER);
    assert_eq!(now, "Found 41 peers, connecting...");
    assert_eq!(
        sources,
        "1 tracker: 1 peer   ·   DHT, 120 nodes: 40 peers   ·   Local network: 2 peers"
    );
    assert!(hint.unwrap().starts_with("Peers were found"));
    let answered = LookupStatus {
        connected: 1,
        ..found
    };
    let (now, _, hint) = lookup_lines(&answered, 5);
    assert_eq!(now, "Connected to 1 peer, getting the file list...");
    assert_eq!(hint, None, "it is getting there");
    // A peer that answers any torrent's handshake and never sends a file list (one did for
    // a made-up info hash): the wait says so instead of "getting the file list" alone.
    let (_, _, hint) = lookup_lines(&answered, HINT_AFTER);
    assert!(
        hint.unwrap()
            .starts_with("The peers that answered haven't sent")
    );
}

/// Torrent cache websites are never asked unless the person turns them on, and Torrent
/// settings' window keeps the choice.
#[test]
fn torrent_caches_are_off_until_turned_on() {
    let mut s = crate::settings::Settings::default();
    assert!(!s.torrent_cache);
    let mut net = Net::of(&s);
    assert!(!net.cache);
    net.cache = true;
    net.apply(&mut s);
    assert!(s.torrent_cache);
}

/// A magnet's lookup that ran out of time keeps saying what it found and what may be
/// wrong, in the past tense, whatever it found.
#[test]
fn a_magnet_that_ran_out_of_time_says_why() {
    let nobody = LookupStatus {
        trackers: 3,
        dht: true,
        dht_nodes: 0,
        ..Default::default()
    };
    let (found, sources, hint) = ended_lines(&nobody);
    assert_eq!(found, "No peers were found.");
    assert_eq!(sources, "3 trackers: 0 peers   ·   DHT, 0 nodes: 0 peers");
    assert!(hint.unwrap().starts_with("The DHT reached no one"));
    let (_, _, hint) = ended_lines(&LookupStatus {
        dht_nodes: 250,
        ..nobody
    });
    assert!(hint.unwrap().starts_with("No peers yet"), "a small swarm");
    let unanswered = LookupStatus {
        from_trackers: 30,
        peers: 30,
        failed: 30,
        ..nobody
    };
    let (found, _, hint) = ended_lines(&unanswered);
    assert_eq!(found, "30 peers were found, but none answered.");
    assert!(
        hint.unwrap()
            .starts_with("A firewall, a VPN or the network")
    );
    let (found, _, hint) = ended_lines(&LookupStatus {
        connected: 1,
        ..unanswered
    });
    assert_eq!(found, "1 peer answered, but it didn't send the file list.");
    assert!(hint.unwrap().contains("Look up again later"));
}

/// Add trackers (#39): one address a line, each once; anything else, or a tracker on this
/// computer or the local network, is refused.
#[test]
fn typed_tracker_addresses() {
    let mut d = Trackers::new(1, "x", Vec::new(), false);
    d.text =
        " http://t.example/announce \n\nudp://t.example:1337\nhttp://t.example/announce".into();
    assert_eq!(
        d.addresses().unwrap(),
        ["http://t.example/announce", "udp://t.example:1337"]
    );
    for bad in [
        "udp://",
        "wss://t.example/a",
        "not a url",
        "http://192.168.1.1/a",
        "http://localhost/a",
    ] {
        d.text = bad.into();
        assert!(d.addresses().is_err(), "{bad:?}");
    }
}

/// Trackers: the torrent's own stay whatever they are, all of them can go, but not a private
/// torrent's (nobody would be found without one).
#[test]
fn a_torrents_own_trackers() {
    let had = vec![
        "http://192.168.1.1/a".to_owned(),
        "http://t.example/a".to_owned(),
    ];
    let mut d = Trackers::new(1, "x", had.clone(), false);
    assert_eq!(d.addresses().unwrap(), had, "nothing changed");
    d.text = "http://192.168.1.1/a\nhttp://10.0.0.1/a".into();
    assert!(d.addresses().is_err(), "a new one on the local network");
    d.text = " ".into();
    assert_eq!(d.addresses().unwrap(), Vec::<String>::new());
    let mut d = Trackers::new(1, "x", had, true);
    d.text = " ".into();
    assert!(d.addresses().is_err());
}

/// Torrent settings' share ratio box: a comma or a point, kept in hundredths.
#[test]
fn typed_share_ratios() {
    assert_eq!(ratio_hundredths("2"), Some(200));
    assert_eq!(ratio_hundredths("1.5"), Some(150));
    assert_eq!(ratio_hundredths("0,75"), Some(75));
    assert_eq!(ratio_hundredths("0.001"), Some(1), "at least 0.01");
    assert_eq!(ratio_hundredths(""), None);
    assert_eq!(ratio_hundredths("0"), None);
    assert_eq!(ratio_hundredths("1.2.3"), None);
}

pub(super) fn meta(paths: &[(&str, u64)]) -> Meta {
    Meta {
        name: "Set".into(),
        info_hash: "0".repeat(40),
        files: paths
            .iter()
            .map(|(p, s)| FileEntry {
                path: PathBuf::from(p),
                size: *s,
                padding: false,
            })
            .collect(),
        piece_length: 16384,
        torrent: Vec::new(),
        peers: Vec::new(),
        private: false,
        selected: None,
    }
}

/// #40: the files that exist where the torrent would write them are asked about, ticked or
/// not (padding never counts); a several-file torrent writes into its own folder.
#[test]
fn files_already_there_are_the_ones_that_exist() {
    let dir = tempfile::tempdir().unwrap();
    let m = meta(&[("a.bin", 1), ("sub/b.bin", 1), ("c.bin", 1)]);
    let base = m.folder_in(dir.path());
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("a.bin"), b"user's").unwrap();
    std::fs::write(base.join("sub/b.bin"), b"user's").unwrap();
    // c.bin isn't there.
    assert_eq!(
        m.existing_in(dir.path()),
        vec![base.join("a.bin"), base.join("sub/b.bin")]
    );
    let mut padded = m.clone();
    padded.files[0].padding = true;
    assert_eq!(padded.existing_in(dir.path()), vec![base.join("sub/b.bin")]);
    assert!(m.existing_in(&dir.path().join("elsewhere")).is_empty());
}

#[test]
fn folders_first_with_sizes_and_mixed_state() {
    let m = meta(&[
        ("readme.txt", 1),
        ("disc 2/b.iso", 20),
        ("disc 1/a.iso", 10),
        ("disc 1/extras/c.txt", 3),
    ]);
    let t = build_tree(&m);
    let open = vec![true; t.len()];
    let names: Vec<(usize, &str)> = visible_rows(&t, &open)
        .into_iter()
        .map(|n| (t[n].depth, t[n].name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            (0, "Set"),
            (1, "disc 1"),
            (2, "extras"),
            (3, "c.txt"),
            (2, "a.iso"),
            (1, "disc 2"),
            (2, "b.iso"),
            (1, "readme.txt"),
        ]
    );
    assert_eq!(t[0].size, 34);
    let disc1 = t.iter().position(|n| n.name == "disc 1").unwrap();
    assert_eq!(t[disc1].size, 13);
    let mut chosen = vec![true; 4];
    assert_eq!(tri_state(&t[0], &chosen, None), Tri::All);
    chosen[3] = false; // c.txt
    assert_eq!(tri_state(&t[disc1], &chosen, None), Tri::Some);
    assert_eq!(tri_state(&t[0], &chosen, None), Tri::Some);
    // A closed folder hides what is inside.
    let mut open = open;
    open[disc1] = false;
    assert_eq!(visible_rows(&t, &open).len(), 5);
}

/// A season pack: folders as people sort them ("Season 2" before "Season 10"), episodes in
/// order, each file saying what it is; Quick select offers what makes sense for it.
#[test]
fn a_season_pack_lists_its_episodes_in_order_and_says_what_each_is() {
    let m = meta(&[
        ("Season 1/Show.S01E10.mkv", 9),
        ("Season 10/Show.S10E01.mkv", 9),
        ("Season 1/Show.S01E02.mkv", 9),
        ("Season 2/Show.S02E01E02.mkv", 9),
        ("Season 1/Show.S01E02.en.srt", 1),
        ("Sample/show.sample.mkv", 1),
    ]);
    let t = build_tree(&m);
    let open = vec![true; t.len()];
    let rows: Vec<(&str, String)> = visible_rows(&t, &open)
        .into_iter()
        .map(|n| {
            (
                t[n].name.as_str(),
                t[n].label.map(label_text).unwrap_or_default(),
            )
        })
        .collect();
    let names: Vec<&str> = rows.iter().map(|r| r.0).collect();
    assert_eq!(
        names,
        [
            "Set",
            "Season 1",
            "Show.S01E02.mkv",
            "Show.S01E02.en.srt",
            "Show.S01E10.mkv",
            "Season 2",
            "Show.S02E01E02.mkv",
            "Season 10",
            "Show.S10E01.mkv",
            // A sample's folder after the seasons.
            "Sample",
            "show.sample.mkv",
        ]
    );
    let what = |name: &str| rows.iter().find(|r| r.0 == name).unwrap().1.clone();
    assert_eq!(what("Show.S01E10.mkv"), "S1 · E10");
    assert_eq!(what("Show.S02E01E02.mkv"), "S2 · E1–2");
    assert_eq!(what("Show.S01E02.en.srt"), "Subtitles · English");
    assert_eq!(what("show.sample.mkv"), "Sample");
    assert_eq!(what("Season 1"), "", "a folder says nothing");
    let entries = quick_entries(&media::contents(&m.files), false);
    let on = |label: &str| {
        entries.iter().any(|e| {
            matches!(e, crate::chrome::MenuEntry::Item(l, _, true, _)
                | crate::chrome::MenuEntry::Sub(l, true, _) if *l == label)
        })
    };
    assert!(on("&Videos only") && on("Videos + s&ubtitles"));
    assert!(on("No samples or &extras"));
    assert!(on("&Season"), "three seasons");
    // One video: no season to choose, nothing to skip.
    let one = quick_entries(&media::contents(&meta(&[("Film.mkv", 9)]).files), false);
    assert!(
        !one.iter()
            .any(|e| matches!(e, crate::chrome::MenuEntry::Sub(..)))
    );
    assert!(one.iter().any(|e| matches!(
        e,
        crate::chrome::MenuEntry::Item("No samples or &extras", _, false, _)
    )));
}

#[test]
fn one_file_is_one_row() {
    let t = build_tree(&meta(&[("debian.iso", 5)]));
    let open = vec![true; t.len()];
    let rows = visible_rows(&t, &open);
    assert_eq!(rows.len(), 1);
    assert_eq!(t[rows[0]].name, "debian.iso");
    assert_eq!(t[rows[0]].files, [0]);
}

#[test]
fn categories_without_their_own_folder_follow_general() {
    // Absolute on every system (a path like "/Volumes/…" is drive-relative on Windows).
    let root = std::env::temp_dir().join("mdm-554");
    let at = |p: &str| root.join(p).display().to_string();
    let dl = root.join("Users/test/Downloads");
    assert_eq!(
        category_folder(Category::Torrents, &dl, &[]),
        dl.join("Torrents")
    );
    let general_only = vec![("General".to_owned(), at("Volumes/Data/Downloads"))];
    let general = root.join("Volumes/Data/Downloads");
    assert_eq!(
        category_folder(Category::General, &dl, &general_only),
        general
    );
    assert_eq!(
        category_folder(Category::Torrents, &dl, &general_only),
        general.join("Torrents")
    );
    assert_eq!(
        category_folder(Category::Video, &dl, &general_only),
        general.join("Video")
    );
    let both = vec![
        ("General".to_owned(), at("Volumes/Data/Downloads")),
        ("Torrents".to_owned(), at("Volumes/NAS/Torrents")),
    ];
    assert_eq!(
        category_folder(Category::Torrents, &dl, &both),
        root.join("Volumes/NAS/Torrents")
    );
    assert_eq!(
        category_folder(Category::Video, &dl, &both),
        general.join("Video")
    );
}

/// A torrent of 50,000 files, most in one folder, builds its tree in a moment (each folder's
/// children found through a map, each name's place read once) and lists them as before: folders
/// first, a series' episodes in order, and each node's path in the torrent for its hover.
#[test]
fn a_huge_torrent_builds_its_tree_at_once() {
    let mut paths: Vec<(String, u64)> = Vec::new();
    for i in 0..50_000u32 {
        paths.push((
            format!("Clips/Clip.{:05}.S01E{:02}.mkv", 50_000 - i, i % 90 + 1),
            1,
        ));
    }
    paths.push(("Clips/Sample/sample.mkv".into(), 1));
    paths.push(("readme.txt".into(), 1));
    let refs: Vec<(&str, u64)> = paths.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    let m = meta(&refs);
    let t0 = std::time::Instant::now();
    let t = build_tree(&m);
    let took = t0.elapsed();
    // Unoptimized test builds take seconds for this (about 5 s); a release build a fraction of
    // that. The tree built by scanning each folder's children and comparing names (reading both
    // again each time) took far longer: this bound catches a return to that.
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    eprintln!("50,002 files' tree in {took:?}");
    let clips = t.iter().position(|n| n.name == "Clips").unwrap();
    assert_eq!(t[clips].files.len(), 50_001);
    // The folder first, then the files episode by episode.
    let kids: Vec<&str> = t[clips]
        .children
        .iter()
        .take(3)
        .map(|c| t[*c].name.as_str())
        .collect();
    assert_eq!(kids[0], "Sample");
    assert!(
        kids[1].ends_with("S01E01.mkv") && kids[2].ends_with("S01E01.mkv"),
        "{kids:?}"
    );
    let sep = std::path::MAIN_SEPARATOR;
    let sample = t.iter().find(|n| n.name == "sample.mkv").unwrap();
    assert_eq!(sample.path, format!("Clips{sep}Sample{sep}sample.mkv"));
    let open = vec![true; t.len()];
    let rows = visible_rows(&t, &open);
    assert_eq!(rows.len(), t.len());
}

/// The Name column's edge can be dragged anywhere that leaves both columns room.
#[test]
fn the_name_columns_edge_keeps_both_columns() {
    // Rows 740 px wide (the window's list less its scroll bar).
    assert_eq!(clamp_type_at(TYPE_AT, 740.0), TYPE_AT);
    // Dragged right to nothing: the Type and Size columns keep their room.
    assert_eq!(clamp_type_at(0.0, 740.0), SIZE_W + 70.0);
    // Dragged left past the names: they keep 150 px.
    assert_eq!(clamp_type_at(700.0, 740.0), 740.0 - 150.0);
}

/// Whether what is ticked fits: the drive's free space with DDM's margin, and FAT32's 4 GB a
/// file, said in words.
#[test]
fn the_drive_says_whether_the_files_fit() {
    use super::space::{Fit, fit_on};
    let vol = |free: u64, fs: &str| mdm_engine::disk::Volume {
        free,
        file_system: fs.into(),
    };
    assert_eq!(
        fit_on(&vol(100 << 30, "NTFS"), 10 << 30, 5 << 30, 0),
        Fit::Fits(100 << 30)
    );
    let Fit::Refused(why) = fit_on(&vol(1 << 30, "NTFS"), 10 << 30, 5 << 30, 0) else {
        panic!("doesn't fit")
    };
    assert!(why.contains("not enough disk space"), "{why}");
    let Fit::Refused(why) = fit_on(&vol(100 << 30, "FAT32"), 10 << 30, 5 << 30, 0) else {
        panic!("a 5 GB file on FAT32")
    };
    assert!(why.contains("FAT32"), "{why}");
    assert_eq!(
        fit_on(&vol(100 << 30, "exFAT"), 10 << 30, 5 << 30, 0),
        Fit::Fits(100 << 30)
    );
}

/// Asked by someone who opens torrents in another app: the setup's "Open .torrent files and
/// magnet links with DDM" makes DDM open them without the setting; Torrent settings shows the
/// switch ticked then, so unticking it hands them back. OK writes the system's settings only for
/// a switch the person changed.
#[test]
fn the_associations_switch_says_what_the_system_does() {
    use crate::assoc::{Holder, Holders};
    let ddm = Holder {
        ours: true,
        name: Some("Dannex Download Manager".into()),
    };
    let other = Holder {
        ours: false,
        name: Some("qBittorrent".into()),
    };
    let both = |t: &Holder, m: &Holder| Holders {
        torrent: t.clone(),
        magnet: m.clone(),
    };
    assert!(shown_assoc(false, &both(&ddm, &ddm)), "the setup's");
    assert!(
        shown_assoc(false, &both(&other, &ddm)),
        "magnet links still DDM's"
    );
    assert!(!shown_assoc(false, &both(&other, &other)));
    assert!(
        !shown_assoc(false, &Holders::default()),
        "nothing opens them"
    );
    assert!(
        shown_assoc(true, &both(&other, &other)),
        "asked, another app took them since"
    );
    assert_eq!(assoc_step(false, true), AssocStep::Release);
    assert_eq!(assoc_step(true, false), AssocStep::Offer);
    assert_eq!(assoc_step(true, true), AssocStep::Keep(true));
    assert_eq!(assoc_step(false, false), AssocStep::Keep(false));
}

/// The .torrent files' switch is TORRENT in Options → File types: read from it, and OK puts
/// it back in or takes it out (`mdm_ipc::capture::with_type`).
#[test]
fn the_torrent_files_switch_is_the_file_types_list() {
    let mut s = crate::settings::Settings::default();
    assert!(TorrentSettings::new(&s).catch, "on by default");
    s.auto_types = mdm_ipc::capture::with_type(&s.auto_types, "TORRENT", false);
    assert!(!TorrentSettings::new(&s).catch);
    assert!(!s.clipboard_type("film.torrent"));
}

/// The owner's report: Watch now opened the player and the download's window over it. Whatever
/// the dialog was set to, what Watch now adds starts at once, in order, in no queue, and with no
/// window of its own.
#[test]
fn watch_now_opens_the_player_alone() {
    let add = TorrentAdd {
        meta: meta(&[("Film.mkv", 700 << 20)]),
        dir: PathBuf::from("D:/Downloads/Torrents"),
        files: Some(vec![0]),
        category: Category::Torrents,
        start_now: false,
        from_magnet: true,
        in_order: false,
        queue: Some(2),
        quiet: false,
        name: None,
    }
    .into_watched(PathBuf::from("D:/Downloads/Torrents/.ddm-watch/aa"));
    assert!(add.quiet && add.start_now && add.in_order);
    assert_eq!(add.queue, None);
    assert_eq!(
        add.dir,
        PathBuf::from("D:/Downloads/Torrents/.ddm-watch/aa")
    );
    assert_eq!(add.files, Some(vec![0]));
}

/// What is typed in its box: a magnet link, a .torrent on the web (with the browser's headers
/// when it is the address they came for, else without them) or a file.
#[test]
fn what_a_torrent_is_asked_for_by() {
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let magnet = Sought::of(&format!("  magnet:?xt=urn:btih:{hash} "), None);
    assert!(magnet.is_magnet());
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("referer", "https://films.test/".parse().unwrap());
    let remote = crate::torrents::Remote {
        url: "https://films.test/a.torrent".parse().unwrap(),
        parts: crate::app::RequestParts {
            headers,
            opts: crate::settings::own_net(),
        },
    };
    for (text, its_own) in [
        ("https://films.test/a.torrent", true),
        ("https://films.test/b.torrent", false),
    ] {
        match Sought::of(text, Some(&remote)) {
            Sought::Web(r) => {
                assert_eq!(r.url.as_str(), text);
                assert_eq!(r.parts.headers.contains_key("referer"), its_own, "{text}");
            }
            _ => panic!("{text} is on the web"),
        }
    }
    for text in ["\"C:\\Films\\a.torrent\"", "C:\\Films\\a.torrent"] {
        match Sought::of(text, None) {
            Sought::File(p) => assert_eq!(p, PathBuf::from("C:\\Films\\a.torrent")),
            _ => panic!("{text} is a file"),
        }
    }
}
