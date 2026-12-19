use super::sent_referrer;

#[test]
fn referrers_as_browsers_send_them() {
    let url = |u: &str| url::Url::parse(u).unwrap();
    let page = "https://shop.test/orders/123?tab=2#top";
    assert_eq!(
        sent_referrer(&url("https://shop.test/invoice.pdf"), page).as_deref(),
        Some("https://shop.test/orders/123?tab=2"),
        "same site: the whole address, no fragment"
    );
    assert_eq!(
        sent_referrer(&url("https://cdn.test/a.zip"), page).as_deref(),
        Some("https://shop.test/"),
        "another site: the origin only"
    );
    assert_eq!(
        sent_referrer(&url("http://plain.test/a.zip"), page),
        None,
        "https to http: none"
    );
    assert_eq!(
        sent_referrer(&url("https://x.test/a"), "javascript:void(0)"),
        None
    );
}

/// What the browser's own request carried goes with its download's requests where it can't
/// follow a redirect to another server (an Authorization, the page's Origin; never a site's token
/// header), never over a login of DDM's own, never the browser's own headers; a player's stream
/// keeps them all for its own origin, a page none.
#[test]
fn the_browsers_request_headers_go_with_what_they_were_sent_for() {
    use super::{add_browser_headers, ipc};
    let h = |n: &str, v: &str| ipc::BrowserHeader {
        name: n.into(),
        value: v.into(),
    };
    let given = [
        h("Authorization", "Bearer page"),
        h("X-Token", "t"),
        h("Origin", "https://site.test"),
        h("Host", "cdn.test"),
        h("Range", "bytes=0-"),
    ];
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::AUTHORIZATION, "Basic own".parse().unwrap());
    add_browser_headers(&mut headers, &given);
    assert_eq!(headers["authorization"], "Basic own", "Sites Logins' own");
    assert!(
        !headers.contains_key("x-token"),
        "it would follow a redirect"
    );
    assert_eq!(headers["origin"], "https://site.test");
    let mut fresh = reqwest::header::HeaderMap::new();
    add_browser_headers(&mut fresh, &given);
    assert_eq!(
        fresh["authorization"], "Bearer page",
        "the browser's own sign-in"
    );
    assert!(!headers.contains_key("host") && !headers.contains_key("range"));
    // The quality menu's look-up of a player's stream: kept for that stream; of a page, none.
    let cmd = ipc::Command {
        headers: given.to_vec(),
        ..Default::default()
    };
    let stream = ipc::VideoLookup {
        address: "https://cdn.test/v/master.m3u8".into(),
        stream: true,
        ..Default::default()
    };
    let context = crate::videolookup::context_of(&stream, &cmd);
    assert_eq!(context.headers.len(), 5);
    let b = crate::videodlg::from_browser(&context);
    assert_eq!(
        b.headers_for.as_deref(),
        Some("https://cdn.test/v/master.m3u8")
    );
    let asked = mdm_tools::direct::Asked::of(&b);
    assert_eq!(asked.sent.len(), 3, "the browser's own headers left out");
    let page = ipc::VideoLookup {
        address: "https://site.test/watch?v=1".into(),
        ..Default::default()
    };
    let context = crate::videolookup::context_of(&page, &cmd);
    assert!(context.headers.is_empty());
    assert!(
        crate::videodlg::from_browser(&context)
            .headers_for
            .is_none()
    );
}

#[test]
fn a_drive_players_button_downloads_the_file() {
    use super::{drive_file_behind_player, ipc};
    let page = "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view";
    let cmd = |video: &str, referer: Option<&str>| ipc::Command {
        video_page: Some(video.to_owned()),
        referer: referer.map(str::to_owned),
        ..Default::default()
    };
    assert_eq!(
        drive_file_behind_player(&cmd(page, None)).as_deref(),
        Some(page)
    );
    let stream = "https://abc.c.drive.google.com/videoplayback?id=1";
    assert_eq!(
        drive_file_behind_player(&cmd(stream, Some(page))).as_deref(),
        Some(page)
    );
    // Another site's video, even when reached from a Drive page, stays a video.
    assert_eq!(
        drive_file_behind_player(&cmd("https://www.youtube.com/watch?v=x", Some(page))),
        None
    );
    let folder = "https://drive.google.com/drive/folders/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu";
    assert_eq!(drive_file_behind_player(&cmd(folder, None)), None);
    // A video played in a shared folder: the player's address names its file, or its stream's.
    let player = "https://youtube.googleapis.com/embed/?ps=docs&docid=1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu&partnerid=30";
    let stream = "https://rr1---sn-x.c.drive.google.com/videoplayback?expire=1&driveid=1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu&itag=22";
    for (video, from) in [
        (player, Some(folder)),
        (stream, Some(player)),
        (stream, Some(folder)),
        (
            "https://rr1---sn-x.googlevideo.com/videoplayback?id=2",
            Some(player),
        ),
    ] {
        assert_eq!(
            drive_file_behind_player(&cmd(video, from)).as_deref(),
            Some(page),
            "{video}"
        );
    }
    assert_eq!(
        drive_file_behind_player(&cmd(&format!("{player}&resourcekey=0-abc"), None)).as_deref(),
        Some(&*format!("{page}?resourcekey=0-abc"))
    );
    // The same word on another site's address says nothing; nor does one that is no file's name.
    for other in [
        "https://tube.test/embed/?docid=1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu",
        "https://youtube.googleapis.com/embed/?docid=short",
        "https://youtube.googleapis.com/embed/?docid=../../../drive/folders/1s52ek_4YTDRt",
    ] {
        assert_eq!(drive_file_behind_player(&cmd(other, Some(folder))), None);
    }
}

/// The quality menu leaves a Drive file's player to the window's click (the file itself),
/// and everything to it in a run without a window.
#[test]
fn the_quality_menu_leaves_drive_and_headless_to_the_window() {
    use super::{ipc, menu_needs_window};
    let page = "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view";
    let look = |address: &str, referer: Option<&str>| ipc::Command {
        video_lookup: Some(ipc::VideoLookup {
            address: address.to_owned(),
            ..Default::default()
        }),
        referer: referer.map(str::to_owned),
        startup: true,
        ..Default::default()
    };
    assert!(menu_needs_window(&look(page, None), false));
    let stream = "https://abc.c.drive.google.com/videoplayback?id=1";
    assert!(menu_needs_window(&look(stream, Some(page)), false));
    let video = look("https://www.youtube.com/watch?v=x", Some(page));
    assert!(!menu_needs_window(&video, false));
    assert!(menu_needs_window(&video, true), "no window to show it");
    assert!(menu_needs_window(&look("file:///C:/v.mp4", None), false));
    assert!(menu_needs_window(&look("", None), false));
    let poll = ipc::Command {
        video_poll: Some("abc".into()),
        ..Default::default()
    };
    assert!(!menu_needs_window(&poll, false));
    assert!(menu_needs_window(&poll, true));
}
