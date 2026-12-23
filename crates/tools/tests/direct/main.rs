//! A stream the browser loaded, downloaded by DDM itself with no yt-dlp (`mdm_tools::direct`),
//! against the lab server: HLS and DASH as the lab's players load them, and a streaming site as
//! people meet one (`/tube`: pieces on another host, named and typed as pictures, behind a
//! picture's header; the network gone for a while; a web page instead of a piece; addresses that
//! expire; a page and playlists that answer once; a key that answers once). Each ends in the
//! stream's bytes, in order, or says plainly why not with every piece kept.
//!
//! `MDM_TEST_FFMPEG` (an ffmpeg program) adds the checks that join a picture and its sound.

mod captions;
mod harness;
mod joined;
mod servers;

use harness::*;

/// A stream the lab's HLS player loads: its qualities read by DDM (its sound apart, as
/// `EXT-X-MEDIA`), and the one picked downloaded with no yt-dlp: the sound alone, and with
/// ffmpeg the 720p picture joined with it. Every request carries the page as its Referer, the
/// browser's User-Agent, and the cookie to the stream's own server.
#[test]
fn an_hls_stream_comes_down_with_no_yt_dlp() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let page = lab.url("/page?hls=1");
    let r = read(&rt, &lab.url("/hls/master.m3u8"), &page);
    assert_eq!(r.duration, Some(12.0));
    let heights: Vec<Option<u32>> = r.formats.iter().map(|f| f.height).collect();
    assert_eq!(heights, [None, Some(360), Some(720)]);
    assert!(
        r.formats.iter().all(|f| f.ext == "ts" || f.ext == "aac"),
        "{:?}",
        r.formats
    );
    // Without ffmpeg the pictures, whose sound is apart, aren't offered.
    let without: Vec<String> = r.choices(false).iter().map(|c| c.label.clone()).collect();
    assert_eq!(without, ["Audio only original AAC"]);
    let with: Vec<String> = r.choices(true).iter().map(|c| c.label.clone()).collect();
    assert_eq!(&with[..2], ["720p MP4", "360p MP4"]);
    assert!(r.joins("bv*[height=720]+ba/b[height=720]"));

    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &lab.url("/hls/master.m3u8"),
        &page,
        "ba",
        out.path().join("Lab talk.aac"),
        Some(r.clone()),
        None,
        2,
    );
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    // DDM's requests (the test's own come next).
    let segs = requests(&lab, "/hls/audio/seg0.ts");
    let audio: Vec<u8> = (0..3)
        .flat_map(|i| get(&rt, &lab.url(&format!("/hls/audio/seg{i}.ts"))))
        .collect();
    assert_eq!(
        std::fs::read(file).unwrap(),
        audio,
        "the sound's pieces, in order"
    );
    // TS pieces make a .ts, whatever the choice was named.
    assert_eq!(file.file_name().unwrap(), "Lab talk.ts");
    assert!(
        leftovers(out.path()).is_empty(),
        "{:?}",
        leftovers(out.path())
    );
    let log = log_of(&p);
    assert!(
        log.iter().any(|l| l.contains("Read by DDM itself")),
        "{log:?}"
    );
    assert!(
        !segs.is_empty()
            && segs
                .iter()
                .all(|e| e.referer.as_deref() == Some(page.as_str())
                    && e.user_agent.as_deref() == Some("LabBrowser/1.0")
                    && e.cookie.as_deref() == Some("sid=lab")),
        "{segs:?}"
    );

    if ffmpeg().is_some() {
        let out = tempfile::tempdir().unwrap();
        let job = start(
            &rt,
            &lab.url("/hls/master.m3u8"),
            &page,
            "bv*[height=720]+ba/b[height=720]",
            out.path().join("Lab talk.mp4"),
            Some(r),
            None,
            3,
        );
        let p = wait(&job, 60);
        let State::Done(file) = &p.state else {
            panic!("{:?}: {:?}", p.state, log_of(&p));
        };
        assert!(std::fs::metadata(file).unwrap().len() > 0);
        assert!(
            leftovers(out.path()).is_empty(),
            "{:?}",
            leftovers(out.path())
        );
        assert!(
            log_of(&p).iter().any(|l| l.contains("sound joined")),
            "{:?}",
            log_of(&p)
        );
    }
}

/// The person's own cookies for the stream's site (Options → Sites Logins) go with DDM's reading
/// of its playlists, after the browser's, which win over one of the same name.
#[test]
fn the_persons_own_cookies_go_with_the_playlists() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let page = lab.url("/page?hls=1");
    let own = |name: &str, value: &str| mdm_engine::cookies::Cookie {
        domain: "127.0.0.1".into(),
        subdomains: false,
        path: "/".into(),
        secure: false,
        expires: None,
        name: name.into(),
        value: value.into(),
    };
    let mut opts = engine(&rt, 4).opts;
    opts.cookies = Some(Arc::new(mdm_engine::cookies::Jar::new(vec![
        own("own", "1"),
        own("sid", "mine"),
    ])));
    let u = url::Url::parse(&lab.url("/hls/master.m3u8")).unwrap();
    rt.block_on(mdm_tools::direct::read(&u, &asked(&page), &opts))
        .unwrap();
    let seen = requests(&lab, "/hls/master.m3u8");
    assert!(
        !seen.is_empty()
            && seen
                .iter()
                .all(|e| e.cookie.as_deref() == Some("sid=lab; own=1")),
        "{seen:?}"
    );
}

/// The lab's DASH manifest: its pictures and sound read, the sound's pieces (its init section
/// first) downloaded and joined into an M4A.
#[test]
fn a_dash_stream_comes_down_with_no_yt_dlp() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let page = lab.url("/page?dash=1");
    let r = read(&rt, &lab.url("/dash/manifest.mpd"), &page);
    assert_eq!(r.duration, Some(12.0));
    let ids: Vec<&str> = r.formats.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["dash-audio", "dash-360p", "dash-720p"]);
    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &lab.url("/dash/manifest.mpd"),
        &page,
        "ba",
        out.path().join("Dash.m4a"),
        Some(r),
        None,
        2,
    );
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    let want: Vec<u8> = ["init.mp4", "seg1.m4s", "seg2.m4s", "seg3.m4s"]
        .iter()
        .flat_map(|f| get(&rt, &lab.url(&format!("/dash/audio/{f}"))))
        .collect();
    assert_eq!(std::fs::read(file).unwrap(), want);
    assert_eq!(file.file_name().unwrap(), "Dash.m4a");
    // A protected manifest isn't DDM's.
    let u = url::Url::parse(&lab.url("/dash/protected.mpd")).unwrap();
    assert_eq!(
        rt.block_on(mdm_tools::direct::read(
            &u,
            &asked(&page),
            &engine(&rt, 2).opts
        )),
        Err(mdm_tools::direct::Unread::Protected)
    );
}

/// A streaming site's stream: its pieces on another host (`localhost` for `127.0.0.1`), named
/// `s_<n>.jpg` and served as `image/jpeg` behind a real PNG's header, its manifest served as a
/// PNG: read and joined by their content into the stream's very bytes, with the page's origin
/// on the other host's requests. A web page served in place of a piece (200 OK) is never kept.
#[test]
fn pieces_disguised_as_pictures_are_taken_by_their_content() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "disguised";
    let q = "pieces=24&prefix=png&ext=jpg&bad=5&disguise=png";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.png?{q}"));
    let r = read(&rt, &manifest, &page);
    assert_eq!(r.formats.len(), 1);
    assert_eq!(r.formats[0].height, Some(720));
    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        out.path().join("Tube.mp4"),
        None,
        None,
        4,
    );
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(
        std::fs::read(file).unwrap(),
        plain_tube(&rt, &lab, id, 24),
        "the stream's bytes, in order: {:?}",
        log_of(&p)
    );
    assert_eq!(file.file_name().unwrap(), "Tube.ts");
    let pieces = requests(&lab, &format!("/tube/{id}/s_7.jpg"));
    let origin = url::Url::parse(&page)
        .unwrap()
        .origin()
        .ascii_serialization();
    assert!(
        pieces.iter().all(
            |e| e.host.as_deref().is_some_and(|h| h.starts_with("localhost"))
            && e.origin.as_deref() == Some(origin.as_str())
            && e.referer.as_deref() == Some(page.as_str())
            // The page's cookie stays with its own server.
            && e.cookie.is_none()
        ),
        "{pieces:?}"
    );
    // Piece 6 (s_5) was a web page first: asked again, and the stream holds no page.
    assert_eq!(requests(&lab, &format!("/tube/{id}/s_5.jpg")).len(), 2);
    assert!(
        !std::fs::read(file)
            .unwrap()
            .windows(13)
            .any(|w| w == b"Access denied")
    );
}

/// #owner: at piece 200 the network went ("error sending request"), and the whole download
/// failed. Now the pieces wait for it and go on, the others meanwhile: the lab drops every
/// piece's connection for 4 s from piece 10 on.
#[test]
fn the_network_gone_for_a_while_is_waited_for() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "outage";
    let q = "pieces=40&outage=10:4";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let out = tempfile::tempdir().unwrap();
    let began = Instant::now();
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        out.path().join("Outage.mp4"),
        None,
        None,
        4,
    );
    let p = wait(&job, 120);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert!(
        began.elapsed() >= Duration::from_secs(4),
        "it waited for the network"
    );
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 40));
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|l| l.contains("waiting for the network to come back")),
        "{log:?}"
    );
    assert!(
        log.iter().any(|l| l.contains("The network is back")),
        "{log:?}"
    );
    // Said when it went, not a line per piece or per try: once, or again after a piece asked
    // before it went came in meanwhile (the lab ends those whole), one per connection at most.
    let said = log
        .iter()
        .filter(|l| l.contains("waiting for the network"))
        .count();
    assert!((1..=4).contains(&said), "{log:?}");
}

/// A network cable between DDM and the lab, pulled out mid-download (every connection broken,
/// new ones refused: "error sending request") for three seconds, then put back: the pieces go on
/// where they were.
#[test]
fn a_cable_pulled_out_and_put_back() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let cable = rt.block_on(Cable::new(lab.addr()));
    let id = "cable";
    let q = "pieces=60&slow_ms=60&ext=ts";
    let page = cable.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = cable.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        out.path().join("Cable.mp4"),
        None,
        None,
        3,
    );
    // Some pieces in, then the cable out.
    let end = Instant::now() + Duration::from_secs(30);
    while job.progress().downloaded < 6 * 188 * 32 {
        assert!(Instant::now() < end, "no pieces came");
        std::thread::sleep(Duration::from_millis(20));
    }
    cable.pull();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        job.progress().state,
        State::Running,
        "{:?}",
        log_of(&job.progress())
    );
    rt.block_on(cable.plug());
    let p = wait(&job, 120);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 60));
}

/// The network down for longer than DDM waits: the pieces give up, saying so plainly
/// (`Failure::Network`), every piece kept for a resume.
#[test]
fn the_network_down_too_long_is_said_so() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let cable = rt.block_on(Cable::new(lab.addr()));
    let base = url::Url::parse(&cable.url("/tube/long/video.m3u8")).unwrap();
    let pieces: Vec<mdm_tools::pieces::Piece> = (0..20)
        .map(|i| mdm_tools::pieces::Piece {
            url: base
                .join(&format!("s_{i}.ts?pieces=20&ext=ts&slow_ms=50"))
                .unwrap(),
            range: None,
            key: None,
            ms: None,
        })
        .collect();
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("Long.ts");
    let shared = Arc::new(mdm_tools::pieces::Shared::default());
    let opts = engine(&rt, 2).opts;
    let task = rt.spawn(mdm_tools::pieces::download(mdm_tools::pieces::Job {
        pieces,
        path: path.clone(),
        headers: Default::default(),
        cookie_host: None,
        browser: None,
        opts,
        limiter: Arc::new(mdm_engine::limiter::Limiter::new(None)),
        cancel: Default::default(),
        shared: shared.clone(),
        relist: Arc::new(|| Err("no list".into())),
        reread: None,
        source: None,
        patience: Duration::from_secs(2),
        batch: mdm_tools::pieces::BATCH,
    }));
    let end = Instant::now() + Duration::from_secs(20);
    while shared.downloaded() == 0 {
        assert!(Instant::now() < end, "no pieces came");
        std::thread::sleep(Duration::from_millis(10));
    }
    cable.pull();
    let ended = rt.block_on(task).unwrap();
    assert!(
        matches!(&ended, mdm_tools::pieces::Ended::Network(e) if e.contains("no network for")),
        "{ended:?}"
    );
    assert!(
        mdm_tools::pieces::folder(&path).is_dir(),
        "the pieces are kept"
    );
    let kept = mdm_tools::pieces::saved_for(&path).expect("the list kept with them");
    assert_eq!(kept.pieces.len(), 20);
}

/// #owner: on Resume, DDM read the page again (a page that works once: 404) and failed. Now a
/// resume goes on with the stream it had, from the pieces on disk, with its key kept beside
/// them: the page, the playlists and the key, which all answer once, aren't asked again.
#[test]
fn a_resume_goes_on_with_the_stream_it_had() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "resume";
    let q = "pieces=30&slow_ms=80&manifest_once=1&aes=1&key_once=1&ext=png";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    // The page answered once (the browser's), and answers 404 from now on.
    let _ = get(&rt, &page);
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("Resume.mp4");
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        dest.clone(),
        None,
        None,
        2,
    );
    let end = Instant::now() + Duration::from_secs(30);
    while job.progress().downloaded < 8 * 188 * 32 {
        assert!(
            Instant::now() < end,
            "no pieces came: {:?}",
            log_of(&job.progress())
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    job.stop();
    let p = wait(&job, 30);
    assert_eq!(p.state, State::Stopped);
    let saved = p.saved.clone().expect("its streams kept for the download");
    // What the download list keeps on disk carries no cookie.
    let written = serde_json::to_string(&saved).unwrap();
    assert!(
        !written.to_ascii_lowercase().contains("cookie"),
        "{written}"
    );
    let manifests = requests(&lab, &format!("/tube/{id}/video.m3u8")).len();
    let keys = requests(&lab, &format!("/tube/{id}/key.bin")).len();
    // Going on: the kept streams, nothing read again (each would answer 404 or 403 now).
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        dest,
        None,
        Some(saved),
        2,
    );
    let p = wait(&job, 120);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 30));
    assert_eq!(
        requests(&lab, &format!("/tube/{id}/video.m3u8")).len(),
        manifests
    );
    assert_eq!(requests(&lab, &format!("/tube/{id}/key.bin")).len(), keys);
    assert_eq!(keys, 1, "the key asked once, for every piece");
    assert!(
        log_of(&p).iter().any(|l| l.contains("Resuming: ")),
        "{:?}",
        log_of(&p)
    );
}

/// The pieces' addresses expire and every way to new ones is gone (the playlists answered
/// once; no page to ask): the download says so plainly (`Failure::Expired`), its pieces kept.
#[test]
fn addresses_that_expire_for_good_are_said_so() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "expired";
    let q = "pieces=30&slow_ms=150&expire=1&manifest_once=1";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        out.path().join("Expired.mp4"),
        None,
        None,
        2,
    );
    let p = wait(&job, 60);
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
    assert_eq!(p.failure, Some(Failure::Expired), "{:?}", log_of(&p));
    let saved = p.saved.expect("kept");
    assert!(saved.begun(), "its pieces are kept");
}

/// The pieces' addresses expire, and the playlist read again gives new ones: the pieces go on.
#[test]
fn addresses_that_expire_are_asked_for_again() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "renewed";
    let q = "pieces=30&slow_ms=150&expire=1";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let out = tempfile::tempdir().unwrap();
    let job = start(
        &rt,
        &manifest,
        &page,
        "b[height=720]",
        out.path().join("Renewed.mp4"),
        None,
        None,
        2,
    );
    let p = wait(&job, 120);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 30));
    assert!(requests(&lab, &format!("/tube/{id}/video.m3u8")).len() >= 2);
}

/// A download of the tube stream `id` (720p) with the browser's context `asked`, into
/// `dir/<name>`.
fn tube_with(
    rt: &tokio::runtime::Runtime,
    manifest: &str,
    asked: Asked,
    dest: PathBuf,
) -> VideoJob {
    VideoJob::begin_direct(
        DirectStart {
            manifest: url::Url::parse(manifest).unwrap(),
            read: None,
            selector: "b[height=720]".into(),
            asked,
            saved: None,
            ffmpeg: None,
            page: None,
            engine: engine(rt, 3),
            expected: None,
            subs: Default::default(),
        },
        move || dest,
    )
}

/// The browser's cookie `name=value` for host `host` alone (`127.0.0.1`), as its jar keeps it.
fn host_cookie(host: &str, name: &str, value: &str) -> mdm_ipc::BrowserCookie {
    mdm_ipc::BrowserCookie {
        name: name.into(),
        value: value.into(),
        domain: host.into(),
        host_only: true,
        path: "/".into(),
        secure: false,
        expires: None,
    }
}

/// #owner (Boomplay): "the key: the server answered 403". The site's playlist is on a CDN's host,
/// its key on the site's own, behind its session (and a bot check's cookie): the key answers
/// only the page's Referer with the site's cookie. Each request now carries the cookies the
/// browser keeps for its own host (its jar): the key gets the site's, the CDN's playlist none.
/// With the cookie header alone (an older extension's, for the stream's own host), the key is
/// refused, said once and plainly (`Failure::KeyRefused`), never a line per piece.
#[test]
fn a_key_behind_the_site_s_session_gets_the_site_s_cookies() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "session-key";
    let q = "pieces=12&aes=1&split=1&key_cookie=1&ext=ts&once=0";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let page_host = url::Url::parse(&page)
        .unwrap()
        .host_str()
        .unwrap()
        .to_owned();
    let out = tempfile::tempdir().unwrap();
    let mut a = asked(&page);
    a.cookies = None;
    a.jar = vec![host_cookie(&page_host, "tubekey", "1")];
    let job = tube_with(&rt, &manifest, a, out.path().join("Song.mp4"));
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(
        std::fs::read(file).unwrap(),
        plain_tube(&rt, &lab, id, 12),
        "decrypted, in order: {:?}",
        log_of(&p)
    );
    let keys = requests(&lab, &format!("/tube/{id}/key.bin"));
    assert_eq!(keys.len(), 1, "one key for all the pieces: {keys:?}");
    assert_eq!(keys[0].cookie.as_deref(), Some("tubekey=1"));
    assert_eq!(keys[0].referer.as_deref(), Some(page.as_str()));
    // The CDN's playlist got no cookie of the site's.
    let playlists = requests(&lab, &format!("/tube/{id}/video.m3u8"));
    assert!(
        playlists.iter().all(|e| e.cookie.is_none()
            && e.host
                .as_deref()
                .is_some_and(|h| !h.starts_with(&page_host))),
        "{playlists:?}"
    );

    // The header alone, for the stream's own address (the CDN's): the key refused, said once.
    let id = "session-key-old";
    let q = "pieces=12&aes=1&split=1&key_cookie=1&ext=ts&once=0";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let job = tube_with(&rt, &manifest, asked(&page), out.path().join("Old.mp4"));
    let p = wait(&job, 60);
    assert!(matches!(p.state, State::Failed(_)), "{:?}", p.state);
    assert_eq!(p.failure, Some(Failure::KeyRefused), "{:?}", log_of(&p));
    let log = log_of(&p);
    let refusals = log.iter().filter(|l| l.contains("the key:")).count();
    assert!(
        refusals <= 2,
        "said once (and once after a fresh list): {log:?}"
    );
    assert!(
        log.iter()
            .any(|l| l.contains("answered 403") && l.contains("no cookie")),
        "what the refused key was asked with: {log:?}"
    );
}

/// A key no program gets (its server answers the page's own requests only): the extension hands
/// over the key the page got (`streamKeys`), and the pieces take it without asking.
#[test]
fn a_key_the_browser_handed_over_is_taken_without_asking() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let id = "browser-key";
    let q = "pieces=10&aes=1&key_refuse=1&ext=ts&once=0";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    // The key's address as the media playlist names it, and its bytes, as the page got them.
    let playlist =
        String::from_utf8(get(&rt, &lab.url(&format!("/tube/{id}/video.m3u8?{q}")))).unwrap();
    let key_url = playlist
        .lines()
        .find_map(|l| l.split("URI=\"").nth(1))
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_owned();
    assert_eq!(
        mdm_tools::pieces::give_keys(&[(key_url, hex::encode(mdm_labserver::tube::TUBE_KEY))]),
        1
    );
    let out = tempfile::tempdir().unwrap();
    let job = tube_with(&rt, &manifest, asked(&page), out.path().join("Given.mp4"));
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 10));
    assert!(requests(&lab, &format!("/tube/{id}/key.bin")).is_empty());
    assert!(
        log_of(&p).iter().any(|l| l.contains("the browser's")),
        "{:?}",
        log_of(&p)
    );
}

/// #owner (Boomplay, "the stream's key was refused"): a key that answers only its player's own
/// header, and once for each read of its playlist (the player read it and got the key). With the
/// playlists the page handed over, DDM's first ask is refused (the playlist not read since): it
/// reads the playlist again and asks again, with the player's header, before any piece's bytes
/// (none taken back), and the song comes down. Without the header: refused, said once, saying
/// what went.
#[test]
fn a_key_for_its_player_alone_after_its_playlist_is_asked_again() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (id, q) = ("player-key", "pieces=10&aes=1&key_player=1&ext=ts&once=0");
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let master = url::Url::parse(&lab.url(&format!("/tube/{id}/index.m3u8?{q}"))).unwrap();
    let master_text = String::from_utf8(get(&rt, master.as_str())).unwrap();
    let variant = master
        .join(master_text.lines().rfind(|l| !l.starts_with('#')).unwrap())
        .unwrap();
    let variant_text = String::from_utf8(get(&rt, variant.as_str())).unwrap();
    // The player's own ask, after its read: the one answer that read was good for.
    let key_url = variant_text
        .lines()
        .find_map(|l| l.split("URI=\"").nth(1))
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_owned();
    let got = rt.block_on(
        reqwest::Client::new()
            .get(&key_url)
            .header(mdm_labserver::tube::PLAYER_HEADER, "lab")
            .send(),
    );
    assert_eq!(got.unwrap().status(), 200);
    let given = |u: &url::Url, t: &str| (u.to_string(), String::new(), t.to_owned());
    let texts = [given(&master, &master_text), given(&variant, &variant_text)];
    assert_eq!(mdm_tools::direct::give_texts(&texts), 2);
    let mut a = asked(&page);
    a.sent = vec![mdm_ipc::BrowserHeader {
        name: "X-Tube-Player".into(),
        value: "lab".into(),
    }];
    a.sent_to = Some(master.origin().ascii_serialization());
    let p = wait(
        &tube_with(&rt, master.as_str(), a, out.path().join("Song.mp4")),
        60,
    );
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 10));
    let keys: Vec<u16> = requests(&lab, &format!("/tube/{id}/key.bin"))
        .iter()
        .map(|e| e.status)
        .collect();
    assert_eq!(
        keys,
        [200, 403, 200],
        "the player's, DDM's refused, DDM's after its read: {:?}",
        log_of(&p)
    );
    // No piece came before its key: none taken back, each asked once (DDM's: the browser's
    // agent; the plain copy above is the test's own).
    let ddm = |path: &str| -> Vec<LogEntry> {
        requests(&lab, path)
            .into_iter()
            .filter(|e| e.user_agent.as_deref() == Some("LabBrowser/1.0"))
            .collect()
    };
    let pieces = ddm(&format!("/tube/{id}/s_0.ts"));
    assert_eq!(pieces.len(), 1, "{pieces:?}");

    // Without the player's header: refused, said once, naming what went.
    let id = "player-key-none";
    let q = "pieces=10&aes=1&key_player=1&ext=ts&once=0";
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let p = wait(
        &tube_with(&rt, &manifest, asked(&page), out.path().join("None.mp4")),
        60,
    );
    assert_eq!(p.failure, Some(Failure::KeyRefused), "{:?}", log_of(&p));
    let log = log_of(&p);
    assert!(
        log.iter()
            .any(|l| l.contains("answered 403") && l.contains("no header of the player's")),
        "{log:?}"
    );
    assert!(
        ddm(&format!("/tube/{id}/s_0.ts")).is_empty(),
        "no piece asked for with its key refused"
    );
}

/// What a player loaded may be its stream (whatever its address: no `.m3u8` or `.mpd` in it,
/// served as text/plain or octet-stream, #171) or a plain file or a page: DDM reads the stream
/// itself, and knows a file or a page from its first bytes, never reading it whole, so yt-dlp is
/// asked about those at once.
#[test]
fn what_a_player_loaded_is_read_or_known_at_once() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let page = lab.url("/page?hls2=1");
    let hls = read(&rt, &lab.url("/hls2/playlist?id=lab"), &page);
    assert!(hls.formats.iter().any(|f| f.height == Some(720)));
    let dash = read(&rt, &lab.url("/dash2/manifest?id=lab"), &page);
    assert!(dash.formats.iter().any(|f| f.height == Some(720)));
    let not = |path: &str| {
        let u = url::Url::parse(&lab.url(path)).unwrap();
        rt.block_on(mdm_tools::direct::read(
            &u,
            &asked(&page),
            &engine(&rt, 4).opts,
        ))
    };
    let begun = Instant::now();
    assert_eq!(
        not("/gen/64M/film.mp4"),
        Err(mdm_tools::direct::Unread::NotOne)
    );
    assert_eq!(not("/page?hls=1"), Err(mdm_tools::direct::Unread::NotOne));
    assert_eq!(
        not("/hls2/config?id=lab"),
        Err(mdm_tools::direct::Unread::NotOne)
    );
    assert!(
        begun.elapsed() < Duration::from_secs(3),
        "{:?}",
        begun.elapsed()
    );
    // Known from its first bytes (read whole, it would have been "too big for a manifest", past
    // the 8 MB one may hold), the connection dropped then: never its 64 MB.
    let film = rt.block_on(async {
        for _ in 0..200 {
            if let Some(e) = requests(&lab, "/gen/64M/film.mp4").pop() {
                return e;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the film was never asked for: {:?}", lab.log());
    });
    assert!(film.bytes_sent < 16 << 20, "{} bytes sent", film.bytes_sent);
}

/// A stream behind a token the page's script sends (`Authorization`), and one whose playlists
/// answer once (the page had them): DDM repeats the headers the browser sent, to the address
/// they were sent to only (never the pieces' other host), and reads the playlists the page handed
/// over instead of asking again. Without them, the token's stream is refused (401).
#[test]
fn what_the_browser_sent_and_read_goes_with_the_stream() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let lab = rt.block_on(LabServer::start(Config::default())).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (id, q) = ("token", "pieces=8&aes=1&ext=ts&once=0&auth=lab42");
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let manifest = lab.url(&format!("/tube/{id}/index.m3u8?{q}"));
    let job = tube_with(&rt, &manifest, asked(&page), out.path().join("No.mp4"));
    assert!(matches!(wait(&job, 60).state, State::Failed(_)));
    let refused = requests(&lab, &format!("/tube/{id}/index.m3u8"));
    assert!(refused.iter().all(|e| e.status == 401), "{refused:?}");
    let mut a = asked(&page);
    a.sent = vec![mdm_ipc::BrowserHeader {
        name: "Authorization".into(),
        value: "Bearer lab42".into(),
    }];
    a.sent_to = Some(
        url::Url::parse(&manifest)
            .unwrap()
            .origin()
            .ascii_serialization(),
    );
    let p = wait(
        &tube_with(&rt, &manifest, a, out.path().join("Token.mp4")),
        60,
    );
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 8));
    let key = requests(&lab, &format!("/tube/{id}/key.bin"));
    assert!(
        key.iter()
            .all(|e| e.status == 200 && e.authorization.is_some())
    );
    let pieces = requests(&lab, &format!("/tube/{id}/s_3.ts"));
    assert!(!pieces.is_empty() && pieces.iter().all(|e| e.authorization.is_none()));

    // The playlists answered once, to the page: read from what it handed over.
    let (id, q) = ("handed", "pieces=8&ext=ts&once=0&manifest_once=1");
    let page = lab.url(&format!("/tube/_stream?id={id}&{q}"));
    let master = url::Url::parse(&lab.url(&format!("/tube/{id}/index.m3u8?{q}"))).unwrap();
    let master_text = String::from_utf8(get(&rt, master.as_str())).unwrap();
    let variant = master
        .join(master_text.lines().rfind(|l| !l.starts_with('#')).unwrap())
        .unwrap();
    let variant_text = String::from_utf8(get(&rt, variant.as_str())).unwrap();
    let given = |u: &url::Url, t: &str| (u.to_string(), String::new(), t.to_owned());
    let texts = [given(&master, &master_text), given(&variant, &variant_text)];
    assert_eq!(mdm_tools::direct::give_texts(&texts), 2);
    let job = tube_with(
        &rt,
        master.as_str(),
        asked(&page),
        out.path().join("Once.mp4"),
    );
    let p = wait(&job, 60);
    let State::Done(file) = &p.state else {
        panic!("{:?}: {:?}", p.state, log_of(&p));
    };
    assert_eq!(std::fs::read(file).unwrap(), plain_tube(&rt, &lab, id, 8));
    assert_eq!(requests(&lab, &format!("/tube/{id}/index.m3u8")).len(), 1);
    assert_eq!(requests(&lab, &format!("/tube/{id}/video.m3u8")).len(), 1);
}

/// A network cable between DDM and the lab server: a proxy on a port of its own that can be
/// pulled out (every connection through it broken at once, new ones refused) and put back.
struct Cable {
    addr: SocketAddr,
    to: SocketAddr,
    inner: Arc<Mutex<Plugged>>,
}

#[derive(Default)]
struct Plugged {
    accept: Option<JoinHandle<()>>,
    pipes: Vec<JoinHandle<()>>,
}

impl Cable {
    async fn new(to: SocketAddr) -> Cable {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let cable = Cable {
            addr,
            to,
            inner: Default::default(),
        };
        cable.serve(listener);
        cable
    }

    fn serve(&self, listener: TcpListener) {
        let (to, inner) = (self.to, self.inner.clone());
        let pipes = self.inner.clone();
        let accept = tokio::spawn(async move {
            loop {
                let Ok((mut client, _)) = listener.accept().await else {
                    return;
                };
                let pipe = tokio::spawn(async move {
                    if let Ok(mut server) = TcpStream::connect(to).await {
                        let _ = copy_bidirectional(&mut client, &mut server).await;
                    }
                });
                pipes.lock().unwrap().pipes.push(pipe);
            }
        });
        inner.lock().unwrap().accept = Some(accept);
    }

    fn pull(&self) {
        let mut p = self.inner.lock().unwrap();
        if let Some(a) = p.accept.take() {
            a.abort();
        }
        for pipe in p.pipes.drain(..) {
            pipe.abort();
        }
    }

    async fn plug(&self) {
        let until = Instant::now() + Duration::from_secs(5);
        let listener = loop {
            match TcpListener::bind(self.addr).await {
                Ok(l) => break l,
                Err(_) if Instant::now() < until => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => panic!("the cable's port can't be taken again: {e}"),
            }
        };
        self.serve(listener);
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }
}
