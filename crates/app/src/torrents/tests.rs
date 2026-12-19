// `mark_files`, for the Windows test of the internet zone.
#[cfg(windows)]
use super::run::*;
use super::spec::*;
use super::*;

fn a_spec() -> TorrentSpec {
    TorrentSpec {
        hash: "h".into(),
        files: None,
        folder: "f".into(),
        uploaded: 0,
        seeded_secs: 0,
        peers: 0,
        up_speed: 0.0,
        upload_limit: None,
        in_order: false,
        ends_first: true,
        first: Vec::new(),
        others: None,
        share: Default::default(),
    }
}

/// #357: the ratio the list and the General tab share, and the seeding limit's.
#[test]
fn a_torrents_share_ratio() {
    assert_eq!(share_ratio(0, 0), 0.0);
    assert_eq!(share_ratio(500, 0), 0.0, "nothing taken: no ratio");
    assert_eq!(share_ratio(500, 1000), 0.5);
    assert_eq!(
        share_ratio_text(0, 0),
        "0.00",
        "as the General tab writes it"
    );
    assert_eq!(share_ratio_text(500, 1000), "0.50");
    assert_eq!(share_ratio_text(2000, 1000), "2.00");
    assert_eq!(share_ratio_text(1, 3), "0.33");
}

/// #357: a torrent's live numbers aren't kept across a restart: they aren't saved and an old
/// value in the file is ignored, so a stopped torrent can't show a stale count or rate.
#[test]
fn a_torrents_live_numbers_are_not_saved() {
    let mut t = a_spec();
    t.peers = 7;
    t.up_speed = 4096.0;
    let saved = serde_json::to_value(&t).unwrap();
    assert!(saved.get("peers").is_none(), "the count isn't written");
    assert!(saved.get("up_speed").is_none(), "the rate isn't written");
    let mut with_old = saved.clone();
    with_old["peers"] = 9.into();
    with_old["seeders"] = 9.into();
    with_old["up_speed"] = 999.0.into();
    let loaded: TorrentSpec = serde_json::from_value(with_old).unwrap();
    assert_eq!(
        loaded.peers, 0,
        "an old value in the file doesn't come back"
    );
    assert_eq!(loaded.up_speed, 0.0, "nor does an old rate");
}

/// #357: with no session running, the columns say nobody is connected and nothing is moving.
#[test]
fn no_session_means_no_live_numbers() {
    let mut specs = [a_spec(), a_spec()];
    specs[0].peers = 3;
    specs[0].up_speed = 4096.0;
    specs[1].peers = 12;
    specs[1].up_speed = 1024.0;
    clear_live(specs.iter_mut());
    assert_eq!([specs[0].peers, specs[1].peers], [0, 0]);
    assert_eq!([specs[0].up_speed, specs[1].up_speed], [0.0, 0.0]);
}

/// #39: what a torrent sent adds up across its runs: librqbit's count is 0 while paused
/// and starts again at 0 on each resume.
#[test]
fn sent_bytes_add_up_across_resumes() {
    let mut a = Accountant::default();
    let mut total = 0;
    for live in [100, 250, 250, 0, 0, 40, 90] {
        total += a.sent("h", live);
    }
    assert_eq!(total, 250 + 90, "first run 250, then 90 after the pause");
    // Another torrent counts on its own; a forgotten one starts afresh.
    assert_eq!(a.sent("other", 30), 30);
    a.keep(&HashSet::from(["other".to_owned()]));
    assert_eq!(a.sent("h", 90), 90);
}

/// #39: a torrent kept from before downloads the rarest pieces first; asked, in order, with
/// each file's first and last pieces first unless that is turned off.
#[test]
fn the_piece_order_kept_and_chosen() {
    let old: TorrentSpec =
        serde_json::from_str(r#"{"hash":"h","files":null,"folder":"f"}"#).unwrap();
    assert_eq!((old.in_order, old.ends_first), (false, true));
    assert_eq!(old.order(), mdm_torrent::PieceOrder::RarestFirst);
    let mut spec = old.clone();
    spec.in_order = true;
    assert_eq!(
        spec.order(),
        mdm_torrent::PieceOrder::InOrder {
            first_and_last_first: true
        }
    );
    spec.ends_first = false;
    assert_eq!(
        spec.order(),
        mdm_torrent::PieceOrder::InOrder {
            first_and_last_first: false
        }
    );
    let back: TorrentSpec = serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
    assert_eq!(back, spec);
}

/// The files chosen, with those that go first: never none, and one unticked doesn't go first.
#[test]
fn the_files_chosen_and_those_first() {
    let old: TorrentSpec =
        serde_json::from_str(r#"{"hash":"h","files":null,"folder":"f"}"#).unwrap();
    assert!(old.first.is_empty(), "kept from before");
    let rows = |uses: &[FileUse]| {
        let rows = uses.iter().enumerate().map(|(i, u)| {
            let (ticked, first) = u.marks();
            assert_eq!(FileUse::of(ticked, first), *u);
            (i, 10, ticked, first)
        });
        FileChoice::of(rows.collect::<Vec<_>>().into_iter())
    };
    use FileUse::{Download, First, Skip};
    let c = rows(&[Download, First, Download]).unwrap();
    assert_eq!((c.all, c.size, &c.first[..]), (true, 30, &[1][..]));
    let c = rows(&[First, Skip, Download]).unwrap();
    assert_eq!(
        (c.all, &c.files[..], &c.first[..]),
        (false, &[0, 2][..], &[0][..])
    );
    assert_eq!(rows(&[Skip, Skip]), None);
}

/// A torrent's own choice comes before Torrent settings', and one kept from before has none.
#[test]
fn a_torrents_own_sharing_comes_first() {
    let old: TorrentSpec =
        serde_json::from_str(r#"{"hash":"h","files":null,"folder":"f"}"#).unwrap();
    assert_eq!(old.share, OwnShare::AsSettings);
    let with = |share| TorrentSpec {
        share,
        uploaded: 1500,
        seeded_secs: 600,
        ..old.clone()
    };
    let off = Sharing::default();
    let on = Sharing {
        keep: true,
        limits: SharingLimits {
            ratio: Some(1.0),
            ..Default::default()
        },
    };
    let goes_on = |share, all| with(share).sharing(all).goes_on(&with(share), 1000);
    assert!(!goes_on(OwnShare::AsSettings, off));
    assert!(!goes_on(OwnShare::AsSettings, on), "1.50 is past 1.00");
    assert!(!goes_on(OwnShare::Never, on));
    assert!(goes_on(OwnShare::Always, on), "no limit but the person's");
    assert!(
        goes_on(OwnShare::Always, off),
        "settings don't share: it does"
    );
    assert!(goes_on(OwnShare::Ratio(200), off));
    assert!(!goes_on(OwnShare::Ratio(150), off));
    assert!(goes_on(OwnShare::Minutes(11), off));
    assert!(!goes_on(OwnShare::Minutes(10), on));
    let back: TorrentSpec =
        serde_json::from_str(&serde_json::to_string(&with(OwnShare::Ratio(150))).unwrap()).unwrap();
    assert_eq!(back.share, OwnShare::Ratio(150));
}

/// #39: a finished torrent stops being shared at the share ratio or after the time set,
/// whichever comes first; with both off, never.
#[test]
fn seeding_limits_are_reached() {
    let spec = |uploaded, seeded_secs| TorrentSpec {
        hash: "h".into(),
        files: None,
        folder: "f".into(),
        uploaded,
        seeded_secs,
        peers: 0,
        up_speed: 0.0,
        upload_limit: None,
        in_order: false,
        ends_first: true,
        first: Vec::new(),
        others: None,
        share: Default::default(),
    };
    let off = SharingLimits::default();
    let ratio2 = SharingLimits {
        ratio: Some(2.0),
        ..off
    };
    let hour = SharingLimits {
        secs: Some(3600),
        ..off
    };
    let both = SharingLimits {
        secs: Some(3600),
        ..ratio2
    };
    assert_eq!(sharing_limit_reached(&spec(10_000, 99_999), 100, off), None);
    assert_eq!(sharing_limit_reached(&spec(199, 0), 100, ratio2), None);
    assert_eq!(
        sharing_limit_reached(&spec(200, 0), 100, ratio2),
        Some(Reached::Ratio(2.0))
    );
    assert_eq!(sharing_limit_reached(&spec(0, 3599), 100, hour), None);
    assert_eq!(
        sharing_limit_reached(&spec(0, 3600), 100, hour),
        Some(Reached::Time(3600))
    );
    assert_eq!(
        sharing_limit_reached(&spec(250, 4000), 100, both),
        Some(Reached::Ratio(2.5))
    );
    assert_eq!(
        sharing_limit_reached(&spec(500, 0), 0, ratio2),
        None,
        "nothing there yet"
    );
    // Enough others share it: only once its trackers have said how many do.
    let ten = SharingLimits {
        seeds: Some(10),
        ..off
    };
    let shared_by = |others| TorrentSpec {
        others,
        ..spec(0, 0)
    };
    assert_eq!(sharing_limit_reached(&shared_by(None), 100, ten), None);
    assert_eq!(sharing_limit_reached(&shared_by(Some(9)), 100, ten), None);
    assert_eq!(
        sharing_limit_reached(&shared_by(Some(12)), 100, ten),
        Some(Reached::Others(12))
    );
    assert_eq!(sharing_limit_reached(&shared_by(Some(12)), 100, off), None);
}

/// #39: a .torrent's web address, by its path, the name the browser gave or its type.
#[test]
fn torrent_addresses_are_recognised() {
    let u = |s: &str| url::Url::parse(s).unwrap();
    assert!(is_torrent_url(
        &u("https://x.example/a/Set.TORRENT?k=1"),
        None,
        None
    ));
    assert!(is_torrent_url(
        &u("http://x.example/dl?id=7"),
        Some("set.torrent"),
        None
    ));
    assert!(is_torrent_url(
        &u("http://x.example/dl?id=7"),
        None,
        Some("application/x-bittorrent; charset=binary")
    ));
    assert!(!is_torrent_url(
        &u("http://x.example/set.zip"),
        Some("set.zip"),
        Some("application/zip")
    ));
    assert!(!is_torrent_url(
        &u("ftp://x.example/set.torrent"),
        None,
        None
    ));
    assert!(!is_torrent_url(
        &u("http://x.example/set.torrent.html"),
        None,
        None
    ));
}

#[test]
fn magnet_links_carry_the_name() {
    let u = magnet_url("0123456789abcdef0123456789abcdef01234567", "A & B");
    assert_eq!(u.scheme(), "magnet");
    assert!(u.as_str().contains("dn=A+%26+B"), "{u}");
}

/// #40: a torrent's files get the internet zone, with no address but `about:internet`
/// (never the magnet link); padding files and files not there are left alone.
#[cfg(windows)]
#[test]
fn torrent_files_are_marked_from_the_internet() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/a.exe"), b"x").unwrap();
    std::fs::write(dir.path().join(".pad0"), b"").unwrap();
    let entry = |p: &str, padding| mdm_torrent::FileEntry {
        path: PathBuf::from(p),
        size: 1,
        padding,
    };
    mark_files(
        dir.path(),
        &[
            entry("sub/a.exe", false),
            entry(".pad0", true),
            entry("gone.bin", false),
        ],
    );
    let zone = |p: &Path| {
        let mut s = p.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        std::fs::read_to_string(s).ok()
    };
    assert_eq!(
        zone(&dir.path().join("sub/a.exe")).as_deref(),
        Some("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n")
    );
    assert_eq!(
        zone(&dir.path().join(".pad0")),
        None,
        "padding isn't marked"
    );
    assert!(!dir.path().join("gone.bin").exists(), "nothing created");
}

/// The Files tab's rows come from the torrent's files as shared (no copy each frame): in its
/// order, padding left out, each one's choice and bytes there; a chosen list of tens of thousands
/// is a set to ask.
#[test]
fn the_files_tabs_rows_are_read_in_place() {
    use std::sync::Arc;
    let entry = |p: &str, size: u64, padding: bool| mdm_torrent::FileEntry {
        path: p.into(),
        size,
        padding,
    };
    let d = Details {
        entries: Arc::new(vec![
            entry("b.mkv", 10, false),
            entry(".pad/1", 5, true),
            entry("a.mkv", 20, false),
        ]),
        order: Arc::new(vec![2, 0]),
        chosen: vec![false, false, true],
        first: vec![false, false, true],
        done: vec![3, 0, 99],
        piece_length: 16384,
        private: false,
        peers: Vec::new(),
        trackers: Vec::new(),
        pieces: Vec::new(),
        stats: None,
    };
    assert_eq!(d.len(), 2);
    let (i, f, on, done) = d.file(0).unwrap();
    assert_eq!(
        (i, f.path.to_str().unwrap(), on, done),
        (2, "a.mkv", true, 20)
    );
    let (i, _, on, done) = d.file(1).unwrap();
    assert_eq!((i, on, done), (0, false, 3));
    assert!(d.file(2).is_none());
    assert_eq!(
        (d.is_first(0), d.is_first(1), d.is_first(2)),
        (true, false, false)
    );
    assert_eq!(d.files().map(|f| f.0).collect::<Vec<_>>(), [2, 0]);
    let many: Vec<usize> = (0..60_000).collect();
    let set = chosen_set(Some(&many)).unwrap();
    assert!(set.contains(&59_999) && !set.contains(&60_000));
    assert!(chosen_set(None).is_none());
}

/// A torrent host whose session stays on this computer, with the network adapter the test says.
fn a_host(dir: &Path, route: Arc<Mutex<mdm_engine::Route>>) -> Host {
    let mut host = Host::new(Some(Config {
        listen: false,
        offline: true,
        dht: false,
        lsd: false,
        upnp: false,
        ..Config::new(dir.to_owned())
    }));
    host.route = Arc::new(move || route.lock().unwrap().clone());
    host
}

#[cfg(not(target_os = "macos"))]
fn a_route(v4: [u8; 4]) -> mdm_engine::Route {
    mdm_engine::Route::Bound(Arc::new(mdm_engine::net::Binding {
        label: "Lab adapter".into(),
        name: "lo".into(),
        index: 1,
        v4: Some(v4.into()),
        ..Default::default()
    }))
}

/// The network adapter changes while the torrent session starts: the session that comes out is
/// held to the adapter as it is then, and none comes out when it is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_starting_while_the_adapter_changes_is_held_to_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    // The first answer is read before the session starts, the others once it has.
    let changing = |after: mdm_engine::Route| {
        let mut host = a_host(dir.path(), Default::default());
        let asked = std::sync::atomic::AtomicUsize::new(0);
        host.route =
            Arc::new(
                move || match asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                    0 => mdm_engine::Route::Any,
                    _ => after.clone(),
                },
            );
        host
    };
    let gone = changing(mdm_engine::Route::Down {
        label: "Lab adapter".into(),
    });
    assert!(gone.session(HashSet::new()).await.is_err());
    assert!(gone.get().is_none(), "no session without the adapter");

    #[cfg(not(target_os = "macos"))]
    {
        let route = a_route([127, 0, 0, 1]);
        let came = changing(route.clone());
        let t = came.session(HashSet::new()).await.unwrap();
        let (cfg, held) = came.running.lock().unwrap().clone().unwrap();
        assert_eq!(cfg.bind, route_bind(&route).unwrap());
        assert!(cfg.bind.is_some());
        assert_eq!(held, route);
        t.stop().await;
    }
}

/// The adapter changes while the session is being started by someone else (the lock held):
/// stopping it waits for the start instead of giving up.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_session_that_starts_is_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let route = Arc::new(Mutex::new(mdm_engine::Route::Any));
    let host = a_host(dir.path(), route.clone());
    host.session(HashSet::new()).await.unwrap();
    let starting = host.cell.lock().await;
    *route.lock().unwrap() = mdm_engine::Route::Down {
        label: "Lab adapter".into(),
    };
    host.stop_now(&tokio::runtime::Handle::current());
    drop(starting);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while host.running.lock().unwrap().is_some() {
        assert!(std::time::Instant::now() < until, "still on the old route");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(host.session(HashSet::new()).await.is_err());
}

/// A magnet link's look-up ends with the session that asks it (the adapter changed), and goes on
/// with the next one: here there is none, the adapter being gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_up_ends_with_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let route = Arc::new(Mutex::new(mdm_engine::Route::Any));
    let host = a_host(dir.path(), route.clone());
    // A peer on this computer that never answers: the look-up has someone to wait for.
    let peer = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let src = mdm_torrent::Source::magnet(&format!(
        "magnet:?xt=urn:btih:5b4f0c3a9e1d27f86c0b3a4e9d1f2a7c6e8b0d14&x.pe={}",
        peer.local_addr().unwrap()
    ))
    .unwrap();
    let asking = {
        let host = host.clone();
        tokio::spawn(async move {
            let wait = std::time::Duration::from_secs(600);
            host.metadata(HashSet::new(), &src, wait, None).await
        })
    };
    let (_asked, _) = peer.accept().await.unwrap();
    *route.lock().unwrap() = mdm_engine::Route::Down {
        label: "Lab adapter".into(),
    };
    host.stop_now(&tokio::runtime::Handle::current());
    let res = tokio::time::timeout(std::time::Duration::from_secs(20), asking)
        .await
        .expect("the look-up ended with the session")
        .unwrap();
    let Err((why, late)) = res else {
        panic!("no peer had the file list");
    };
    assert!(!late);
    assert!(why.contains("Lab adapter"), "{why}");
}
