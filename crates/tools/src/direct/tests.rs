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
        captions: Vec::new(),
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
    // No choice made (a file's address that answered with its playlist): the best of it.
    let p = read.pick(BEST).unwrap();
    let ids: Vec<&str> = p.formats.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["hls-720p", "audio-en"]);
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
        ..Default::default()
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

/// HLS with no qualities to choose from, its sound in its MPEG-TS: the TS it is and, with ffmpeg,
/// the same pieces in an MP4, each by its type alone (the menu says its length); one fMP4
/// picture: the MP4 it is.
#[test]
fn a_single_ts_stream_is_offered_as_ts_and_as_mp4() {
    let read = Read {
        manifest: url("https://cdn.example/aes/0/9f86d081"),
        kind: Kind::Hls,
        title: "9f86d081".into(),
        duration: Some(16.0),
        formats: vec![format("hls-0", Some(180), true, true, None)],
        captions: Vec::new(),
    };
    // The videos (the sound made an MP3, Opus or FLAC follows them).
    let rows: Vec<(String, String, String)> = read
        .choices(true)
        .into_iter()
        .filter(|c| c.ext == "ts" || c.ext == "mp4")
        .map(|c| (c.label, c.ext, c.selector))
        .collect();
    assert_eq!(
        rows,
        [
            ("TS".into(), "ts".into(), "hls-0".into()),
            ("MP4".into(), "mp4".into(), format!("{AS_MP4}hls-0")),
        ]
    );
    assert!(
        read.choices(true)
            .iter()
            .filter(|c| c.ext == "ts" || c.ext == "mp4")
            .all(|c| c.key().is_none())
    );
    assert_eq!(read.pick("hls-0").unwrap().finish, Finish::One);
    let mp4 = read.pick(&format!("{AS_MP4}hls-0")).unwrap();
    assert_eq!(
        (mp4.formats[0].id.as_str(), &mp4.finish),
        ("hls-0", &Finish::Remux)
    );
    // Without ffmpeg: the TS alone.
    let labels: Vec<String> = read.choices(false).into_iter().map(|c| c.label).collect();
    assert_eq!(labels, ["TS"]);
    // One fMP4 picture, its sound in it (CMAF, DASH): the MP4 it is, by its type alone.
    let mut cmaf = format("hls-0", Some(180), true, true, None);
    cmaf.ext = "mp4".into();
    let fmp4 = Read {
        formats: vec![cmaf],
        ..read.clone()
    };
    let rows: Vec<(String, String, Option<String>)> = fmp4
        .choices(true)
        .into_iter()
        .filter(|c| c.ext == "mp4")
        .map(|c| (c.label.clone(), c.selector.clone(), c.key()))
        .collect();
    assert_eq!(rows, [("MP4".into(), "hls-0".into(), None)]);
    // Not for a stream of several qualities, nor a picture whose sound is apart.
    let two = Read {
        formats: vec![
            format("a", Some(360), true, true, None),
            format("b", Some(720), true, true, None),
        ],
        ..read.clone()
    };
    assert!(
        two.choices(true)
            .iter()
            .all(|c| !c.selector.starts_with(AS_MP4))
    );
    assert!(read.pick(&format!("{AS_MP4}nothing")).is_none());
    // In the window each of them has an MP4 beside it.
    let videos = |merge: bool| -> Vec<(String, Option<Finish>)> {
        two.window_choices(merge)
            .iter()
            .filter(|c| c.ext == "ts" || c.ext == "mp4")
            .map(|c| (c.label.clone(), two.pick(&c.selector).map(|p| p.finish)))
            .collect()
    };
    let row = |label: &str, finish| (label.to_owned(), Some(finish));
    assert_eq!(
        videos(true),
        [
            row("720p TS", Finish::One),
            row("720p MP4", Finish::Remux),
            row("360p TS", Finish::One),
            row("360p MP4", Finish::Remux),
        ]
    );
    assert_eq!(
        videos(false),
        [row("720p TS", Finish::One), row("360p TS", Finish::One)]
    );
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

#[test]
fn the_players_own_headers_go_only_where_they_were_sent() {
    let header = |n: &str, v: &str| mdm_ipc::BrowserHeader {
        name: n.into(),
        value: v.into(),
    };
    let from = crate::proc::FromBrowser {
        referer: Some("https://site.example/watch/1".into()),
        headers: vec![
            header("Authorization", "Bearer abc"),
            header("X-Playback-Token", "t1"),
            header("Host", "evil.example"),
        ],
        headers_for: Some("https://cdn.example/v/master.m3u8".into()),
        ..Default::default()
    };
    let asked = Asked::of(&from);
    assert_eq!(asked.sent_to.as_deref(), Some("https://cdn.example"));
    assert_eq!(asked.sent.len(), 2, "the browser's own Host isn't repeated");
    let own = url("https://cdn.example/v/master.m3u8");
    let h = asked.request_headers(&url("https://cdn.example/v/720.m3u8"), &own);
    assert!(h.contains(&("Authorization".into(), "Bearer abc".into())));
    assert!(h.contains(&("Referer".into(), "https://site.example/watch/1".into())));
    // Another origin (a redirect's, the pieces' CDN) gets none of them.
    let other = asked.request_headers(&url("https://other.example/v/720.m3u8"), &own);
    assert!(!other.iter().any(|(k, _)| k == "Authorization"));
    let b = asked
        .browser()
        .expect("the sent headers ride with the pieces");
    assert_eq!(b.sent_for(&url("https://cdn.example/p/1.ts")).len(), 2);
    assert!(b.sent_for(&url("https://cdn2.example/p/1.ts")).is_empty());
    // Never written: a saved download keeps none of it.
    let saved = serde_json::to_string(&asked).unwrap();
    assert!(!saved.contains("abc") && !saved.contains("cdn.example"));
    // No address they were sent to: none at all.
    let loose = Asked::of(&crate::proc::FromBrowser {
        headers_for: None,
        ..from.clone()
    });
    assert!(loose.sent.is_empty() && loose.browser().is_none());
}

#[test]
fn a_playlist_the_page_read_is_read_from_what_it_gave() {
    let asked = url("https://lab.example/once/master.m3u8");
    let text = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nseg0.ts\n#EXT-X-ENDLIST\n";
    let kept = give_texts(&[
        (
            asked.to_string(),
            "https://lab.example/moved/master.m3u8".into(),
            text.into(),
        ),
        ("file:///c:/x.m3u8".into(), String::new(), text.into()),
        (
            "https://lab.example/page.html".into(),
            String::new(),
            "<html>".into(),
        ),
    ]);
    assert_eq!(kept, 1, "only a web address's manifest is kept");
    let (base, got) = given_text(&asked).unwrap();
    assert_eq!(base.as_str(), "https://lab.example/moved/master.m3u8");
    assert_eq!(got, text);
    assert!(given_text(&url("https://lab.example/page.html")).is_none());
}

/// The subtitles a DASH manifest lists as files of their own are offered by their labels.
#[test]
fn a_dash_manifest_s_subtitles_are_offered() {
    let mpd = r#"<MPD mediaPresentationDuration="PT10S"><Period>
        <AdaptationSet mimeType="video/mp4" codecs="avc1.4d401f,mp4a.40.2">
          <Representation id="v" bandwidth="900000" height="720"><BaseURL>v.mp4</BaseURL></Representation>
        </AdaptationSet>
        <AdaptationSet mimeType="text/vtt" lang="pt-BR"><Label>Brasileiro</Label>
          <Representation id="s1" bandwidth="1"><BaseURL>subs/pt.vtt</BaseURL></Representation>
        </AdaptationSet>
        <AdaptationSet mimeType="text/vtt" lang="en">
          <Role schemeIdUri="urn:mpeg:dash:role:2011" value="forced-subtitle"/>
          <Representation id="s2" bandwidth="1"><BaseURL>subs/en.vtt</BaseURL></Representation>
        </AdaptationSet>
        <AdaptationSet mimeType="application/ttml+xml" lang="de">
          <Representation id="s3" bandwidth="1"><BaseURL>subs/de.ttml</BaseURL></Representation>
        </AdaptationSet>
      </Period></MPD>"#;
    let read = dash::read(&url("https://v.example/a/m.mpd"), mpd).unwrap();
    let found: Vec<(&str, &str, &str, bool)> = (read.captions.iter())
        .map(|c| (c.code.as_str(), c.name.as_str(), c.url.as_str(), c.listed))
        .collect();
    assert_eq!(
        found,
        [
            (
                "pt-BR",
                "Brasileiro",
                "https://v.example/a/subs/pt.vtt",
                false
            ),
            (
                "en-forced",
                "en-forced",
                "https://v.example/a/subs/en.vtt",
                false
            ),
        ]
    );
    assert_eq!(read.formats.len(), 1);
}
