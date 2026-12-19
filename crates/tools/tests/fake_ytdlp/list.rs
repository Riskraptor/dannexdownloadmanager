//! Lists of videos (#69): told from a video, listed whole as they come, stopped part-way.

use super::*;

/// #69: a list is told from a video, listed whole as it comes (thousands, in order), a channel a
/// page at a time, and a listing stops when asked, ending yt-dlp.
pub(super) fn list_checks(me: &Path) {
    use mdm_tools::playlist::{Listing, PAGE};
    use mdm_tools::resolve::{Looked, look_up};
    let tools = tempfile::tempdir().unwrap();
    let exe = fake_in(me, tools.path());
    let none = Default::default();
    let wait = |l: &Listing| {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let p = l.progress();
            if p.done {
                return p;
            }
            assert!(Instant::now() < end, "still listing: {p:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };

    match look_up(&exe, "https://list.example/playlist/6000", &none).unwrap() {
        Looked::List(l) => assert_eq!((l.title.as_str(), l.total), ("A fake playlist", Some(6000))),
        Looked::Video(_) => panic!("a playlist taken for a video"),
    }
    assert!(matches!(
        look_up(&exe, "https://video.example/talk", &none).unwrap(),
        Looked::Video(_)
    ));

    // #352: cookies that leave yt-dlp nothing to offer: the same page without them.
    let page = "https://cookies.example/none";
    let cookies = mdm_tools::proc::FromBrowser {
        cookies: Some("LOGIN_INFO=l; SAPISID=s".into()),
        ..Default::default()
    };
    assert!(matches!(
        look_up(&exe, page, &cookies).unwrap(),
        Looked::Video(_)
    ));
    let (args, _file) = cookies.args(page).unwrap();
    let out =
        mdm_tools::proc::look_up(&exe, &["-J".to_owned()], page, Duration::from_secs(30)).unwrap();
    assert!(
        out.without_cookies.is_none(),
        "no cookies, so nothing to retry"
    );
    let first = ["-J".to_owned()]
        .into_iter()
        .chain(args)
        .collect::<Vec<_>>();
    let out = mdm_tools::proc::look_up(&exe, &first, page, Duration::from_secs(30)).unwrap();
    use mdm_tools::proc::Cookieless;
    assert_eq!(
        out.without_cookies,
        Some(Cookieless::NoFormat),
        "the second look-up, without them"
    );
    // Refused with them, or not readable: once more without them too.
    for (page, why) in [
        ("robots", Cookieless::Refused),
        ("refused", Cookieless::Refused),
        ("unreadable", Cookieless::Unreadable),
    ] {
        let page = format!("https://cookies.example/{page}");
        let out = mdm_tools::proc::look_up(&exe, &first, &page, Duration::from_secs(30)).unwrap();
        assert_eq!(out.without_cookies, Some(why), "{page}");
    }

    // Six thousand, whole: all of them, in order, the private ones marked.
    let t = Instant::now();
    let l = Listing::start(&exe, "https://list.example/playlist/6000", &none, 1, None).unwrap();
    let p = wait(&l);
    let all = l.entries_from(0);
    assert_eq!((all.len(), p.total, p.error), (6000, Some(6000), None));
    assert!(all.iter().enumerate().all(|(i, e)| e.index == i as u64 + 1));
    assert!(all[6].unavailable && !all[7].unavailable);
    assert_eq!(l.entries_from(5990).len(), 10);
    println!("fake_ytdlp: 6000 listed in {:?}", t.elapsed());

    // A channel (no size said): a page, then the next from where it stopped, then the end.
    let url = "https://list.example/channel/120";
    let l = Listing::start(&exe, url, &none, 1, Some(PAGE)).unwrap();
    let p = wait(&l);
    assert_eq!((l.entries_from(0).len(), p.total), (PAGE as usize, None));
    let l = Listing::start(&exe, url, &none, 101, Some(150)).unwrap();
    wait(&l);
    let last = l.entries_from(0);
    assert_eq!((last.len(), last[0].index), (20, 101));

    // The site stops answering part-way: what was listed stays, and why it stopped is told;
    // listed again from the next one, it goes on to the end.
    let url = "https://list.example/playlist/300?fail=121";
    let l = Listing::start(&exe, url, &none, 1, None).unwrap();
    let p = wait(&l);
    assert_eq!(l.entries_from(0).len(), 120);
    assert!(p.error.as_deref().unwrap_or("").contains("429"), "{p:?}");
    let l = Listing::start(&exe, url, &none, 121, None).unwrap();
    let p = wait(&l);
    let rest = l.entries_from(0);
    assert_eq!((rest.len(), rest[0].index, p.error), (180, 121, None));

    // A page that came without its videos: the helper only warns and ends well, and why the
    // list stops there is told all the same.
    let url = "https://list.example/playlist/300?lost=121";
    let l = Listing::start(&exe, url, &none, 1, None).unwrap();
    let p = wait(&l);
    assert_eq!((l.entries_from(0).len(), p.total), (120, Some(300)));
    let why = p.error.as_deref().unwrap_or("");
    assert!(why.contains("Incomplete data received. Giving up"), "{p:?}");
    let l = Listing::start(&exe, url, &none, 121, None).unwrap();
    assert_eq!((wait(&l).error, l.entries_from(0).len()), (None, 180));
    // Videos the site counts but keeps to itself: the list's own end, nothing broke off; nor did
    // it when the pages asked for were all there.
    let l = Listing::start(
        &exe,
        "https://list.example/playlist/300?hidden=299",
        &none,
        1,
        None,
    );
    let l = l.unwrap();
    let p = wait(&l);
    assert_eq!(
        (l.entries_from(0).len(), p.total, p.error),
        (298, Some(300), None)
    );
    let l = Listing::start(&exe, url, &none, 1, Some(120)).unwrap();
    assert_eq!((wait(&l).error, l.entries_from(0).len()), (None, 120));

    // Stopped part-way: what was listed stays, and it's done at once.
    let l = Listing::start(&exe, "https://list.example/playlist/20000", &none, 1, None).unwrap();
    while l.progress().listed < 150 {
        std::thread::sleep(Duration::from_millis(10));
    }
    l.cancel();
    let p = l.progress();
    let kept = l.entries_from(0).len();
    assert!(p.done && (150..20000).contains(&kept), "{p:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        l.entries_from(0).len(),
        kept,
        "nothing listed after the stop"
    );
    channel_checks(&exe);
}

/// A channel says which lists of videos it has, whichever of them its address names; its
/// playlists are told from videos, and each one's size is asked after.
fn channel_checks(exe: &Path) {
    use mdm_tools::lists::{Tab, channel};
    use mdm_tools::playlist::{Counts, Listing};
    use mdm_tools::resolve::{Looked, look_up};
    let none = Default::default();
    let page = "https://www.youtube.com/@ddm-fake/shorts";
    let Looked::List(l) = look_up(exe, page, &none).unwrap() else {
        panic!("a channel taken for a video");
    };
    assert_eq!(l.channel.as_deref(), Some("A fake channel"));
    assert_eq!(l.channel_id.as_deref(), Some("UC0123456789abcdefghijkl"));
    assert_eq!((l.tabs, l.total), (vec![Tab::Videos, Tab::Shorts], None));

    let playlists = channel(&page.parse().unwrap()).unwrap().playlists();
    let l = Listing::start(exe, &playlists, &none, 1, None).unwrap();
    while !l.progress().done {
        std::thread::sleep(Duration::from_millis(20));
    }
    let all = l.entries_from(0);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|e| e.list), "{all:?}");
    assert_eq!(
        (all[1].index, all[1].title.as_str()),
        (2, "The second course")
    );

    let pages = all.iter().map(|e| e.url.clone()).enumerate().collect();
    let counts = Counts::start(exe, &none, pages, || {});
    let mut came = Vec::new();
    let end = Instant::now() + Duration::from_secs(30);
    while came.len() < 2 {
        assert!(Instant::now() < end, "never counted: {came:?}");
        came.extend(counts.take());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(came, [(0, Some(6)), (1, Some(40))]);
}
