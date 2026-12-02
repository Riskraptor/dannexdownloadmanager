use super::*;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn manifests_are_told_by_their_text() {
    assert_eq!(
        kind_of("\u{feff}#EXTM3U\n#EXT-X-VERSION:3"),
        Some(Kind::Hls)
    );
    assert_eq!(
        kind_of(
            "<?xml version=\"1.0\"?>\n<!-- made by x -->\n<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\">"
        ),
        Some(Kind::Dash)
    );
    assert_eq!(kind_of("<dash:MPD type=\"static\">"), Some(Kind::Dash));
    assert_eq!(kind_of("<!doctype html><title>x</title>"), None);
    // The first bytes tell a manifest from a page or a file: whatever `kind_of` knows starts as
    // one may; a page, a video's or a picture's bytes never do.
    for start in [
        &b"\xef\xbb\xbf  #EXTM3U\n#EXT-X-VERSION:3"[..],
        b"<?xml version=\"1.0\"?><MPD>",
        b"\n<!-- made by x --><MPD>",
        b"<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\">",
        b"<dash:MPD type=\"static\">",
    ] {
        assert!(fetch::may_be_manifest(start), "{start:?}");
    }
    for start in [
        &b"<!doctype html><title>x</title>"[..],
        b"<html lang=en>",
        b"\0\0\0\x20ftypisom",
        b"\x89PNG\r\n\x1a\n",
        b"{\"autoplay\":false}",
    ] {
        assert!(!fetch::may_be_manifest(start), "{start:?}");
    }
    assert_eq!(kind_of("{\"autoplay\":false}"), None);
}

#[test]
fn iso_durations_and_templates() {
    assert_eq!(dash::iso_seconds("PT1H2M3.5S"), Some(3723.5));
    assert_eq!(dash::iso_seconds("P1DT1S"), Some(86_401.0));
    assert_eq!(dash::iso_seconds("PT12S"), Some(12.0));
    assert_eq!(dash::iso_seconds("P1M"), None);
}

/// A DASH manifest by time (`SegmentTimeline`, `$Time$`, a repeat to the period's end), by list,
/// and by file: each representation's pieces as a player asks for them.
#[test]
fn dash_manifests_of_every_kind_are_read() {
    let mpd = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT10S">
 <BaseURL>https://cdn.example/v/</BaseURL>
 <Period>
  <AdaptationSet mimeType="video/mp4" codecs="avc1.64001f">
   <SegmentTemplate timescale="1000" initialization="$RepresentationID$/init.mp4" media="$RepresentationID$/t$Time$.m4s">
    <SegmentTimeline><S t="0" d="4000" r="1"/><S d="2000"/></SegmentTimeline>
   </SegmentTemplate>
   <Representation id="v1" bandwidth="800000" width="1280" height="720" frameRate="30000/1001"/>
  </AdaptationSet>
  <AdaptationSet mimeType="audio/mp4" lang="en">
   <Representation id="a1" bandwidth="128000" codecs="mp4a.40.2">
    <SegmentList><Initialization sourceURL="a/init.mp4"/><SegmentURL media="a/1.m4s"/><SegmentURL media="a/2.m4s" mediaRange="0-99"/></SegmentList>
   </Representation>
  </AdaptationSet>
  <AdaptationSet mimeType="video/webm">
   <Representation id="w1" bandwidth="300000" height="360"><BaseURL>w/360.webm</BaseURL><SegmentBase indexRange="0-500"/></Representation>
  </AdaptationSet>
  <AdaptationSet mimeType="video/mp4">
   <SegmentTemplate initialization="n/$RepresentationID$-init.mp4" media="n/$RepresentationID$-$Number%03d$.m4s" startNumber="7" duration="4"/>
   <Representation id="n1" bandwidth="400000" height="480"/>
  </AdaptationSet>
 </Period>
</MPD>"#;
    let r = dash::read(&url("https://site.example/m/stream.mpd"), mpd).unwrap();
    assert_eq!(r.duration, Some(10.0));
    let by = |id: &str| r.formats.iter().find(|f| f.id == id).unwrap();
    let urls = |f: &DFormat| match &f.source {
        Source::Pieces(p) => p.iter().map(|p| p.url.to_string()).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    let v = by("dash-v1");
    assert_eq!((v.height, v.video, v.audio), (Some(720), true, false));
    assert!((v.fps.unwrap() - 29.97).abs() < 0.01);
    assert_eq!(
        urls(v),
        [
            "https://cdn.example/v/v1/init.mp4",
            "https://cdn.example/v/v1/t0.m4s",
            "https://cdn.example/v/v1/t4000.m4s",
            "https://cdn.example/v/v1/t8000.m4s",
        ]
    );
    let a = by("dash-a1");
    assert_eq!((a.video, a.audio, a.ext.as_str()), (false, true, "m4a"));
    assert_eq!(a.language.as_deref(), Some("en"));
    let Source::Pieces(p) = &a.source else {
        panic!()
    };
    assert_eq!(p[2].range, Some((0, 100)));
    let w = by("dash-w1");
    assert_eq!(w.ext, "webm");
    assert_eq!(
        w.source,
        Source::File(url("https://cdn.example/v/w/360.webm"))
    );
    let n = by("dash-n1");
    assert_eq!(
        urls(n),
        [
            "https://cdn.example/v/n/n1-init.mp4",
            "https://cdn.example/v/n/n1-007.m4s",
            "https://cdn.example/v/n/n1-008.m4s",
            "https://cdn.example/v/n/n1-009.m4s",
        ]
    );
    // Live, protected, several periods: not DDM's.
    assert_eq!(
        dash::read(
            &url("https://x/a.mpd"),
            r#"<MPD type="dynamic"><Period/></MPD>"#
        ),
        Err(Unread::Live)
    );
    assert_eq!(
        dash::read(
            &url("https://x/a.mpd"),
            r#"<MPD><Period><AdaptationSet><ContentProtection/></AdaptationSet></Period></MPD>"#
        ),
        Err(Unread::Protected)
    );
    assert_eq!(
        dash::read(&url("https://x/a.mpd"), r#"<MPD><Period/><Period/></MPD>"#),
        Err(Unread::NotOne)
    );
}

fn format(id: &str, height: Option<u32>, video: bool, audio: bool, group: Option<&str>) -> DFormat {
    DFormat {
        id: id.into(),
        width: None,
        height,
        fps: None,
        tbr: Some(1000.0),
        video,
        audio,
        ext: if video { "ts" } else { "aac" }.into(),
        size: Some(1000),
        group: group.map(str::to_owned),
        language: None,
        default: false,
        source: Source::Playlist(url(&format!("https://cdn.example/{id}.m3u8"))),
        listed: None,
    }
}

/// A choice's selector takes the formats yt-dlp would: a height's best picture with its group's
/// sound (joined), one that carries its sound alone, the sound alone; a TS stream of one is
/// labelled as the TS it makes.
#[test]
fn choices_take_the_formats_yt_dlp_would() {
    let mut fr = format("audio-fr", None, false, true, Some("aud"));
    fr.language = Some("fr".into());
    let mut en = format("audio-en", None, false, true, Some("aud"));
    en.default = true;
    let read = Read {
        manifest: url("https://site.example/master.m3u8"),
        kind: Kind::Hls,
        title: "master".into(),
        duration: Some(60.0),
        formats: vec![
            fr,
            en,
            format("hls-360p", Some(360), true, true, None),
            format("hls-720p", Some(720), true, false, Some("aud")),
        ],
    };
    let p = read.pick("bv*[height=720]+ba/b[height=720]").unwrap();
    let ids: Vec<&str> = p.formats.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(
        (ids.as_slice(), &p.finish),
        (["hls-720p", "audio-en"].as_slice(), &Finish::Merge)
    );
    let p = read.pick("bv*[height=360]+ba/b[height=360]").unwrap();
    assert_eq!(
        (p.formats[0].id.as_str(), &p.finish),
        ("hls-360p", &Finish::One)
    );
    let p = read.pick("ba").unwrap();
    assert_eq!(p.formats[0].id, "audio-en");
    let p = read.pick("mp3:320").unwrap();
    assert_eq!(p.finish, Finish::Convert("mp3:320".into()));
    // Without ffmpeg: what carries its sound, as the TS it is.
    let labels: Vec<String> = read.choices(false).into_iter().map(|c| c.label).collect();
    assert_eq!(labels, ["360p TS", "Audio only original AAC"]);
    assert!(read.joins("bv*[height=720]+ba/b[height=720]"));
    assert!(!read.joins("bv*[height=360]+ba/b[height=360]"));
    // The kept download: the streams by what they are, beside the file.
    let asked = Asked {
        referer: Some("https://site.example/watch/1".into()),
        user_agent: Some("UA".into()),
        cookies: Some("s=1".into()),
        jar: Vec::new(),
    };
    let out = Path::new("/v/Talk.mp4");
    let k = read
        .saved("bv*[height=720]+ba/b[height=720]", out, &asked)
        .unwrap();
    let paths: Vec<&Path> = k.streams.iter().map(|s| s.path.as_path()).collect();
    assert_eq!(
        paths,
        [
            Path::new("/v/Talk.fddm-video.ts"),
            Path::new("/v/Talk.fddm-audio.aac")
        ]
    );
    let h = &k.streams[0].headers;
    assert!(h.contains(&("Referer".into(), "https://site.example/watch/1".into())));
    assert!(h.contains(&("Origin".into(), "https://site.example".into())));
    // Another origin than the manifest's: no cookie.
    assert!(!h.iter().any(|(k, _)| k == "Cookie"), "{h:?}");
}

#[test]
fn cookies_go_where_the_browser_sends_them() {
    let jar = vec![
        mdm_ipc::BrowserCookie {
            name: "site".into(),
            value: "1".into(),
            domain: ".site.example".into(),
            host_only: false,
            path: "/".into(),
            secure: false,
            expires: None,
        },
        mdm_ipc::BrowserCookie {
            name: "own".into(),
            value: "2".into(),
            domain: "www.site.example".into(),
            host_only: true,
            path: "/v".into(),
            secure: true,
            expires: None,
        },
        mdm_ipc::BrowserCookie {
            name: "old".into(),
            value: "3".into(),
            domain: "site.example".into(),
            host_only: false,
            path: "/".into(),
            secure: false,
            expires: Some(1.0),
        },
    ];
    assert_eq!(
        cookies_for(&jar, &url("https://www.site.example/v/a.m3u8")).as_deref(),
        Some("site=1; own=2")
    );
    assert_eq!(
        cookies_for(&jar, &url("http://www.site.example/v/a.m3u8")).as_deref(),
        Some("site=1")
    );
    assert_eq!(
        cookies_for(&jar, &url("https://cdn.site.example/video/a.ts")).as_deref(),
        Some("site=1")
    );
    assert_eq!(cookies_for(&jar, &url("https://other.example/a.ts")), None);
    assert_eq!(
        cookies_for(&jar, &url("https://www.site.example/vx")).as_deref(),
        Some("site=1")
    );
}

#[test]
fn finished_files_are_named_for_what_they_hold() {
    let mut ts = vec![0u8; 188 * 3];
    ts[0] = 0x47;
    ts[188] = 0x47;
    ts[376] = 0x47;
    assert_eq!(content_type(&ts, false), Some("ts"));
    let mut id3 = b"ID3\x04\x00\x00\x00\x00\x00\x02xx".to_vec();
    id3.extend([0xff, 0xf1, 0x50, 0x80, 0x01, 0x7f, 0xfc]);
    assert_eq!(content_type(&id3, true), Some("aac"));
    assert_eq!(
        content_type(b"\0\0\0\x18ftypiso6\0\0\0\0", true),
        Some("m4a")
    );
    assert_eq!(
        content_type(b"\0\0\0\x18ftypiso6\0\0\0\0", false),
        Some("mp4")
    );
    assert_eq!(
        content_type(&[0x1a, 0x45, 0xdf, 0xa3, 1], false),
        Some("webm")
    );
    assert_eq!(content_type(b"hello", false), None);
}
