use super::*;
use crate::resolve::{choices, sub_choices};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn fixture(case: &str, file: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hls")
        .join(case)
        .join(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The parity corpus: master playlists served from this computer (the lab server's stream,
/// and playlists made for each case, served by Python's http.server), each with the playlist
/// yt-dlp read its length from and `yt-dlp -J`'s answer. Each case below: the address it was
/// served at, and the playlist yt-dlp asked for after it. Each case is a folder of
/// `tests/fixtures/hls/`:
/// - `master.m3u8`: the master playlist, as served;
/// - `media.m3u8`: the playlist yt-dlp asked for after it (its "Checking m3u8 live status",
///   which reads the duration), as the servers' request logs showed;
/// - `ytdlp.json`: yt-dlp's answer, trimmed to what `resolve::parse` reads: `title`,
///   `duration`, `direct`, `language`; `subtitles` and `automatic_captions` with each file's
///   `name` only (none here); and of each format `format_id`, `ext`, `height`, `fps`,
///   `vcodec`, `acodec`, `filesize`, `filesize_approx`, `tbr`, `protocol` (each kept only
///   where yt-dlp gave it, nulls included). Formats keep yt-dlp's order.
///
/// yt-dlp 2026.10.26 (the Windows `yt-dlp.exe` DDM installs), on 2026-11-09. Each case ran
/// `yt-dlp --ignore-config --no-update --proxy "" -J --no-playlist <address>` (`group` also
/// had `-v`, for its log; it changes nothing in the answer). Port 8093 is `mdm-labserver`;
/// 8094 served the streams `capture.py` lists (`STREAMS`), then with Python's `http.server`,
/// as `application/vnd.apple.mpegurl`.
///
/// To make the corpus again (it rewrites those folders; nothing is asked of any other host):
///
/// ```text
/// cargo run -p mdm-labserver -- --bind 127.0.0.1:8093
/// python -I crates/tools/tests/fixtures/hls/capture.py --ytdlp <yt-dlp 2026.10.26> \
///     [--out DIR]
/// ```
///
/// With yt-dlp 2026.10.26 it writes these files byte for byte. A newer yt-dlp may answer
/// otherwise: then `streams_are_read_as_yt_dlp_lists_them` says where DDM's reading and
/// yt-dlp's part.
const CORPUS: [(&str, &str, &str); 9] = [
    // An audio rendition group, two variants with sound in it (the lab server's).
    (
        "lab",
        "http://127.0.0.1:8093/hls/master.m3u8",
        "http://127.0.0.1:8093/hls/audio/index.m3u8",
    ),
    // Two audio renditions, three variants (AVERAGE-BANDWIDTH, frame rates), subtitles in
    // two languages and one without.
    (
        "group",
        "http://127.0.0.1:8094/group.m3u8",
        "http://127.0.0.1:8094/a/en.m3u8",
    ),
    // Pictures alone, a variant of sound alone, I-frame playlists.
    (
        "videoonly",
        "http://127.0.0.1:8094/videoonly.m3u8",
        "http://127.0.0.1:8094/a/en.m3u8",
    ),
    // Heights twice, at two bitrates and frame rates; a bitrate that isn't a whole kbit/s.
    (
        "repeated",
        "http://127.0.0.1:8094/repeated.m3u8",
        "http://127.0.0.1:8094/v/v720.m3u8",
    ),
    // No CODECS: the audio group is ignored, the variants carry both.
    (
        "nocodecs",
        "http://127.0.0.1:8094/nocodecs.m3u8",
        "http://127.0.0.1:8094/a/en.m3u8",
    ),
    // AES-128 with the identity key format: no DRM.
    (
        "aes",
        "http://127.0.0.1:8094/aes.m3u8",
        "http://127.0.0.1:8094/v/aes.m3u8",
    ),
    // Upright video, an audio group without playlists, a name with a space.
    (
        "portrait",
        "http://127.0.0.1:8094/my%20clip.m3u8",
        "http://127.0.0.1:8094/v/v720.m3u8",
    ),
    // The duration from the audio rendition's playlist, though a variant comes first.
    (
        "order",
        "http://127.0.0.1:8094/order.m3u8",
        "http://127.0.0.1:8094/a/en.m3u8",
    ),
    // Reached by a redirect (the lab's /redirect?to=…): named after where it led. yt-dlp was
    // given http://127.0.0.1:8093/redirect?to=http%3A%2F%2F127.0.0.1%3A8094%2Frepeated.m3u8.
    (
        "redirect",
        "http://127.0.0.1:8094/repeated.m3u8",
        "http://127.0.0.1:8094/v/v720.m3u8",
    ),
];

/// What DDM reads of each stream is what yt-dlp listed: the same title, duration, formats in
/// the same order (IDs, heights, frame rates, codecs present, bitrates) and sizes, exactly
/// (the duration is yt-dlp's `int(sum(EXTINF))`, summed in the same order, and the size the
/// same `tbr × duration × 125`: no tolerance), the same subtitle languages; so the same
/// choices, with and without merging. Only `language` isn't compared: yt-dlp takes it from
/// the format it would pick, and it matters only for automatic captions, which a stream
/// hasn't.
#[test]
fn streams_are_read_as_yt_dlp_lists_them() {
    for (case, address, first) in CORPUS {
        let url = Url::parse(address).unwrap();
        let master = Master::parse(&fixture(case, "master.m3u8"), &url)
            .unwrap_or_else(|| panic!("{case}: not read"));
        assert_eq!(
            master.first().as_str(),
            first,
            "{case}: the length's playlist"
        );
        let ours = master
            .video(&fixture(case, "media.m3u8"))
            .unwrap_or_else(|| panic!("{case}: no video"));
        let theirs = crate::resolve::parse(fixture(case, "ytdlp.json").as_bytes()).unwrap();
        let ids = |v: &Video| v.formats.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&ours), ids(&theirs), "{case}: order");
        assert_eq!(
            ours,
            Video {
                language: None,
                // DDM read the stream itself, not through yt-dlp's generic page reader.
                generic: false,
                ..theirs.clone()
            },
            "{case}"
        );
        for merge in [false, true] {
            assert_eq!(
                choices(&ours, merge),
                choices(&theirs, merge),
                "{case}, merge {merge}"
            );
        }
        assert_eq!(
            sub_choices(&ours, "de"),
            sub_choices(&theirs, "de"),
            "{case}"
        );
    }
}

const MASTER: &str = "#EXTM3U\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1280x720,CODECS=\"avc1.4d401f,mp4a.40.2\"\n\
        v720.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS=\"avc1.42e01e,mp4a.40.2\"\n\
        v360.m3u8\n";
const MEDIA: &str =
    "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:10.0,\na.ts\n#EXTINF:10.0,\nb.ts\n#EXT-X-ENDLIST\n";

fn read(master: &str, media: &str) -> Option<Video> {
    let url = Url::parse("https://cdn.test/v/master.m3u8").unwrap();
    Master::parse(master, &url)?.video(media)
}

#[test]
fn a_plain_stream_is_read() {
    let v = read(MASTER, MEDIA).unwrap();
    assert_eq!(v.title, "master");
    assert_eq!(v.duration, Some(20.0));
    let labels: Vec<String> = choices(&v, false).into_iter().map(|c| c.label).collect();
    assert_eq!(labels, ["720p MP4", "360p MP4"]);
}

/// DRM, a live stream, a picture without its resolution, a playlist on another server, a
/// second camera, a variant without a bitrate, a media playlist given as the master: none
/// is read here (yt-dlp looks them up).
#[test]
fn what_is_left_to_yt_dlp() {
    let with = |line: &str| MASTER.replace("#EXTM3U\n", &format!("#EXTM3U\n{line}\n"));
    for drm in [
        "#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI=\"skd://key\",KEYFORMAT=\"com.apple.streamingkeydelivery\"",
        "#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES-CTR,URI=\"https://cdn.test/k\"",
        "#EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"https://cdn.test/k\",KEYFORMAT=\"urn:uuid:edef8ba9\"",
        "#EXT-X-KEY:METHOD=AES-128,URI=\"data:text/plain;base64,AAAA\",KEYFORMAT=\"com.microsoft.playready\"",
        "#EXT-X-FAXS-CM:abc",
    ] {
        assert!(read(&with(drm), MEDIA).is_none(), "{drm}");
    }
    // Plain AES-128 is no DRM.
    assert!(
        read(
            &with("#EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"k.bin\",KEYFORMAT=\"identity\""),
            MEDIA
        )
        .is_some()
    );
    // DRM in the media playlist.
    let keyed = MEDIA.replace(
        "#EXT-X-TARGETDURATION:10\n",
        "#EXT-X-TARGETDURATION:10\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n",
    );
    assert!(read(MASTER, &keyed).is_none());
    // Live: no end to its playlist.
    assert!(read(MASTER, &MEDIA.replace("#EXT-X-ENDLIST\n", "")).is_none());
    // A picture without its resolution.
    assert!(read(&MASTER.replace("RESOLUTION=640x360,", ""), MEDIA).is_none());
    assert!(
        read(
            &MASTER
                .replace("RESOLUTION=640x360,", "")
                .replace(",CODECS=\"avc1.42e01e,mp4a.40.2\"", ""),
            MEDIA
        )
        .is_none()
    );
    // Sound alone needs none.
    let sound = MASTER.replace(
        "RESOLUTION=640x360,CODECS=\"avc1.42e01e,mp4a.40.2\"",
        "CODECS=\"mp4a.40.2\"",
    );
    assert!(read(&sound, MEDIA).is_some());
    // A variant on another server, scheme or port.
    for other in [
        "https://other.test/v/v360.m3u8",
        "http://cdn.test/v/v360.m3u8",
        "https://cdn.test:8443/v/v360.m3u8",
    ] {
        assert!(
            read(&MASTER.replace("v360.m3u8", other), MEDIA).is_none(),
            "{other}"
        );
    }
    assert!(
        read(
            &MASTER.replace("v360.m3u8", "https://cdn.test/w/v360.m3u8"),
            MEDIA
        )
        .is_some()
    );
    // Another camera's picture.
    assert!(
        read(
            &with("#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID=\"cam\",NAME=\"Side\",URI=\"side.m3u8\""),
            MEDIA
        )
        .is_none()
    );
    // No bitrate.
    assert!(read(&MASTER.replace("BANDWIDTH=800000,", ""), MEDIA).is_none());
    // A media playlist, or nothing of the kind.
    assert!(read(MEDIA, MEDIA).is_none());
    assert!(read("<html><title>x</title></html>", MEDIA).is_none());
    // HDR, sorted apart by yt-dlp.
    assert!(read(&MASTER.replace("avc1.4d401f", "dvh1.05.06"), MEDIA).is_none());
    // Dailymotion's plain-file twins.
    assert!(
        read(
            &MASTER.replace(
                "CODECS=\"avc1.42e01e,mp4a.40.2\"",
                "CODECS=\"avc1.42e01e,mp4a.40.2\",PROGRESSIVE-URI=\"https://cdn.test/v.mp4\""
            ),
            MEDIA
        )
        .is_none()
    );
}

/// Two variants of one height, the same size and different frame rates: which one
/// `resolve::choices` shows depends on the order, and DDM's isn't proven to be yt-dlp's
/// there.
#[test]
fn ties_that_matter_are_left_to_yt_dlp() {
    let twin = "#EXTM3U\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1280x720,FRAME-RATE=60,CODECS=\"avc1.4d401f,mp4a.40.2\"\n\
            a.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1280x720,FRAME-RATE=25,CODECS=\"hvc1.1.6.L93.B0,mp4a.40.2\"\n\
            b.m3u8\n";
    assert!(read(twin, MEDIA).is_none());
    // The same frame rate shown: either is the same line.
    let same = twin.replace("FRAME-RATE=25", "FRAME-RATE=60");
    let v = read(&same, MEDIA).unwrap();
    assert_eq!(
        v.formats.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        ["2000-0", "2000-1"]
    );
}

#[test]
fn attributes_as_yt_dlp_finds_them() {
    let a = attributes(
        "#EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1.4d401f,mp4a.40.2\",NAME=\"\",RESOLUTION=640x360,lower=1,X=\"a\"b,Y=2",
    )
    .unwrap();
    assert_eq!(a["BANDWIDTH"], "800000");
    assert_eq!(a["CODECS"], "avc1.4d401f,mp4a.40.2");
    assert_eq!(a["RESOLUTION"], "640x360");
    assert_eq!(a["Y"], "2");
    // An empty quoted value, a lowercase key and a quote not followed by a comma are no match.
    assert!(!a.contains_key("NAME") && !a.contains_key("lower") && !a.contains_key("X"));
    assert_eq!(resolution("1280x720").ok().flatten(), Some((1280, 720)));
    assert_eq!(
        resolution("w12 1920X1080").ok().flatten(),
        Some((1920, 1080))
    );
    assert_eq!(resolution("none").ok().flatten(), None);
    assert!(resolution("99999999999x1").is_err());
    assert!(attributes(&"A=1,".repeat(MAX_ATTRIBUTES + 1)).is_none());
}

/// A crafted line can't make the search cost its square: a long run of key characters with
/// no `=`, or an unclosed quote again and again, comes back at once (refused when longer
/// than any real line), and a line just under the cap is read in linear time.
#[test]
fn crafted_attribute_lines_cost_no_square() {
    let t = std::time::Instant::now();
    for line in [
        format!("#EXT-X-KEY:{}", "A".repeat(MAX_BYTES)),
        format!("#EXT-X-KEY:{}", "A=\"".repeat(MAX_BYTES / 3)),
        format!("#EXT-X-KEY:{}", "A".repeat(MAX_ATTRIBUTE_LINE - 20)),
        format!(
            "#EXT-X-KEY:METHOD=AES-128,{}",
            "B".repeat(MAX_ATTRIBUTE_LINE - 40)
        ),
    ] {
        let _ = attributes(&line);
    }
    assert!(
        t.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        t.elapsed()
    );
    assert!(attributes(&format!("#EXT-X-KEY:{}", "A".repeat(MAX_BYTES))).is_none());
    // The run's skip changes nothing: a key after a failed run is still found.
    let a = attributes("#EXT-X-KEY:AAAA BBB-9 METHOD=NONE").unwrap();
    assert_eq!(a.get("METHOD").map(String::as_str), Some("NONE"));
}

#[test]
fn codecs_as_yt_dlp_reads_them() {
    let c = |s: &str| codecs(Some(s)).ok().flatten();
    let pair = |v: &str, a: &str| Some((v.to_owned(), a.to_owned()));
    assert_eq!(c("avc1.4d401f,mp4a.40.2"), pair("avc1.4d401f", "mp4a.40.2"));
    assert_eq!(c("AVC1.4D401F"), pair("avc1.4D401F", "none"));
    assert_eq!(c(" mp4a.40.2, "), pair("none", "mp4a.40.2"));
    assert_eq!(c("av01.0.05M.08,opus"), pair("av01.0.05M.08", "opus"));
    assert_eq!(c("foo,bar"), pair("foo", "bar"));
    assert_eq!(c("foo"), None);
    assert!(codecs(Some("av01.0.09M.10")).is_err(), "HDR");
    assert!(codecs(Some("vp09.02.10.10")).is_err(), "HDR");
    assert!(codecs(Some("wvtt")).is_err());
    assert_eq!(no_leading_zeros("vp09.02.10"), "vp9.2.10");
    assert_eq!(no_leading_zeros("av01.0.05M"), "av1.0.5M");
    assert_eq!(no_leading_zeros("a00.000"), "a0.0");
}

#[test]
fn titles_as_yt_dlp_names_streams() {
    let t = |s: &str| title_of(&Url::parse(s).unwrap());
    assert_eq!(
        t("https://x.test/v/master.m3u8?t=1").as_deref(),
        Some("master")
    );
    assert_eq!(
        t("https://x.test/my%20clip.m3u8").as_deref(),
        Some("my clip")
    );
    // The extension is taken off before decoding (`a%2Eb` keeps its dot).
    assert_eq!(t("https://x.test/a%2Eb.m3u8").as_deref(), Some("a.b"));
    assert_eq!(t("https://x.test/a.b.m3u8/").as_deref(), Some("a.b"));
    assert_eq!(t("https://x.test/.m3u8").as_deref(), Some(".m3u8"));
    assert_eq!(t("https://x.test/%FF.m3u8"), None);
}

/// No input makes the reading panic: lines, attributes, numbers and codecs out of order,
/// cut short, repeated, or random bytes.
#[test]
fn nothing_makes_it_panic() {
    let bits = [
        "#EXTM3U",
        "\n",
        "\r\n",
        "\r",
        "#EXT-X-STREAM-INF:",
        "#EXT-X-MEDIA:",
        "#EXTINF:",
        "#EXT-X-ENDLIST",
        "#EXT-X-KEY:",
        "#EXT-X-I-FRAME-STREAM-INF:",
        "BANDWIDTH=",
        "AVERAGE-BANDWIDTH=",
        "RESOLUTION=",
        "FRAME-RATE=",
        "CODECS=",
        "AUDIO=",
        "VIDEO=",
        "TYPE=AUDIO",
        "TYPE=SUBTITLES",
        "TYPE=VIDEO",
        "GROUP-ID=",
        "NAME=",
        "URI=",
        "LANGUAGE=",
        "METHOD=",
        "\"",
        ",",
        "=",
        "x",
        "X",
        "0",
        "00",
        "1280",
        "720",
        "-1",
        "1e309",
        "nan",
        "1_0",
        ".",
        "..",
        "/",
        "//",
        "http://",
        "a.m3u8",
        "%",
        "%FF",
        "é",
        "\u{0}",
        "\t",
        " ",
        "avc1.4d401f",
        "mp4a.40.2",
        "av01.0.05M.10",
        "dvh1",
        "vp09.02",
        "foo",
        ";",
    ];
    let url = Url::parse("https://cdn.test/v/master.m3u8").unwrap();
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..20_000 {
        let n = (next() % 60) as usize;
        let mut text = String::new();
        for _ in 0..n {
            text.push_str(bits[(next() % bits.len() as u64) as usize]);
        }
        let bytes: Vec<u8> = (0..(next() % 80)).map(|_| next() as u8).collect();
        for t in [
            text.clone(),
            String::from_utf8_lossy(&bytes).into_owned(),
            format!("#EXTM3U\n#EXT-X-STREAM-INF:{text}"),
        ] {
            if let Some(m) = Master::parse(&t, &url) {
                let _ = m.video(&t);
                let _ = m.video(MEDIA);
            }
            let _ = attributes(&t);
            let _ = codecs(Some(&t));
            let _ = resolution(&t);
            let _ = py_float(&t);
        }
    }
}

/// One request as a test server saw it: its path and headers (lowercase names).
#[derive(Clone, Debug)]
struct Seen {
    path: String,
    headers: Vec<(String, String)>,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// An answer: status, headers, body, sent after `wait`; `length`: with a Content-Length
/// (else the body ends with the connection).
struct Answer {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    wait: Duration,
    length: bool,
}

fn ok(body: &str) -> Answer {
    Answer {
        status: 200,
        headers: vec![("Content-Type", "application/vnd.apple.mpegurl".into())],
        body: body.as_bytes().to_vec(),
        wait: Duration::ZERO,
        length: true,
    }
}

fn moved(to: &str) -> Answer {
    Answer {
        status: 302,
        headers: vec![("Location", to.to_owned())],
        body: Vec::new(),
        wait: Duration::ZERO,
        length: true,
    }
}

type Route = Arc<dyn Fn(&str) -> Answer + Send + Sync>;

/// A server on 127.0.0.1 answering each request by its path, keeping what it saw.
struct Server {
    port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Server {
    fn start(route: Route) -> Server {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let kept = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (route, kept) = (route.clone(), kept.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut first = String::new();
                    if reader.read_line(&mut first).is_err() {
                        return;
                    }
                    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                    let mut headers = Vec::new();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            break;
                        }
                        let line = line.trim_end();
                        if line.is_empty() {
                            break;
                        }
                        if let Some((n, v)) = line.split_once(':') {
                            headers.push((n.trim().to_ascii_lowercase(), v.trim().to_owned()));
                        }
                    }
                    kept.lock().unwrap().push(Seen {
                        path: path.clone(),
                        headers,
                    });
                    let a = route(&path);
                    std::thread::sleep(a.wait);
                    let mut head = format!("HTTP/1.1 {} X\r\nConnection: close\r\n", a.status);
                    for (n, v) in &a.headers {
                        head.push_str(&format!("{n}: {v}\r\n"));
                    }
                    if a.length {
                        head.push_str(&format!("Content-Length: {}\r\n", a.body.len()));
                    }
                    head.push_str("\r\n");
                    let _ = stream.write_all(head.as_bytes());
                    for chunk in a.body.chunks(64 * 1024) {
                        if stream.write_all(chunk).is_err() {
                            return;
                        }
                    }
                    // The body ends here (none has a length of its own then).
                    let _ = stream.flush();
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                    let _ = reader.read_to_end(&mut Vec::new());
                });
            }
        });
        Server { port, seen }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn browser() -> FromBrowser {
    FromBrowser {
        referer: Some("https://videos.test/watch".into()),
        user_agent: Some("UA/1".into()),
        cookies: Some("sid=secret".into()),
        jar: vec![mdm_ipc::BrowserCookie {
            name: "jar".into(),
            value: "never".into(),
            domain: "127.0.0.1".into(),
            ..Default::default()
        }],
    }
}

fn fetch_now(url: &str, budget: Duration) -> Option<Video> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let opts = crate::net(mdm_engine::Proxy::None);
    rt.block_on(fetch_within(url, &browser(), &opts, budget))
}

/// The stream as the browser asked for it: its cookie header (never the jar), its page as
/// the referrer, its User-Agent, on both requests to the stream's server.
#[test]
fn the_stream_is_asked_for_as_the_browser_did() {
    let s = Server::start(Arc::new(|path: &str| match path {
        "/v/master.m3u8" => ok(MASTER),
        "/v/v720.m3u8" => ok(MEDIA),
        _ => Answer {
            status: 404,
            ..ok("")
        },
    }));
    let v = fetch_now(&s.url("/v/master.m3u8"), BUDGET).unwrap();
    assert_eq!(v.title, "master");
    let seen = s.seen();
    assert_eq!(
        seen.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
        ["/v/master.m3u8", "/v/v720.m3u8"]
    );
    for r in &seen {
        assert_eq!(r.header("cookie"), Some("sid=secret"));
        assert_eq!(r.header("referer"), Some("https://videos.test/watch"));
        assert_eq!(r.header("user-agent"), Some("UA/1"));
    }
    // Not a playlist's address: not even asked.
    assert!(fetch_now(&s.url("/v/master.mpd"), BUDGET).is_none());
    assert_eq!(s.seen().len(), 2);
}

/// A redirect to another port (another server) takes the browser's cookie and referrer
/// away, for good: not even back on the stream's own server, nor for the second request.
/// The stream is named after where the redirects led, as yt-dlp names it.
#[test]
fn a_redirect_elsewhere_carries_no_cookie() {
    let other = Server::start(Arc::new(|path: &str| match path {
        "/repeated.m3u8" => ok(&fixture("redirect", "master.m3u8")),
        "/v/v720.m3u8" => ok(&fixture("redirect", "media.m3u8")),
        _ => Answer {
            status: 404,
            ..ok("")
        },
    }));
    let to = other.url("/repeated.m3u8");
    let first = Server::start(Arc::new(move |path: &str| match path {
        "/r/start.m3u8" => moved("/r/same.m3u8"),
        "/r/same.m3u8" => moved(&to),
        _ => Answer {
            status: 404,
            ..ok("")
        },
    }));
    let v = fetch_now(&first.url("/r/start.m3u8"), BUDGET).unwrap();
    let theirs = crate::resolve::parse(fixture("redirect", "ytdlp.json").as_bytes()).unwrap();
    assert_eq!(
        v,
        Video {
            language: None,
            generic: false,
            ..theirs
        }
    );
    // On the stream's own server, through a redirect there: the cookie and the referrer.
    for r in first.seen() {
        assert_eq!(r.header("cookie"), Some("sid=secret"), "{}", r.path);
        assert_eq!(r.header("referer"), Some("https://videos.test/watch"));
    }
    let elsewhere = other.seen();
    assert_eq!(elsewhere.len(), 2);
    for r in &elsewhere {
        assert_eq!(r.header("cookie"), None, "{}", r.path);
        assert_eq!(r.header("referer"), None, "{}", r.path);
        assert_eq!(r.header("user-agent"), Some("UA/1"));
    }
    // Back to the stream's server after another: still none.
    let back = Arc::new(Mutex::new(String::new()));
    let back2 = back.clone();
    let bouncer = Server::start(Arc::new(move |_: &str| moved(&back2.lock().unwrap())));
    let bounce = bouncer.url("/x.m3u8");
    let home = Server::start(Arc::new(move |path: &str| match path {
        "/start.m3u8" => moved(&bounce),
        "/master.m3u8" => ok(MASTER),
        "/v720.m3u8" => ok(MEDIA),
        _ => Answer {
            status: 404,
            ..ok("")
        },
    }));
    *back.lock().unwrap() = home.url("/master.m3u8");
    assert!(fetch_now(&home.url("/start.m3u8"), BUDGET).is_some());
    let seen = home.seen();
    assert_eq!(seen[0].header("cookie"), Some("sid=secret"));
    assert!(
        seen[1..]
            .iter()
            .all(|r| r.header("cookie").is_none() && r.header("referer").is_none()),
        "{seen:?}"
    );
    assert_eq!(seen.len(), 3);
    // Five redirects at most.
    let looping = Server::start(Arc::new(|path: &str| {
        let n: u32 = path
            .trim_start_matches("/r")
            .trim_end_matches(".m3u8")
            .parse()
            .unwrap_or(0);
        if n < 6 {
            moved(&format!("/r{}.m3u8", n + 1))
        } else {
            ok(MASTER)
        }
    }));
    assert!(fetch_now(&looping.url("/r0.m3u8"), BUDGET).is_none());
    assert_eq!(looping.seen().len(), 6);
}

/// More than 2 MB, counted as it comes (with no Content-Length to go by), and 5 s for both
/// requests together, are too much: nothing then.
#[test]
fn too_big_or_too_slow_is_nothing() {
    let padded = |size: usize| {
        let mut text = MASTER.to_owned();
        while text.len() < size {
            text.push_str("#EXT-X-PADDING:xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n");
        }
        text
    };
    let s = Server::start(Arc::new(move |path: &str| match path {
        "/small.m3u8" => Answer {
            length: false,
            ..ok(&padded(MAX_BYTES - 1000))
        },
        "/big.m3u8" => Answer {
            length: false,
            ..ok(&padded(MAX_BYTES + 1))
        },
        "/v720.m3u8" => ok(MEDIA),
        "/slow/master.m3u8" => Answer {
            wait: Duration::from_millis(250),
            ..ok(MASTER)
        },
        "/slow/v720.m3u8" => Answer {
            wait: Duration::from_millis(250),
            ..ok(MEDIA)
        },
        _ => Answer {
            status: 404,
            ..ok("")
        },
    }));
    assert!(
        fetch_now(&s.url("/small.m3u8"), BUDGET).is_some(),
        "under 2 MB"
    );
    assert!(
        fetch_now(&s.url("/big.m3u8"), BUDGET).is_none(),
        "over 2 MB"
    );
    // Each request alone fits in 400 ms; both don't. Room to spare where both must fit, and
    // for the giving up to be seen: a test machine under load takes longer than 250 ms
    // twice (a full workspace run on a busy PC failed at 1 s).
    assert!(fetch_now(&s.url("/slow/master.m3u8"), Duration::from_secs(3)).is_some());
    let at = std::time::Instant::now();
    assert!(fetch_now(&s.url("/slow/master.m3u8"), Duration::from_millis(400)).is_none());
    assert!(at.elapsed() < Duration::from_secs(2));
}
