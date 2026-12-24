#[test]
fn a_title_that_is_only_the_address() {
    let hash =
        "SFp1NUcrZFRkRUVrUWlqM3paMitkakJIUW9JSFhOeEZkd0ZMNEc5UHpnZm5hRkY4Vis5MjlJU00xdDVqTk1vaw";
    let page = format!("https://cdn.example/v/{hash}.mp4?sig=1");
    assert!(named_after_address(hash, &page));
    assert!(!named_after_address("A real title", &page));
    assert!(!named_after_address("watch", "not an address"));
    assert!(named_after_address(
        "my clip",
        "https://x.example/my%20clip.mp4"
    ));
}

use super::*;

/// Wikimedia Commons' transcodes say a negative size (#769's Commons check): read as none,
/// not as a page with no video.
#[test]
fn a_negative_size_is_no_size() {
    let page = br#"{"title": "Clip", "duration": 10.0, "formats": [
            {"format_id": "2", "ext": "webm", "height": 480, "vcodec": "vp9", "acodec": "opus",
             "filesize_approx": -79319, "tbr": 1218},
            {"format_id": "source", "ext": "webm", "filesize": 2964839055}]}"#;
    let v = parse(page).expect("a video");
    assert_eq!(v.formats.len(), 2);
    assert_ne!(v.formats[0].size, Some(0));
    assert_eq!(v.formats[1].size, Some(2964839055));
}

/// A field with an odd value is unknown, and the rest of the page is read all the same.
#[test]
fn one_odd_value_never_loses_the_page() {
    let page = br#"{"title": "Clip", "direct": null, "duration": "long", "language": 7,
            "subtitles": [], "is_live": "no", "formats": [
            {"format_id": "1", "ext": "mp4", "height": "tall", "fps": null, "tbr": {}},
            {"ext": "mp4"}, 5,
            {"format_id": "2", "ext": "mp4", "height": 720, "filesize": 1e300}]}"#;
    let v = parse(page).expect("a video");
    assert!(!v.direct && !v.live && v.duration.is_none());
    let ids: Vec<&str> = v.formats.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["1", "2"]);
    assert_eq!((v.formats[1].height, v.formats[1].size), (Some(720), None));
}

/// The address of a video's own file: that one file is offered, also when the address is a
/// program's on the server.
#[test]
fn a_files_own_address_is_offered() {
    let page = br#"{"title": "Clip", "direct": true, "ext": "unknown_video", "format_id": "0",
            "url": "https://a.test/play.php?id=1", "filesize": 5000, "formats": []}"#;
    let v = parse(page).expect("a video");
    let c = choices(&v, false);
    assert_eq!(c.len(), 1);
    assert_eq!(
        (c[0].label.as_str(), c[0].selector.as_str(), c[0].size),
        ("MP4", "0", Some(5000))
    );
    // A page with nothing to download has no format of its own.
    let none = br#"{"title": "Clip", "ext": "mp4", "format_id": "0", "formats": []}"#;
    assert!(parse(none).expect("a page").formats.is_empty());
}

#[test]
fn a_streams_variants_by_bitrate() {
    let fmt = |id: &str, tbr: f64| Format {
        id: id.into(),
        ext: "mp4".into(),
        width: None,
        height: None,
        fps: None,
        video: true,
        audio: true,
        size: None,
        exact: false,
        tbr: Some(tbr),
        hls: false,
        channels: None,
        vcodec: None,
        acodec: None,
        hdr: false,
        language: None,
    };
    let v = Video {
        title: "t".into(),
        duration: None,
        formats: vec![
            fmt("hls-640", 640.0),
            fmt("hls-1280", 1280.0),
            fmt("hls-1280b", 1280.0),
        ],
        subtitles: Vec::new(),
        automatic: Vec::new(),
        language: None,
        direct: false,
        generic: false,
        chapters: 0,
        live: false,
    };
    let labels: Vec<String> = choices(&v, true)
        .into_iter()
        .map(|c| c.label)
        .filter(|l| !l.starts_with("Audio only"))
        .collect();
    assert_eq!(
        labels,
        ["MP4 1280 kbps", "MP4 640 kbps"],
        "best first, twins once"
    );
}

const SAMPLE: &str = r#"{
        "title": "A talk", "duration": 61.5,
        "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 1000000},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 5000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1", "acodec": "none", "filesize": 20000000},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1", "acodec": "none", "filesize_approx": 60000000}
        ]}"#;

/// An HLS master playlist as yt-dlp reads it (checked with yt-dlp 2026.10.26): each variant's
/// bitrate and the duration, no size; sized as bitrate × duration. A live one stays unsized.
#[test]
fn hls_variants_are_sized_from_their_bitrate() {
    const HLS: &str = r#"{"title": "master", "duration": 600, "formats": [
            {"format_id": "800", "ext": "mp4", "height": 360, "tbr": 800.0, "protocol": "m3u8_native"},
            {"format_id": "2500", "ext": "mp4", "height": 720, "tbr": 2500.0, "protocol": "m3u8_native"}]}"#;
    let v = parse(HLS.as_bytes()).unwrap();
    let sizes: Vec<_> = choices(&v, true)
        .into_iter()
        .filter(|c| !c.label.starts_with("Audio only"))
        .map(|c| (c.label, c.size))
        .collect();
    assert_eq!(
        sizes,
        [
            ("720p MP4".to_owned(), Some(187_500_000)),
            ("360p MP4".to_owned(), Some(60_000_000))
        ]
    );
    let live = HLS.replace(r#""duration": 600, "#, "");
    let v = parse(live.as_bytes()).unwrap();
    assert!(v.formats.iter().all(|f| f.size.is_none()), "live: no size");
    // A broadcast going on now, as yt-dlp says it either way; one only scheduled, or over, isn't.
    assert!(!v.live);
    for (said, live) in [
        (r#""is_live": true, "#, true),
        (r#""live_status": "is_live", "#, true),
        (r#""live_status": "is_upcoming", "#, false),
        (r#""is_live": false, "live_status": "was_live", "#, false),
    ] {
        let page = HLS.replace(r#""duration": 600, "#, said);
        assert_eq!(parse(page.as_bytes()).unwrap().live, live, "{said}");
    }
    // A size yt-dlp gives wins over the estimate.
    let given = HLS.replace(r#""tbr": 800.0"#, r#""tbr": 800.0, "filesize": 123"#);
    let v = parse(given.as_bytes()).unwrap();
    assert_eq!(v.formats[0].size, Some(123));
    // A plain file's size is its server's to say (#320), never estimated.
    let direct = HLS.replace(
        r#""duration": 600, "#,
        r#""duration": 600, "direct": true, "#,
    );
    assert!(parse(direct.as_bytes()).unwrap().needs_size());
}

#[test]
fn choices_with_and_without_merging() {
    let v = parse(SAMPLE.as_bytes()).unwrap();
    assert_eq!(v.title, "A talk");
    let merged = choices(&v, true);
    let labels: Vec<&str> = merged.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "1080p 60fps MP4",
            "720p MP4",
            "360p MP4",
            "Audio only original M4A",
            "Audio only MP3 VBR",
            "Audio only MP3 320 kbps",
            "Audio only MP3 256 kbps",
            "Audio only MP3 192 kbps",
            "Audio only MP3 128 kbps",
            "Audio only OPUS",
            "Audio only FLAC",
        ]
    );
    // Opus from M4A is encoded (160 kbit/s); FLAC about 900 kbit/s (61.5 s).
    let opus = &merged[merged.len() - 2];
    assert_eq!((opus.selector.as_str(), opus.size), (OPUS, Some(1_230_000)));
    let flac = &merged[merged.len() - 1];
    assert_eq!((flac.selector.as_str(), flac.size), (FLAC, Some(6_918_750)));
    assert_eq!(merged[0].size, Some(61_000_000), "video + best audio");
    // MP3 (#32): converted from the best sound, sized from the duration (61.5 s).
    let mp3 = &merged[5];
    assert_eq!(
        (mp3.selector.as_str(), mp3.ext.as_str()),
        ("mp3:320", "mp3")
    );
    assert_eq!(mp3.size, Some(2_460_000));
    // Without ffmpeg only the format that has both survives, and no MP3 (it converts).
    let plain = choices(&v, false);
    let labels: Vec<&str> = plain.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["360p MP4", "Audio only original M4A"]);
    assert_eq!(plain[0].selector, "b[height=360]");
    // What each one is, for the browser's menu: the same resolution, merged or not.
    let keys: Vec<Option<String>> = merged.iter().map(Choice::key).collect();
    let want = [
        "v1080", "v720", "v360", "audio", "mp3-0", "mp3-320", "mp3-256", "mp3-192", "mp3-128",
        "opus", "flac",
    ];
    assert_eq!(keys, want.map(|k| Some(k.to_owned())));
    assert_eq!(plain[0].key().as_deref(), Some("v360"));
    // A format by its ID, or a selector DDM never makes: nothing to match.
    let by = |selector: &str| Choice {
        label: String::new(),
        selector: selector.into(),
        ext: String::new(),
        size: None,
        approx: false,
    };
    for other in [
        "hls-1280",
        "mp4",
        "mp3:64",
        "b[height=x]",
        "bv*[height=]+ba",
    ] {
        assert_eq!(by(other).key(), None, "{other}");
    }
}

/// #2: each choice is sized as the formats yt-dlp downloads for its selector, the last of its
/// list (worst first): a part of Big Buck Bunny's real look-up (yt-dlp 2026.11.23, in its
/// order). Its 1080p comes as AV1 (399, 124 MB) and Opus (251), where the largest 1080p
/// (H.264, 299: 258 MB) and the largest sound (140-drc) made the old size four times that.
#[test]
fn a_choice_is_sized_as_yt_dlp_downloads_it() {
    let json = r#"{"title": "BBB", "duration": 635, "formats": [
            {"format_id": "sb0", "ext": "mhtml", "vcodec": "none", "acodec": "none"},
            {"format_id": "233", "ext": "mp4", "vcodec": "none", "protocol": "m3u8_native"},
            {"format_id": "140-drc", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10271496, "protocol": "https"},
            {"format_id": "251-drc", "ext": "webm", "vcodec": "none", "acodec": "opus", "filesize": 10258925, "protocol": "https"},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10271496, "protocol": "https"},
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "filesize": 10202210, "protocol": "https"},
            {"format_id": "312", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1.64002A", "acodec": "none", "tbr": 9000, "protocol": "m3u8_native"},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1.64002A", "acodec": "none", "filesize": 257619653, "protocol": "https"},
            {"format_id": "303", "ext": "webm", "height": 1080, "fps": 60, "vcodec": "vp9", "acodec": "none", "filesize": 168736189, "protocol": "https"},
            {"format_id": "399", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "av01.0.09M.08", "acodec": "none", "filesize": 124386876, "protocol": "https"},
            {"format_id": "617", "ext": "mp4", "height": 1440, "fps": 60, "vcodec": "vp09.00.50.08", "acodec": "none", "tbr": 12000, "protocol": "m3u8_native"}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    let merged = choices(&v, true);
    let c1080 = merged
        .iter()
        .find(|c| c.label == "1080p 60fps MP4")
        .unwrap();
    assert_eq!(c1080.size, Some(124386876 + 10202210));
    assert!(!c1080.approx, "both sizes are the site's own");
    // A height that comes only as HLS is sized from its bitrate: an estimate.
    let c1440 = merged
        .iter()
        .find(|c| c.key().as_deref() == Some("v1440"))
        .unwrap();
    assert_eq!(c1440.size, Some(estimate(635.0, 12000.0) + 10202210));
    assert!(c1440.approx);
    // The sound as the site has it is yt-dlp's `ba`: the Opus, in WebM.
    let original = merged.iter().find(|c| c.selector == "ba").unwrap();
    assert_eq!(
        (original.label.as_str(), original.size, original.approx),
        ("Audio only original WEBM", Some(10202210), false)
    );
    // Converted sound is always an estimate; Opus from Opus is only moved (its size).
    let opus = merged.iter().find(|c| c.selector == OPUS).unwrap();
    assert_eq!((opus.size, opus.approx), (Some(10202210), true));
    assert!(
        merged
            .iter()
            .filter(|c| c.selector.starts_with(MP3) || c.selector == FLAC)
            .all(|c| c.approx)
    );
}

/// Live (#352): `MDM_LIVE_YTDLP=<yt-dlp> MDM_LIVE_PAGE=<video page> cargo test -p mdm-tools
/// live_look_up -- --ignored --nocapture`. A look-up given cookies; with a yt-dlp that fails
/// the way a signed-in session does (a wrapper forcing `web_embedded,tv_samsung,web` when it
/// sees `--cookies`), the second look-up, without them, lists the page's videos.
#[test]
#[ignore]
fn live_look_up_with_cookies() {
    let exe = std::path::PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
    let page = std::env::var("MDM_LIVE_PAGE").expect("MDM_LIVE_PAGE");
    let browser = proc::FromBrowser {
        cookies: Some("YSC=test".into()),
        ..Default::default()
    };
    let (mut args, _file) = browser.args(&page).unwrap();
    args.insert(0, "-J".to_owned());
    args.push("--no-playlist".to_owned());
    let out = proc::look_up(&exe, &args, &page, Duration::from_secs(120)).unwrap();
    let v = parse(&out.json).unwrap();
    let heights: std::collections::BTreeSet<u32> = v
        .formats
        .iter()
        .filter(|f| f.video)
        .filter_map(|f| f.height)
        .collect();
    println!(
        "without_cookies: {:?}, {} formats, video heights {heights:?}",
        out.without_cookies,
        v.formats.len()
    );
    assert!(!heights.is_empty(), "no video in {:?}", v.title);
}

/// #320: yt-dlp's answer for a plain file (real output, 2026.10.26) says `direct` and no size.
#[test]
fn a_direct_file_takes_the_size_the_server_said() {
    let json = r#"{"title": "clip", "direct": true, "ext": "mp4", "formats": [
            {"format_id": "mp4", "ext": "mp4", "vcodec": null, "acodec": null}]}"#;
    let mut v = parse(json.as_bytes()).unwrap();
    assert!(v.needs_size());
    assert_eq!(choices(&v, true)[0].size, None);
    v.set_size(430_019_588);
    assert!(!v.needs_size());
    assert_eq!(choices(&v, true)[0].size, Some(430_019_588));
    // A page's video: no such look (its sizes are the site's to say, or estimated).
    let page = r#"{"title": "t", "formats": [{"format_id": "18", "ext": "mp4"}]}"#;
    assert!(!parse(page.as_bytes()).unwrap().needs_size());
    // A file whose size yt-dlp said keeps it.
    let sized =
        r#"{"title": "t", "direct": true, "formats": [{"format_id": "mp4", "filesize": 9}]}"#;
    assert!(!parse(sized.as_bytes()).unwrap().needs_size());
}

/// #351: what yt-dlp lists on YouTube with no JavaScript runtime (real output, 2026.10.26):
/// video-only streams and sound, nothing carrying both. Without ffmpeg only the sound is
/// offered, and the window has to say that ffmpeg brings the qualities.
#[test]
fn only_the_sound_without_ffmpeg_and_a_muxed_format() {
    let json = r#"{"title": "T", "formats": [
            {"format_id": "sb0", "ext": "mhtml", "vcodec": "none", "acodec": "none"},
            {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 900},
            {"format_id": "312", "ext": "mp4", "height": 1080, "vcodec": "avc1.64002A", "acodec": "none", "filesize": 9000},
            {"format_id": "230", "ext": "mp4", "height": 360, "vcodec": "avc1.4D401E", "acodec": "none", "filesize": 1000}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    let without: Vec<String> = choices(&v, false).into_iter().map(|c| c.label).collect();
    assert_eq!(without, ["Audio only original M4A"]);
    assert!(needs_merging(&v));
    let with: Vec<String> = choices(&v, true).into_iter().map(|c| c.label).collect();
    assert_eq!(&with[..2], ["1080p MP4", "360p MP4"]);
    // A format carrying both, as good as any video: nothing more to get from merging.
    let muxed = r#"{"title": "T", "formats": [
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "230", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "none"}]}"#;
    assert!(!needs_merging(&parse(muxed.as_bytes()).unwrap()));
    // Sound alone: nothing to merge.
    let sound = r#"{"title": "T", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}]}"#;
    assert!(!needs_merging(&parse(sound.as_bytes()).unwrap()));
}

/// #569: YouTube on a Mac with neither ffmpeg nor a JavaScript runtime: its sound as HLS
/// streams (the larger) and as a file. Without ffmpeg the file is the choice, and yt-dlp is
/// asked for a file first; with ffmpeg the best, HLS or not (ffmpeg makes it a proper file).
#[test]
fn without_ffmpeg_a_sound_that_comes_as_a_file() {
    let json = r#"{"title": "T", "formats": [
            {"format_id": "233", "ext": "mp4", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "m3u8_native", "filesize_approx": 2000},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "https", "filesize": 900}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    assert!(v.formats[0].hls && !v.formats[1].hls);
    let without = choices(&v, false);
    assert_eq!(without[0].label, "Audio only original M4A");
    assert_eq!(without[0].size, Some(900));
    // With ffmpeg, `ba` as yt-dlp takes it: the last of its list (it sorts 140, a file,
    // after the HLS 233), not the larger.
    assert_eq!(choices(&v, true)[0].size, Some(900));
    assert_eq!(files_first("ba"), "ba[protocol!*=m3u8]/ba");
    assert_eq!(
        files_first("b[height=360]"),
        "b[height=360][protocol!*=m3u8]/b[height=360]"
    );
    // A merge's picture too (its sound as it is).
    assert_eq!(
        files_first("bv*[height=720]+ba/b[height=720]"),
        "bv*[height=720][protocol!*=m3u8]+ba/bv*[height=720]+ba/b[height=720][protocol!*=m3u8]/b[height=720]"
    );
    // A format by its ID, and one already choosing its way, as they are.
    assert_eq!(files_first("hls-1280"), "hls-1280");
    assert_eq!(files_first("18"), "18");
    assert_eq!(files_first("137+140"), "137+140");
    assert_eq!(files_first("ba[protocol=https]"), "ba[protocol=https]");
    // Only HLS sound: still offered (it is saved for what it is, video.rs).
    let hls_only = r#"{"title": "T", "formats": [
            {"format_id": "233", "ext": "mp4", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "m3u8_native"}]}"#;
    let only = choices(&parse(hls_only.as_bytes()).unwrap(), false);
    assert_eq!(only[0].selector, "ba");
}

/// #70: what each audio choice converts to; the original and videos convert nothing.
/// YouTube's 5.1 sound (its formats 256, 258, 328: six channels, several times the stereo
/// one's size) is what yt-dlp's own order takes first: every download asks for stereo first,
/// and the size shown is the stereo sound's. A site with 5.1 alone still gets its sound.
#[test]
fn the_sound_in_stereo_first() {
    let json = r#"{"title": "T", "duration": 600, "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 2, "filesize": 9700000},
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "audio_channels": 2, "filesize": 9900000},
            {"format_id": "258", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 6, "filesize": 28800000},
            {"format_id": "160", "ext": "mp4", "height": 144, "vcodec": "avc1", "acodec": "none", "filesize": 2000000}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    assert_eq!(v.formats[2].channels, Some(6));
    let merged = choices(&v, true);
    assert_eq!(merged[0].label, "144p MP4");
    assert_eq!(merged[0].size, Some(2_000_000 + 9_900_000));
    let original = merged.iter().find(|c| c.selector == "ba").unwrap();
    assert_eq!(
        (original.ext.as_str(), original.size),
        ("webm", Some(9_900_000))
    );
    // 5.1 alone: that sound, not none.
    let surround = r#"{"title": "T", "formats": [
            {"format_id": "258", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 6, "filesize": 28800000}]}"#;
    let only = choices(&parse(surround.as_bytes()).unwrap(), true);
    assert_eq!(only[0].size, Some(28_800_000));

    assert_eq!(stereo_first("ba"), "ba[audio_channels<=?2]/ba");
    assert_eq!(
        stereo_first("bv*[height=720]+ba/b[height=720]"),
        "bv*[height=720]+ba[audio_channels<=?2]/bv*[height=720]+ba/b[height=720]"
    );
    assert_eq!(
        stereo_first("bv*[height<=1080]+bestaudio[ext=m4a]/b"),
        "bv*[height<=1080]+bestaudio[ext=m4a][audio_channels<=?2]/bv*[height<=1080]+bestaudio[ext=m4a]/b"
    );
    // Without ffmpeg: a file first, then stereo, as `choices` sizes it.
    assert_eq!(
        stereo_first(&files_first("ba")),
        "ba[protocol!*=m3u8][audio_channels<=?2]/ba[protocol!*=m3u8]/ba[audio_channels<=?2]/ba"
    );
    // A picture alone, a format by its ID, and a selector already choosing, as they are.
    for same in [
        "b",
        "b[height=360]",
        "137+140",
        "ba[audio_channels=6]",
        "ba*",
    ] {
        assert_eq!(stereo_first(same), same);
    }
}

#[test]
fn audio_conversions() {
    let c = |s: &str| audio_conversion(s).map(|a| (a.format, a.quality));
    assert_eq!(c("mp3:320"), Some(("mp3", Some("320K".into()))));
    assert_eq!(c(OPUS), Some(("opus", None)));
    assert_eq!(c(FLAC), Some(("flac", None)));
    assert_eq!(c("ba"), None);
    assert_eq!(c("bv*[height=720]+ba/b[height=720]"), None);
    assert_eq!(c("opus:x"), None);
    let flac = Choice {
        label: "x".into(),
        selector: FLAC.into(),
        ext: "flac".into(),
        size: None,
        approx: false,
    };
    assert!(is_audio(&flac));
}

#[test]
fn mp3_selectors_are_the_offered_ones_only() {
    assert_eq!(mp3_quality("mp3:0").as_deref(), Some("0"));
    assert_eq!(mp3_quality("mp3:192").as_deref(), Some("192K"));
    for other in [
        "mp3:64",
        "mp3:",
        "mp3:-1",
        "mp3:320; rm",
        "mp3:+192",
        "mp3:0320",
        "mp3:000",
        "mp3: 192",
        "MP3:192",
        "ba",
        "b[height=360]",
    ] {
        assert_eq!(mp3_quality(other), None, "{other}");
    }
}

#[test]
fn plain_files_without_codec_or_resolution() {
    let json = r#"{"title": "Bunny", "formats": [
            {"format_id": "ogv", "ext": "ogv", "filesize": 100},
            {"format_id": "mp4", "ext": "mp4", "filesize": 200}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    let c = choices(&v, false);
    let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["OGV", "MP4"]);
    assert_eq!(c[1].selector, "mp4");
}

#[test]
fn audio_without_codec_info_is_not_a_video_choice() {
    let json = r#"{"title": "T", "formats": [
            {"format_id": "773", "ext": "m4a", "filesize": 100},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 90},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 500}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    let labels: Vec<String> = choices(&v, false).into_iter().map(|c| c.label).collect();
    assert_eq!(labels, ["360p MP4", "Audio only original M4A"]);
}

/// A page's subtitles (#68), as yt-dlp -J lists them: the uploader's by name, the chat
/// replay left out; of the automatic ones only the spoken language's and the translations
/// into the interface language and English, and none the uploader already has.
#[test]
fn subtitle_languages_worth_offering() {
    let json = r#"{"title": "T", "language": "en", "formats": [],
            "subtitles": {
                "live_chat": [{"ext": "json"}],
                "fr": [{"ext": "vtt", "name": "French"}, {"ext": "srt", "name": "French"}],
                "de": [{"ext": "vtt"}],
                "empty": []
            },
            "automatic_captions": {
                "en-orig": [{"ext": "vtt", "name": "English (Original)"}],
                "en": [{"ext": "vtt", "name": "English"}],
                "fr": [{"ext": "vtt", "name": "French"}],
                "ar": [{"ext": "vtt", "name": "Arabic"}],
                "ja": [{"ext": "vtt", "name": "Japanese"}],
                "zu": [{"ext": "vtt", "name": "Zulu"}],
                "sw": [{"ext": "vtt", "name": "Swahili",
                        "url": "https://www.youtube.com/api/timedtext?v=x&lang=en&tlang=sw"}]
            }}"#;
    let v = parse(json.as_bytes()).unwrap();
    let names: Vec<&str> = v.subtitles.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["de", "French"], "by name; no name: the code");
    assert_eq!(v.language.as_deref(), Some("en"));
    let offered: Vec<(String, bool)> = sub_choices(&v, &["ar"])
        .into_iter()
        .map(|c| (c.code, c.automatic))
        .collect();
    let want: Vec<(String, bool)> = [
        ("de", false),
        ("fr", false),
        ("ar", true),
        ("en", true),
        ("en-orig", true),
    ]
    .iter()
    .map(|(c, a)| (c.to_string(), *a))
    .collect();
    assert_eq!(offered, want);
    // The site's machine translation into a language wanted: after the real ones, and said to
    // be one; into any other, only in the long list.
    let last = sub_choices(&v, &["sw"]).pop().unwrap();
    assert_eq!(
        (last.code.as_str(), last.translated, last.from.as_deref()),
        ("sw", true, Some("English"))
    );
    assert!(sub_choices(&v, &["hr"]).iter().all(|c| !c.translated));
    let all: Vec<String> = translations(&v).into_iter().map(|c| c.name).collect();
    assert_eq!(all, ["Swahili"]);
    // A page without any: nothing to offer.
    let none = parse(br#"{"title": "T", "formats": []}"#).unwrap();
    assert!(sub_choices(&none, &["en"]).is_empty());
    assert!(translations(&none).is_empty());
}

/// A language wanted on any video, found in each one's own list: the uploader's whatever the
/// country or the odd code YouTube gives it, then the captions of the language spoken, then a
/// translation, one of the uploader's words before one of the speech; none where there is none.
#[test]
fn a_wanted_language_in_each_videos_own_list() {
    let tt = |q: &str| format!("https://www.youtube.com/api/timedtext?v=x&{q}");
    let page = |subs: serde_json::Value, auto: serde_json::Value| {
        let j = serde_json::json!({"title": "T", "language": "fr", "formats": [],
            "subtitles": subs, "automatic_captions": auto});
        parse(j.to_string().as_bytes()).unwrap()
    };
    let one = |q: &str, name: &str| serde_json::json!([{"ext": "srt", "name": name, "url": tt(q)}]);
    let found = |v: &Video, lang: &str| {
        sub_for(lang, &v.subtitles, &v.automatic, v.language.as_deref())
            .map(|c| (c.code, c.automatic, c.translated))
    };
    let v = page(
        serde_json::json!({
            "fr": one("lang=fr", "French"),
            "en-nP7-2PuUl7o": one("lang=en&name=x", "English - cleaned"),
            "pt-BR": one("lang=pt-BR", "Portuguese (Brazil)"),
            "zh-Hant": one("lang=zh-Hant", "Chinese (Traditional)"),
        }),
        serde_json::json!({
            "fr-orig": one("kind=asr&lang=fr", "French (Original)"),
            "fr": one("kind=asr&lang=fr", "French"),
            "hr": one("kind=asr&lang=fr&tlang=hr", "Croatian"),
            "hr-en": one("lang=en&tlang=hr", "Croatian from English"),
            "hr-fr": one("lang=fr&tlang=hr", "Croatian from French"),
            "de": one("kind=asr&lang=fr&tlang=de", "German"),
            "iw": one("kind=asr&lang=fr&tlang=iw", "Hebrew"),
            "zh-Hans": one("kind=asr&lang=fr&tlang=zh-Hans", "Chinese (Simplified)"),
        }),
    );
    assert_eq!(
        found(&v, "en"),
        Some(("en-nP7-2PuUl7o".into(), false, false))
    );
    assert_eq!(found(&v, "pt-pt"), Some(("pt-BR".into(), false, false)));
    assert_eq!(found(&v, "fr"), Some(("fr".into(), false, false)));
    assert_eq!(found(&v, "hr"), Some(("hr-fr".into(), true, true)));
    assert_eq!(found(&v, "de"), Some(("de".into(), true, true)));
    assert_eq!(found(&v, "he"), Some(("iw".into(), true, true)));
    assert_eq!(found(&v, "zh-tw"), Some(("zh-Hant".into(), false, false)));
    assert_eq!(
        found(&v, "zh-cn"),
        Some(("zh-Hans".into(), true, true)),
        "the other written Chinese is no stand-in"
    );
    assert_eq!(found(&v, "ja"), None);
    let hr = sub_for("hr", &v.subtitles, &v.automatic, Some("fr")).unwrap();
    assert_eq!(
        (hr.name.as_str(), hr.from.as_deref()),
        ("Croatian", Some("French"))
    );
    // Nobody wrote any: the speech as the site heard it, named plainly, not as the original.
    let v = page(
        serde_json::json!({}),
        serde_json::json!({
            "fr-orig": one("kind=asr&lang=fr", "French (Original)"),
            "fr": one("kind=asr&lang=fr", "French"),
        }),
    );
    assert_eq!(found(&v, "fr"), Some(("fr".into(), true, false)));
    // A page's player that lists a translation beside the uploader's own, which comes first.
    let v = page(
        serde_json::json!({
            "fr": one("lang=fr", "French"),
            "hr": one("lang=fr&tlang=hr", "Croatian"),
            "en": one("lang=en", "English"),
            "en-fr": one("lang=fr&tlang=en", "English from French"),
        }),
        serde_json::json!({}),
    );
    assert_eq!(found(&v, "hr"), Some(("hr".into(), false, true)));
    assert_eq!(found(&v, "en"), Some(("en".into(), false, false)));
    // A page can't slip a pattern or an option in as a language's code.
    let v = page(
        serde_json::json!({"en.*": one("lang=en", "x"), "-en": one("lang=en", "x"), "all": one("", "x")}),
        serde_json::json!({}),
    );
    assert_eq!(found(&v, "en"), None);
}

#[test]
fn junk_is_not_a_video() {
    assert!(parse(b"not json").is_none());
}

/// onehack.st, 2026-12-03 (a 1080p video three to four times slower than IDM, and larger):
/// YouTube's 1080p as yt-dlp 2026.10.26 lists it for one video, worst first. Its HLS formats,
/// "Premium" 616 the last, which yt-dlp's own order takes, are two to three times the size of its
/// files and come as pieces, one after another. The choice's size is the file's yt-dlp takes
/// first (AV1, 399), as the download asks for it ([`files_first`]), and HLS alone still counts.
#[test]
fn a_file_before_youtubes_hls() {
    let json = r#"{"title": "T", "duration": 1800, "formats": [
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "audio_channels": 2, "protocol": "https", "filesize": 30000000},
            {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028", "acodec": "none", "protocol": "https", "filesize": 684268000},
            {"format_id": "270", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028", "acodec": "none", "protocol": "m3u8_native", "filesize_approx": 2126000000},
            {"format_id": "614", "ext": "mp4", "height": 1080, "vcodec": "vp09.00.40.08", "acodec": "none", "protocol": "m3u8_native", "filesize_approx": 1578000000},
            {"format_id": "248", "ext": "webm", "height": 1080, "vcodec": "vp9", "acodec": "none", "protocol": "https", "filesize": 641390000},
            {"format_id": "399", "ext": "mp4", "height": 1080, "vcodec": "av01.0.08M.08", "acodec": "none", "protocol": "https", "filesize": 608290000},
            {"format_id": "616", "ext": "mp4", "height": 1080, "vcodec": "vp09.00.40.08", "acodec": "none", "protocol": "m3u8_native", "format_note": "Premium", "filesize_approx": 2147000000}]}"#;
    let v = parse(json.as_bytes()).unwrap();
    let c = &choices(&v, true)[0];
    assert_eq!((c.label.as_str(), c.size), ("1080p MP4", Some(638_290_000)));
    assert!(joins(&v, c, true));
    let hls_only = r#"{"title": "T", "formats": [
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "protocol": "https", "filesize": 30000000},
            {"format_id": "616", "ext": "mp4", "height": 1080, "vcodec": "vp09", "acodec": "none", "protocol": "m3u8_native", "filesize_approx": 2147000000}]}"#;
    let only = choices(&parse(hls_only.as_bytes()).unwrap(), true);
    assert_eq!(only[0].size, Some(2_177_000_000));
}

/// A channel's look-up: which lists of videos it has (several, or the one it was taken to), by
/// which a window offers them; any other list has none, and says how many videos it has.
#[test]
fn a_channel_says_which_lists_it_has() {
    use crate::lists::Tab;
    let list = |json: &str| match parse_looked(json.as_bytes()) {
        Some(Looked::List(l)) => l,
        other => panic!("{other:?}"),
    };
    let l = list(
        r#"{"_type": "playlist", "title": "NASA", "channel": " NASA ", "channel_id": "UCLA_DiR1FfKNvjuUpBHmylQ",
            "playlist_count": 3, "webpage_url": "https://www.youtube.com/@NASA", "entries": [
            {"_type": "playlist", "title": "NASA - Videos", "webpage_url": "https://www.youtube.com/@NASA/videos",
             "entries": [{"_type": "url", "url": "https://www.youtube.com/watch?v=aqz-KE-bpKQ"}]}, null,
            {"_type": "playlist", "title": "NASA - Live", "webpage_url": "https://www.youtube.com/@NASA/streams",
             "entries": []}]}"#,
    );
    assert_eq!(l.tabs, [Tab::Videos, Tab::Streams]);
    // Its lists as addresses still to be read, the same.
    let addresses = list(
        r#"{"_type": "playlist", "title": "NASA", "webpage_url": "https://www.youtube.com/@NASA", "entries": [
            {"_type": "url", "url": "https://www.youtube.com/@NASA/videos"},
            {"_type": "url", "url": "https://www.youtube.com/@NASA/shorts"}]}"#,
    );
    assert_eq!(addresses.tabs, [Tab::Videos, Tab::Shorts]);
    assert_eq!((l.total, l.channel.as_deref()), (None, Some("NASA")));
    assert!(l.channel_id.is_some());
    let one = list(
        r#"{"_type": "playlist", "title": "Small - Shorts", "uploader": "Small", "playlist_count": null,
            "webpage_url": "https://www.youtube.com/@small/shorts", "entries": [
            {"_type": "url", "url": "https://www.youtube.com/shorts/aqz-KE-bpKQ"}]}"#,
    );
    assert_eq!((one.tabs.as_slice(), one.total), (&[Tab::Shorts][..], None));
    let course = list(
        r#"{"_type": "playlist", "title": "A course", "channel": "Blender", "channel_id": "UC1", "playlist_count": 6,
            "webpage_url": "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd",
            "entries": [{"_type": "url", "url": "https://www.youtube.com/watch?v=aqz-KE-bpKQ"}]}"#,
    );
    assert!(course.tabs.is_empty() && course.channel_id.is_none());
    assert_eq!(course.total, Some(6));
}
