use serde_json::json;

use super::*;

const POST: &str = "https://x.com/someone/status/1800000000000000000";

/// gallery-dl's `-j` for a post of two photos and a video, as its X reader lists one.
fn gallery_mixed() -> Vec<u8> {
    json!([
        [2, {"author": {"name": "someone", "nick": "Some One"}, "content": "Two pictures and a clip #space https://t.co/x"}],
        [3, "https://pbs.example/media/a.jpg?name=orig", {"extension": "jpg", "num": 1, "count": 3,
            "_http_headers": {"Referer": "https://x.com/"}}],
        [3, "https://video.example/b.mp4", {"extension": "mp4", "num": 2, "count": 3}],
        [3, "https://pbs.example/media/c.png?name=orig", {"extension": "png", "num": 3, "count": 3}],
    ])
    .to_string()
    .into_bytes()
}

#[test]
fn gallery_dls_list_gives_each_file_in_order() {
    let f = files_of(&gallery_mixed());
    assert_eq!(f.items.len(), 3);
    assert_eq!(f.author.as_deref(), Some("someone"));
    assert_eq!(
        f.title.as_deref(),
        Some("Two pictures and a clip #space https://t.co/x")
    );
    let kinds: Vec<_> = f
        .items
        .iter()
        .map(|i| (i.kind, i.how, i.ext.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (Kind::Photo, How::File, "jpg"),
            (Kind::Video, How::File, "mp4"),
            (Kind::Photo, How::File, "png"),
        ]
    );
    assert_eq!(f.items[0].header("referer"), Some("https://x.com/"));
    // A photo is its own small picture.
    assert_eq!(
        f.items[0].thumbnail.as_deref(),
        Some("https://pbs.example/media/a.jpg?name=orig")
    );
}

#[test]
fn gallery_dls_errors_videos_for_ytdlp_and_odd_lines() {
    let f = files_of(
        json!([
            [3, "ytdl:https://www.tiktok.com/@a/video/1", {"extension": "mp4", "title": "clip"}],
            [3, "text:hello", {"extension": "txt"}],
            [6, "https://imgur.com/a/elsewhere", {}],
            [6, "ytdl:https://youtu.be/abc", {}],
            [3, "https://i.example/no-ext", {}],
            [3, "https://i.example/same.jpg", {"extension": "jpg"}],
            [3, "https://i.example/same.jpg", {"extension": "jpg"}],
            [-1, {"error": "AuthorizationError", "message": "Login required"}],
            "not a message",
        ])
        .to_string()
        .as_bytes(),
    );
    let got: Vec<_> = f
        .items
        .iter()
        .map(|i| (i.kind, i.how, i.url.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (Kind::Video, How::Video, "https://www.tiktok.com/@a/video/1"),
            (Kind::Video, How::Video, "https://youtu.be/abc"),
            (Kind::Photo, How::File, "https://i.example/no-ext"),
            (Kind::Photo, How::File, "https://i.example/same.jpg"),
        ]
    );
    // A file without a type in its address or metadata: a picture's.
    assert_eq!(f.items[2].ext, "jpg");
    assert_eq!(f.errors, ["AuthorizationError: Login required"]);
    assert!(needs_sign_in(&f.errors[0]));
    // Not JSON, or not a list: nothing.
    assert_eq!(files_of(b"oops"), Files::default());
    assert_eq!(files_of(b"{}"), Files::default());
}

/// yt-dlp's `-J --flat-playlist` for a post of several videos: a list, each entry looked up on
/// its own later (by its own page, else by its place in the post).
#[test]
fn ytdlps_list_gives_each_video_its_page() {
    let v = videos_of(
        POST,
        json!({
            "_type": "playlist", "title": "someone - clips", "uploader": "Some One",
            "entries": [
                {"id": "1", "title": "first", "webpage_url": POST, "duration": 12.5,
                 "thumbnail": "https://t.example/1.jpg", "filesize_approx": 1000},
                {"id": "2", "title": "second", "webpage_url": format!("{POST}?s=20"),
                 "filesize": 2000, "playlist_index": 2},
                {"_type": "url", "url": "https://www.facebook.com/watch/?v=42", "title": "own"},
                {"id": "4", "title": "[Private video]"},
                null,
            ]
        })
        .to_string()
        .as_bytes(),
    );
    assert_eq!(v.author.as_deref(), Some("Some One"));
    let pages: Vec<_> = v.items.iter().map(|i| i.url.as_str()).collect();
    assert_eq!(
        pages,
        [
            format!("{POST}#ddm-item=1").as_str(),
            format!("{POST}#ddm-item=2").as_str(),
            "https://www.facebook.com/watch/?v=42",
        ]
    );
    assert!(
        v.items
            .iter()
            .all(|i| i.kind == Kind::Video && i.how == How::Video)
    );
    assert_eq!((v.items[0].size, v.items[0].approx), (Some(1000), true));
    assert_eq!((v.items[1].size, v.items[1].approx), (Some(2000), false));
    assert_eq!(v.items[0].duration, Some(12.5));
    assert_eq!(
        v.items[0].thumbnail.as_deref(),
        Some("https://t.example/1.jpg")
    );
}

#[test]
fn ytdlps_one_video_is_the_post_itself() {
    let v = videos_of(
        POST,
        json!({"id": "1", "title": "a clip", "uploader": "Some One",
               "formats": [{"format_id": "hd", "url": "https://v.example/1.mp4"}]})
        .to_string()
        .as_bytes(),
    );
    assert_eq!(v.items.len(), 1);
    assert_eq!(v.items[0].url, POST);
    assert_eq!(v.title.as_deref(), Some("a clip"));
    // Nothing yt-dlp can download: no video.
    assert!(
        videos_of(
            POST,
            json!({"id": "1", "title": "words"}).to_string().as_bytes()
        )
        .items
        .is_empty()
    );
    assert!(videos_of(POST, b"not json").items.is_empty());
}

fn video(url: &str) -> Item {
    Item::video(url)
}

#[test]
fn merged_in_the_posts_order_with_ytdlps_videos() {
    let files = files_of(&gallery_mixed()).items;
    // As many videos as gallery-dl's: each takes its place.
    let m = merge(files.clone(), vec![video(POST)]);
    let got: Vec<_> = m.iter().map(|i| (i.kind, i.how)).collect();
    assert_eq!(
        got,
        [
            (Kind::Photo, How::File),
            (Kind::Video, How::Video),
            (Kind::Photo, How::File)
        ]
    );
    assert_eq!(m[1].url, POST);
    // yt-dlp found others: the photos, then its videos.
    let two = vec![video(&item_page(POST, 1)), video(&item_page(POST, 2))];
    let m = merge(files.clone(), two);
    let got: Vec<_> = m.iter().map(|i| (i.kind, i.how)).collect();
    assert_eq!(
        got,
        [
            (Kind::Photo, How::File),
            (Kind::Photo, How::File),
            (Kind::Video, How::Video),
            (Kind::Video, How::Video)
        ]
    );
    // yt-dlp found none: gallery-dl's list as it is (its video downloads as a file).
    let m = merge(files.clone(), Vec::new());
    assert_eq!(m, files);
    // Only yt-dlp: its videos.
    let m = merge(Vec::new(), vec![video(POST)]);
    assert_eq!(m.len(), 1);
    // Each address once.
    let m = merge(Vec::new(), vec![video(POST), video(POST)]);
    assert_eq!(m.len(), 1);
}

#[test]
fn the_app_chooses_by_what_was_found() {
    let mut post = Post {
        page: POST.into(),
        ..Default::default()
    };
    assert_eq!(post.choice(), Choice::Nothing);
    post.items = vec![video(POST)];
    assert!(matches!(post.choice(), Choice::OneVideo(i) if i.url == POST));
    post.items = vec![Item::photo("https://i.example/a.jpg", "jpg")];
    assert!(matches!(post.choice(), Choice::OneFile(i) if i.ext == "jpg"));
    // A video only gallery-dl read, as a file: Download File Info, as any file.
    let mut file_video = Item::photo("https://v.example/a.mp4", "mp4");
    file_video.kind = Kind::Video;
    post.items = vec![file_video];
    assert!(matches!(post.choice(), Choice::OneFile(_)));
    post.items = files_of(&gallery_mixed()).items;
    assert_eq!(post.choice(), Choice::Several);
    assert_eq!(post.counts(), (2, 1));
}

#[test]
fn files_are_named_after_the_post() {
    let mut post = Post {
        page: POST.into(),
        author: Some("Some One".into()),
        title: Some("Two pictures and a clip #space https://t.co/x\nsecond line".into()),
        items: files_of(&gallery_mixed()).items,
        ..Default::default()
    };
    assert_eq!(post.name(), "Some One - Two pictures and a clip");
    assert_eq!(
        post.file_name(0),
        "Some One - Two pictures and a clip-1.jpg"
    );
    assert_eq!(
        post.file_name(1),
        "Some One - Two pictures and a clip-2.mp4"
    );
    // Numbered from a place given (a post added in turns), or not at all.
    assert_eq!(
        post.file_name_at(2, Some(7)),
        "Some One - Two pictures and a clip-7.png"
    );
    assert_eq!(
        post.file_name_at(0, None),
        "Some One - Two pictures and a clip.jpg"
    );
    // Without words: who and the day, else who; without either: the site and the day, the
    // address's id only when nothing else names it.
    post.title = None;
    assert_eq!(post.name(), "Some One");
    post.date = Some("2026-12-03".into());
    assert_eq!(post.name(), "Some One 2026-12-03");
    post.author = None;
    assert_eq!(post.name(), "x.com 2026-12-03");
    post.date = None;
    assert_eq!(post.name(), "x.com - 1800000000000000000");
    post.page = "https://www.facebook.com/photo/?fbid=123&set=a.456".into();
    assert_eq!(post.name(), "facebook.com - 123");
    // One item: no place in the name.
    post.items.truncate(1);
    assert_eq!(post.file_name(0), "facebook.com - 123.jpg");
    // Never a name a system refuses, never too long.
    post.author = Some("a/b:c".into());
    post.title = Some("x".repeat(300));
    let name = post.name();
    assert!(!name.contains(['/', ':']), "{name}");
    assert!(name.chars().count() < 100, "{name}");
}

#[test]
fn a_posts_video_is_marked_by_its_place() {
    let p = item_page("https://x.com/a/status/1#frag", 3);
    assert_eq!(p, "https://x.com/a/status/1#ddm-item=3");
    assert_eq!(split_item(&p), ("https://x.com/a/status/1", Some(3)));
    for plain in [
        "https://x.com/a/status/1",
        "https://x.com/a/status/1#ddm-item=0",
        "https://x.com/a/status/1#ddm-item=x",
        "https://x.com/a/status/1#top",
    ] {
        assert_eq!(split_item(plain), (plain, None));
    }
    // yt-dlp's list of that one video is the video.
    let list = json!({"_type": "playlist", "entries": [null, {"id": "v3", "formats": []}]});
    assert_eq!(only_item(list), json!({"id": "v3", "formats": []}));
    let one = json!({"id": "v"});
    assert_eq!(only_item(one.clone()), one);
    let bytes =
        serde_json::to_vec(&json!({"_type": "playlist", "entries": [{"id": "v3"}]})).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&only_item_json(&p, bytes.clone())).unwrap(),
        json!({"id": "v3"})
    );
    // An address without the mark: yt-dlp's answer as it is.
    assert_eq!(
        only_item_json("https://x.com/a/status/1", bytes.clone()),
        bytes
    );
}

/// The mark reaches yt-dlp as `--playlist-items`, never as part of the address.
#[test]
fn a_marked_page_is_given_to_ytdlp_as_the_post_and_its_place() {
    let cmd = proc::ytdlp(
        Path::new("yt-dlp"),
        &[],
        &["-J".into()],
        &item_page(POST, 2),
    )
    .unwrap();
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let at = args.iter().position(|a| a == "--playlist-items").unwrap();
    assert_eq!(args[at + 1], "2");
    assert_eq!(args.last().map(String::as_str), Some(POST));
    assert!(!args.iter().any(|a| a.contains("ddm-item")));
}

#[test]
fn sign_in_words() {
    for yes in [
        "ERROR: [Instagram] abc: Requested content is not available, rate-limit reached or login required",
        "AuthorizationError: Login required",
        "This video is only available for registered users. Use --cookies-from-browser",
        "This post is private",
    ] {
        assert!(needs_sign_in(yes), "{yes}");
    }
    assert!(!needs_sign_in("HTTP Error 404: Not Found"));
}

/// Why a post gave nothing, from what its helpers failed with: a sign-in first, a site that
/// said no for now before one that says there's no such post, a helper that ran out of time,
/// any other failure, else a post with nothing in it.
#[test]
fn why_a_post_gave_nothing() {
    let with = |errors: &[&str]| Post {
        page: POST.into(),
        errors: errors.iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    };
    let signed = Post {
        sign_in: true,
        ..with(&["HTTP Error 404: Not Found"])
    };
    assert_eq!(signed.why_nothing(), WhyNothing::SignIn);
    for gone in [
        "yt-dlp failed: ERROR: [facebook] 1234: HTTP Error 404: Not Found",
        "HttpError: '404 Not Found' for 'https://www.instagram.com/p/DAbc/'",
        "This post is unavailable",
        "ERROR: [TikTok] 7300: Video not available, status code 10204: the video has been removed",
    ] {
        assert_eq!(with(&[gone]).why_nothing(), WhyNothing::Removed, "{gone}");
    }
    for no in [
        "HTTP Error 429: Too Many Requests",
        "HttpError: '403 Forbidden' for 'https://x.com/i/api/graphql'",
        "HTTP Error 503: Service Unavailable",
    ] {
        assert_eq!(with(&[no]).why_nothing(), WhyNothing::Refused, "{no}");
    }
    assert_eq!(
        with(&["gallery-dl took too long and was stopped"]).why_nothing(),
        WhyNothing::Timeout
    );
    assert_eq!(
        with(&["could not start gallery-dl: access denied"]).why_nothing(),
        WhyNothing::Failed
    );
    assert_eq!(with(&[]).why_nothing(), WhyNothing::Empty);
    // An id with 404 in it is no "not found".
    assert_eq!(
        with(&["ERROR: [Instagram] DAbc404xyz: Unable to extract shared data"]).why_nothing(),
        WhyNothing::Failed
    );
}

#[test]
fn first_words_of_a_caption() {
    assert_eq!(first_words("\n  Hello world  \nmore"), "Hello world");
    assert_eq!(first_words("#tag only https://a.b/c"), "only");
    let long = "word ".repeat(40);
    let w = first_words(&long);
    assert!(w.chars().count() <= 60 && w.ends_with("word"), "{w}");
}

#[test]
fn share_links_are_followed_first() {
    for yes in [
        "https://www.facebook.com/share/p/1AbC/",
        "https://m.facebook.com/share/v/1AbC/",
        "https://www.facebook.com/share/1AbC",
        "https://fb.watch/abc/",
        "https://www.reddit.com/r/space/s/AbCd",
        "https://pin.it/abc",
        "https://vm.tiktok.com/ZMabc/",
        "https://www.tiktok.com/t/ZTabc/",
        "https://t.co/abc",
    ] {
        assert!(is_share_link(yes), "{yes}");
    }
    for no in [
        "https://www.facebook.com/NASA/posts/1",
        "https://www.reddit.com/r/space/comments/abc/",
        "https://x.com/a/status/1",
        "not an address",
    ] {
        assert!(!is_share_link(no), "{no}");
    }
    let page = r#"<html><head><meta property="og:url" content="https://www.facebook.com/NASA/posts/pfbid0a?x=1&amp;y=2" /><link rel="canonical" href="https://other.example/"></head>"#;
    assert_eq!(
        named_in(page).as_deref(),
        Some("https://www.facebook.com/NASA/posts/pfbid0a?x=1&y=2")
    );
    let canon = r#"<link rel='canonical' href='https://www.reddit.com/r/space/comments/abc/t/'>"#;
    assert_eq!(
        named_in(canon).as_deref(),
        Some("https://www.reddit.com/r/space/comments/abc/t/")
    );
    assert_eq!(named_in("<p>no address here</p>"), None);
}

#[test]
fn a_slideshows_sound_is_an_item_of_its_own() {
    let f = files_of(
        json!([
            [3, "https://p.example/1.jpeg", {"extension": "jpeg", "post_text": "Slides"}],
            [3, "https://v.example/music.mp3", {"extension": "mp3"}],
        ])
        .to_string()
        .as_bytes(),
    );
    assert_eq!(f.title.as_deref(), Some("Slides"));
    assert_eq!(f.items[1].kind, Kind::Audio);
    assert_eq!(f.items[1].how, How::File);
    // yt-dlp found no video: the sound is the slideshow's own, kept.
    let items = merge(f.items, Vec::new());
    assert_eq!(items.len(), 2);
    let post = Post {
        items,
        ..Default::default()
    };
    assert_eq!(post.counts(), (1, 0));
}

/// A Facebook video as gallery-dl lists it, its picture and its sound as two files: yt-dlp's one
/// video takes the picture's place, the sound is left out (yt-dlp joins it to the picture).
#[test]
fn a_videos_own_sound_is_no_item_of_its_own() {
    let page = "https://www.facebook.com/someone/videos/1/";
    let f = files_of(
        json!([
            [3, "https://video.example/v.mp4", {"extension": "mp4"}],
            [3, "https://video.example/a.mp4", {"extension": "m4a"}],
        ])
        .to_string()
        .as_bytes(),
    );
    let items = merge(f.items, vec![Item::video(page)]);
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].kind, items[0].how), (Kind::Video, How::Video));
    assert_eq!(items[0].url, page);
}

/// Facebook's titles as yt-dlp gives them: the count before the words and the page's name after
/// them left out; a title that is only the id gives way to the caption, then to who posted it and
/// the day; nothing at all leaves the name to the app (never the id).
#[test]
fn a_facebook_video_is_named_after_its_words() {
    let watch = "https://www.facebook.com/watch/?v=1459196862990387";
    let info = json!({
        "id": "1459196862990387",
        "title": "141K views \u{b7} 12K reactions | May God change your Audience! - Apostle Joshua Selman | Flaming Channel",
        "fulltitle": "141K views \u{b7} 12K reactions | May God change your Audience! - Apostle Joshua Selman | Flaming Channel",
        "description": "May God change your Audience! - Apostle Joshua Selman",
        "uploader": "Flaming Channel",
        "upload_date": "20261128",
        "webpage_url": watch,
    });
    assert_eq!(
        video_name(&info).as_deref(),
        Some("May God change your Audience! - Apostle Joshua Selman")
    );
    let bare = json!({
        "id": "1459196862990387", "title": "1459196862990387",
        "description": "Sunset over Lake Victoria\nmore words", "uploader": "Flaming Channel",
        "webpage_url": watch,
    });
    assert_eq!(
        video_name(&bare).as_deref(),
        Some("Sunset over Lake Victoria")
    );
    let only_who = json!({
        "id": "1459196862990387", "title": "Facebook", "uploader": "Flaming Channel",
        "upload_date": "20261128", "webpage_url": watch,
    });
    assert_eq!(
        video_name(&only_who).as_deref(),
        Some("Flaming Channel 2026-11-28")
    );
    let nothing =
        json!({"id": "1459196862990387", "title": "1459196862990387", "webpage_url": watch});
    assert_eq!(video_name(&nothing), None);
    // A post's words through the same rules.
    let v = videos_of(watch, info.to_string().as_bytes());
    assert_eq!(
        v.title.as_deref(),
        Some("May God change your Audience! - Apostle Joshua Selman")
    );
    assert_eq!(v.date.as_deref(), Some("2026-11-28"));
}

#[test]
fn titles_lose_what_isnt_their_own_words() {
    let fb = Some("https://www.facebook.com/someone/posts/1");
    for (raw, up, want) in [
        (
            "3.2M views \u{b7} 41K reactions | Rain on the roof | Night Sounds",
            Some("Night Sounds"),
            Some("Rain on the roof"),
        ),
        (
            "Rain on the roof | Facebook",
            None,
            Some("Rain on the roof"),
        ),
        ("Rain Rain on the roof", None, Some("Rain on the roof")),
        ("What? A: \"film\"", None, Some("What A - 'film'")),
        ("Photos", None, None),
        ("Timeline photos", None, None),
        ("Post by nightsky", None, None),
        ("1459196862990387", None, None),
        ("(3) Facebook", None, None),
        ("12K views", None, None),
        // A title that is its uploader's name alone stays a title.
        ("Night Sounds", Some("Night Sounds"), Some("Night Sounds")),
    ] {
        assert_eq!(clean_title(raw, up, fb).as_deref(), want, "{raw}");
    }
    let long = "word ".repeat(40);
    let t = clean_title(&long, None, None).unwrap();
    assert!(t.chars().count() <= NAME_MAX && t.ends_with("word"), "{t}");
}

/// An album's title read before a photo's caption (Facebook: "Photos") gives way to it; who and
/// the day are kept.
#[test]
fn a_captions_words_beat_an_albums_title() {
    let f = files_of(
        json!([
            [2, {"title": "Photos", "username": "NASA", "subcategory": "photo"}],
            [3, "https://scontent.example/1.png", {"extension": "png", "title": "Photos",
                "caption": "Hello and goodbye, Europa Clipper!\n\nToday it flies by", "date": "2026-12-03 21:05:57"}],
        ])
        .to_string()
        .as_bytes(),
    );
    assert_eq!(
        f.title.as_deref(),
        Some("Hello and goodbye, Europa Clipper!\n\nToday it flies by")
    );
    assert_eq!(f.date.as_deref(), Some("2026-12-03"));
    let post = Post {
        page: "https://www.facebook.com/photo.php?fbid=1".into(),
        author: f.author.clone(),
        title: f.title.clone(),
        date: f.date.clone(),
        items: f.items,
        ..Default::default()
    };
    assert_eq!(post.name(), "NASA - Hello and goodbye, Europa Clipper!");
}

#[test]
fn a_shares_tracking_comes_off_the_posts_address() {
    assert_eq!(
        tidy(
            "https://www.facebook.com/61586313732061/posts/122159867835210457/?rdid=HoBIVyz0&share_url=https%3A%2F%2Fwww.facebook.com%2Fshare%2F19stg7QUQU%2F"
        ),
        "https://www.facebook.com/61586313732061/posts/122159867835210457/"
    );
    assert_eq!(
        tidy("https://www.facebook.com/photo.php?fbid=1&set=a.2&mibextid=xyz"),
        "https://www.facebook.com/photo.php?fbid=1&set=a.2"
    );
    assert_eq!(
        tidy("https://www.instagram.com/p/DAbc/?igsh=abc"),
        "https://www.instagram.com/p/DAbc/"
    );
    assert_eq!(tidy("https://x.com/a/status/1"), "https://x.com/a/status/1");
    assert_eq!(day_of("20261128").as_deref(), Some("2026-11-28"));
    assert_eq!(
        day_of("2026-12-03T21:05:57Z").as_deref(),
        Some("2026-12-03")
    );
    assert_eq!(day_of("yesterday"), None);
}

/// A share link followed as a browser navigating to it asks (a navigation's headers: without
/// them, a server like Facebook's answers 400), one redirect at a time, the first address that is
/// no share link taken without asking for it, its tracking off; else asked as a plain program.
#[test]
fn a_share_link_leads_to_its_post_as_a_browser_is_led() {
    use std::io::{BufRead, BufReader, Write};
    // A server like Facebook's: `/share/a` → 400 for a browser without a navigation's headers,
    // else the post; `/share/plain` → 400 to every browser, the post
    // to a program; the post itself is never to be asked for.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked_post = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = asked_post.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push(line.to_ascii_lowercase());
            }
            let path = head
                .first()
                .and_then(|l| l.split(' ').nth(1))
                .unwrap_or("")
                .to_owned();
            let browser = head.iter().any(|l| l.starts_with("user-agent: mozilla"));
            let navigates = head
                .iter()
                .any(|l| l.starts_with("sec-fetch-mode: navigate"));
            let (status, location) = match path.as_str() {
                "/share/a" if browser && !navigates => ("400 Bad Request", None),
                "/share/a" => (
                    "302 Found",
                    Some(format!(
                        "http://127.0.0.1:{port}/someone/posts/123/?rdid=x&share_url=y"
                    )),
                ),
                "/share/plain" if browser => ("400 Bad Request", None),
                "/share/plain" => ("302 Found", Some("/someone/posts/456".to_owned())),
                "/share/login" => ("302 Found", Some("/login/?next=x".to_owned())),
                _ => {
                    seen.store(true, std::sync::atomic::Ordering::SeqCst);
                    ("200 OK", None)
                }
            };
            let loc = location
                .map(|l| format!("Location: {l}\r\n"))
                .unwrap_or_default();
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\n{loc}Content-Length: 0\r\nConnection: close\r\n\r\n"
            );
        }
    });
    let base = format!("http://127.0.0.1:{port}");
    assert_eq!(
        expand(&format!("{base}/share/a"), None).as_deref(),
        Some(format!("{base}/someone/posts/123/").as_str())
    );
    assert_eq!(
        expand(&format!("{base}/share/plain"), None).as_deref(),
        Some(format!("{base}/someone/posts/456").as_str())
    );
    assert_eq!(expand(&format!("{base}/share/login"), None), None);
    assert!(
        !asked_post.load(std::sync::atomic::Ordering::SeqCst),
        "the post itself was asked for"
    );
}

#[test]
fn instagram_and_short_facebook_links_are_share_links() {
    for yes in [
        "https://www.instagram.com/share/reel/BAbc123/",
        "https://www.instagram.com/share/p/BAbc123/",
        "https://fb.me/abc",
    ] {
        assert!(is_share_link(yes), "{yes}");
    }
    assert!(!is_share_link("https://www.instagram.com/p/DAbc/"));
    assert!(!is_share_link("https://www.facebook.com/share"));
}
