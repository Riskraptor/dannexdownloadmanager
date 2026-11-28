use super::*;
use serde_json::json;

#[test]
fn yt_dlp_names_each_stream_of_a_merge() {
    let out = Path::new("/v/Big Buck.mp4");
    assert_eq!(
        stream_path(out, "mp4", "399", "mp4"),
        Path::new("/v/Big Buck.f399.mp4")
    );
    assert_eq!(
        stream_path(out, "mp4", "251", "webm"),
        Path::new("/v/Big Buck.f251.webm")
    );
    // A stem with dots of its own keeps them.
    assert_eq!(
        stream_path(Path::new("/v/a.b.c.mkv"), "mkv", "hls-720p", "mp4"),
        Path::new("/v/a.b.c.fhls-720p.mp4")
    );
}

#[test]
fn cookies_lose_their_attributes() {
    assert_eq!(
        cookie_header("a=1; Domain=.example.com; Path=/; Secure; Expires=1794448205; b=x=y")
            .as_deref(),
        Some("a=1; b=x=y")
    );
    assert_eq!(cookie_header("Domain=.x; Path=/"), None);
    assert_eq!(cookie_header(""), None);
}

/// yt-dlp quotes a value a cookie token can't hold, as Python's SimpleCookie does; the site
/// set it unquoted, and only that is the value it knows (TikTok's video servers answered 403
/// to `tt_chain_token="…"`, 206 to the same value bare).
#[test]
fn cookies_lose_the_quotes_yt_dlp_wrote_them_with() {
    // TikTok's, as yt-dlp 2026.11.23 wrote them for a video's format.
    let tiktok = "ttwid=1%7C4tAbC%7C1795792458; Domain=.tiktok.com; Path=/; Secure; \
                      Expires=1826896458; tt_csrf_token=gwAxK2-x; Domain=.tiktok.com; Path=/; \
                      Secure; tt_chain_token=\"v5Cl3QJ13d8jIRxiQ+w==\"; Domain=.tiktok.com; \
                      Path=/; Secure; Expires=1811344458";
    assert_eq!(
        cookie_header(tiktok).as_deref(),
        Some(
            "ttwid=1%7C4tAbC%7C1795792458; tt_csrf_token=gwAxK2-x; tt_chain_token=v5Cl3QJ13d8jIRxiQ+w=="
        )
    );
    // Python's escapes: a quote and a backslash after a backslash, other bytes in octal (a
    // comma, a semicolon, é as Latin-1); a backslash before anything else drops.
    assert_eq!(
        cookie_header(r#"a="x\"y\\z\054w\073v\351"; Path=/"#).as_deref(),
        Some("a=x\"y\\z,w;v\u{e9}")
    );
    assert_eq!(cookie_header(r#"a="\q\8""#).as_deref(), Some("a=q8"));
    // Not quoted (one quote, or none): as it is.
    assert_eq!(
        cookie_header(r#"a="x; b=y""#).as_deref(),
        Some("a=\"x; b=y\"")
    );
    assert_eq!(cookie_header(r#"a=""#).as_deref(), Some("a=\""));
    assert_eq!(cookie_header(r#"a="""#).as_deref(), Some("a="));
    // A format's headers: its cookies bare.
    let f = json!({"url": "https://v16-webapp-prime.tiktok.com/video/tos/x/", "http_headers": {"Referer": "https://www.tiktok.com/"},
                   "cookies": "tt_chain_token=\"k/w==\"; Domain=.tiktok.com; Path=/"});
    assert!(headers_of(&f).contains(&("Cookie".into(), "tt_chain_token=k/w==".into())));
}

fn youtube() -> Value {
    json!({
        "id": "aqz-KE-bpKQ", "ext": "mp4", "format_id": "399+258",
        "filename": "/v/Big Buck.mp4", "is_live": false,
        "requested_formats": [
            {"format_id": "399", "ext": "mp4", "protocol": "https", "filesize": 124386876,
             "url": "https://rr2---sn-a.googlevideo.com/videoplayback?itag=399",
             "http_headers": {"User-Agent": "UA/1", "Accept": "*/*"},
             "downloader_options": {"http_chunk_size": 10485760}},
            {"format_id": "258", "ext": "m4a", "protocol": "https", "filesize_approx": 30767602,
             "url": "https://rr2---sn-a.googlevideo.com/videoplayback?itag=258",
             "http_headers": {"User-Agent": "UA/1"},
             "cookies": "SID=s; Domain=.googlevideo.com; Path=/"}
        ]
    })
}

#[test]
fn a_merged_choice_is_its_streams_one_after_another() {
    let p = plan(&youtube()).unwrap();
    assert_eq!(p.output, Path::new("/v/Big Buck.mp4"));
    assert_eq!(p.streams.len(), 2);
    let (v, a) = (&p.streams[0], &p.streams[1]);
    assert_eq!(v.format_id, "399");
    assert_eq!(v.path, Path::new("/v/Big Buck.f399.mp4"));
    assert_eq!((v.size, v.exact), (Some(124386876), true));
    assert_eq!(
        v.kind,
        Kind::File {
            chunk: Some(10485760)
        }
    );
    assert!(v.headers.contains(&("User-Agent".into(), "UA/1".into())));
    assert_eq!(a.path, Path::new("/v/Big Buck.f258.m4a"));
    assert_eq!((a.size, a.exact), (Some(30767602), false));
    assert_eq!(a.kind, Kind::File { chunk: None });
    assert!(a.headers.contains(&("Cookie".into(), "SID=s".into())));
    assert_eq!(p.total(), Some(124386876 + 30767602));
    let again = stream_of(format_of(&youtube(), "258").unwrap()).unwrap();
    assert!(again.url.as_str().ends_with("itag=258"));
    assert!(again.headers.iter().any(|(k, _)| k == "Cookie"));
    assert!(format_of(&youtube(), "137").is_none());
}

#[test]
fn a_choice_of_one_format_is_one_stream_at_the_file() {
    let one = json!({
        "format_id": "18", "ext": "mp4", "protocol": "https", "filename": "/v/Talk.mp4",
        "url": "https://upload.example/talk.mp4", "filesize": 1000
    });
    let p = plan(&one).unwrap();
    assert_eq!(p.streams.len(), 1);
    assert_eq!(p.streams[0].path, Path::new("/v/Talk.mp4"));
    assert_eq!(p.streams[0].kind, Kind::File { chunk: None });
    // No protocol said: the address's.
    let mut bare = one.clone();
    bare.as_object_mut().unwrap().remove("protocol");
    assert!(plan(&bare).is_ok());
}

#[test]
fn what_stays_with_yt_dlp() {
    let with = |key: &str, v: Value| {
        let mut f = youtube();
        f["requested_formats"][1][key] = v;
        plan(&f)
    };
    assert_eq!(
        with("protocol", json!("http_dash_segments")),
        Err(Helper::Pieces("http_dash_segments".into())),
        "DASH without its pieces listed"
    );
    assert_eq!(
        with("fragments", json!([{"url": "a"}])),
        Err(Helper::Pieces("https".into()))
    );
    assert_eq!(
        with("protocol", json!("f4m")),
        Err(Helper::Pieces("f4m".into()))
    );
    let mut aes = youtube();
    aes["requested_formats"][1]["protocol"] = json!("m3u8_native");
    aes["requested_formats"][1]["hls_aes"] = json!({"key": "00"});
    assert_eq!(plan(&aes), Err(Helper::Pieces("m3u8_native".into())));
    assert_eq!(
        with("protocol", json!("rtmp")),
        Err(Helper::Protocol("rtmp".into()))
    );
    assert_eq!(with("has_drm", json!(true)), Err(Helper::Protected));
    assert_eq!(with("url", json!("ftp://x/y")), Err(Helper::NoAddress));
    let mut live = youtube();
    live["is_live"] = json!(true);
    assert_eq!(plan(&live), Err(Helper::Live));
    let mut live = youtube();
    live["live_status"] = json!("is_live");
    assert_eq!(plan(&live), Err(Helper::Live));
    let mut unnamed = youtube();
    unnamed.as_object_mut().unwrap().remove("filename");
    assert_eq!(plan(&unnamed), Err(Helper::NoAddress));
}

/// #769: HLS and DASH streams are the engine's, in pieces.
#[test]
fn streams_in_pieces_are_the_engines() {
    let mut f = youtube();
    f["requested_formats"][0]["protocol"] = json!("m3u8_native");
    f["requested_formats"][0]["url"] = json!("https://cdn.example/v/index.m3u8");
    f["requested_formats"][0]["extra_param_to_segment_url"] = json!("tok=1");
    f["requested_formats"][1]["protocol"] = json!("http_dash_segments");
    f["requested_formats"][1]["fragment_base_url"] = json!("https://cdn.example/a/");
    f["requested_formats"][1]["fragments"] = json!([{"path": "init.mp4"}, {"path": "s1.m4s"}]);
    f["requested_formats"][1]
        .as_object_mut()
        .unwrap()
        .remove("url");
    let p = plan(&f).unwrap();
    assert_eq!(
        p.streams[0].kind,
        Kind::Hls {
            extra: Some("tok=1".into()),
            extra_key: None
        }
    );
    let Kind::Dash(pieces) = &p.streams[1].kind else {
        panic!("{:?}", p.streams[1].kind)
    };
    assert_eq!(pieces.len(), 2);
    assert_eq!(p.streams[1].url.as_str(), "https://cdn.example/a/init.mp4");
}

#[test]
fn the_segment_map_runs_through_every_stream() {
    let sizes = [Some(100), Some(50)];
    // The video under way, half of its first half in.
    let now = [
        SegmentView {
            start: 0,
            cursor: 25,
            end: 50,
        },
        SegmentView {
            start: 50,
            cursor: 60,
            end: 100,
        },
    ];
    let map = segments(&sizes, 0, &now);
    assert_eq!(map.len(), 3);
    assert_eq!(
        map[2],
        SegmentView {
            start: 100,
            cursor: 100,
            end: 150
        }
    );
    // The sound under way: the video whole before it.
    let map = segments(&sizes, 1, &now[..1]);
    assert_eq!(
        map[0],
        SegmentView {
            start: 0,
            cursor: 100,
            end: 100
        }
    );
    assert_eq!(
        map[1],
        SegmentView {
            start: 100,
            cursor: 125,
            end: 150
        }
    );
}
